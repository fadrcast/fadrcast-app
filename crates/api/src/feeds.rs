// SPDX-License-Identifier: AGPL-3.0-only
//! Keeps what comes from other sites up to date: podcasts, and files that follow an address.

use crate::audience::now;
use crate::channels::Channels;
use crate::config::Radio;
use crate::fetch::Fetcher;
use crate::interruptions::Soon;
use crate::models::{Podcast, RemoteFile};
use crate::radio::stopping;
use crate::{podcasts, remote_files};
use laravel::prelude::*;
use std::collections::HashSet;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;
use tokio::sync::{Notify, Semaphore};

/// Seconds between two looks at the feed of a podcast.
const PODCASTS_EVERY: i64 = 1800;
/// Everything is read again this many seconds before an interruption that plays it.
const AHEAD: i64 = 300;
/// Seconds before another try, after a failure.
const RETRY: i64 = 900;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Job {
    Podcast(i64),
    File(i64),
}

pub struct Feeds {
    pub fetcher: Fetcher,
    wake: Notify,
    busy: Mutex<HashSet<Job>>,
    /// A long podcast must not delay the news.
    podcasts: Semaphore,
    files: Semaphore,
}

pub async fn service(container: laravel::container::Container) -> laravel::Result<Feeds> {
    let inside = container.config().section::<Radio>().fetch_inside;
    Ok(Feeds {
        fetcher: Fetcher::new(inside)?,
        wake: Notify::new(),
        busy: Mutex::default(),
        podcasts: Semaphore::new(2),
        files: Semaphore::new(8),
    })
}

impl Feeds {
    /// Look for something to do now rather than in a few seconds.
    pub fn wake(&self) {
        self.wake.notify_one();
    }

    pub fn is_busy(&self, job: Job) -> bool {
        self.busy().contains(&job)
    }

    fn busy(&self) -> MutexGuard<'_, HashSet<Job>> {
        self.busy.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Do it, unless it is already being done.
    pub async fn work(&self, channels: &Channels, job: Job) {
        if !self.busy().insert(job) {
            return;
        }
        let _done = Done(self, job);
        let result = match job {
            Job::Podcast(id) => {
                let _turn = self.podcasts.acquire().await;
                podcasts::update(channels, &self.fetcher, id).await
            }
            Job::File(id) => {
                let _turn = self.files.acquire().await;
                remote_files::update(channels, &self.fetcher, id).await
            }
        };
        if let Err(error) = result {
            tracing::error!(%error, ?job, "what comes from another site is not up to date");
        }
    }
}

struct Done<'a>(&'a Feeds, Job);

impl Drop for Done<'_> {
    fn drop(&mut self) {
        self.0.busy().remove(&self.1);
    }
}

/// For as long as the server runs.
pub async fn follow(feeds: Inject<Feeds>, channels: Inject<Channels>) -> laravel::Result<()> {
    let stopping = stopping();
    tokio::pin!(stopping);
    loop {
        for job in due(now()).await? {
            if !feeds.is_busy(job) {
                let (feeds, channels) = (feeds.clone(), channels.clone());
                drop(laravel::task::spawn(async move { feeds.work(&channels, job).await }));
            }
        }
        tokio::select! {
            result = &mut stopping => return result,
            () = feeds.wake.notified() => {}
            () = tokio::time::sleep(Duration::from_secs(10)) => {}
        }
    }
}

async fn due(now: i64) -> laravel::Result<Vec<Job>> {
    let soon = Soon::load(None, AHEAD).await?;
    let mut jobs = Vec::new();
    for podcast in Podcast::query().get().await? {
        let plays_at = podcast.playlist_id.and_then(|id| soon.playlist(id));
        let every = if podcast.error.is_some() { RETRY } else { PODCASTS_EVERY };
        if is_due(podcast.checked_at, Some(every), plays_at, now) {
            jobs.push(Job::Podcast(podcast.id));
        }
    }
    for file in RemoteFile::query().get().await? {
        let plays_at = match file.track_id.filter(|_| file.every.is_some()) {
            Some(id) => soon.track(id).await?,
            None => None,
        };
        let every = file.every.map(|every| every * 60);
        // What never arrived is still expected.
        let retry = file.error.is_some() && (every.is_some() || file.track_id.is_none());
        let every = if retry { Some(every.map_or(RETRY, |every| every.min(RETRY))) } else { every };
        if is_due(file.checked_at, every, plays_at, now) {
            jobs.push(Job::File(file.id));
        }
    }
    Ok(jobs)
}

fn is_due(checked_at: Option<i64>, every: Option<i64>, plays_at: Option<i64>, now: i64) -> bool {
    let Some(checked_at) = checked_at else { return true };
    every.is_some_and(|every| now - checked_at >= every)
        || plays_at.is_some_and(|at| now < at && checked_at < at - AHEAD)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_is_read_on_time() {
        const NOW: i64 = 1_800_000_000;
        assert!(is_due(None, None, None, NOW), "never read");
        assert!(!is_due(Some(NOW - 9999), None, None, NOW), "read once");
        assert!(!is_due(Some(NOW - 59), Some(60), None, NOW) && is_due(Some(NOW - 60), Some(60), None, NOW));
        let plays_at = Some(NOW + 200);
        assert!(is_due(Some(NOW - 101), Some(3600), plays_at, NOW), "before it plays");
        assert!(!is_due(Some(NOW - 99), Some(3600), plays_at, NOW), "once is enough");
    }
}
