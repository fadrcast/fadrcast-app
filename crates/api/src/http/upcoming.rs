// SPDX-License-Identifier: AGPL-3.0-only
//! Changes to the tracks to come. `/now` lists them.

use crate::autodj::Change;
use crate::channels::Channels;
use crate::models::{Category, Station, Track};
use laravel::http::{NoContent, Request};
use laravel::prelude::*;
use laravel::validation::invalid;

#[laravel::input]
#[validate(authenticated)]
struct Replacement {
    track_id: i64,
}

pub async fn replace(
    channels: Inject<Channels>,
    station: Station,
    Params((_, id)): Params<(String, u64)>,
    request: Request,
) -> laravel::Result<NoContent> {
    // Before the content: another station has nothing to say about it.
    find(&channels, &station, id)?;
    let Replacement { track_id } = request.parse()?;
    let known = Track::station_id.eq(station.id) & Track::id.eq(track_id);
    let Some(track) = Track::query().filter(known).first().await? else {
        invalid!(track_id => "This file cannot be played.");
    };
    // Ads have their periods, and fillers their moments.
    if matches!(track.category, Category::Ad | Category::Filler) {
        invalid!(track_id => "Choose some music, a jingle or a podcast.");
    }
    if track.missing || track.error.is_some() || !channels.of(&station).library.media.join(&track.path).is_file() {
        invalid!(track_id => "This file cannot be played.");
    }
    change(&channels, &station, Change::Replace { id, track_id }, id).await
}

pub async fn remove(
    channels: Inject<Channels>,
    station: Station,
    Params((_, id)): Params<(String, u64)>,
) -> laravel::Result<NoContent> {
    change(&channels, &station, Change::Remove(id), id).await
}

/// Choose all of them again.
pub async fn redraw(channels: Inject<Channels>, station: Station) -> laravel::Result<NoContent> {
    let autodj = &channels.of(&station).autodj;
    // Off the air, nobody answers and there is nothing to choose.
    if !autodj.upcoming().is_empty() {
        autodj.change(Change::Redraw).await;
    }
    Ok(NoContent)
}

fn find(channels: &Channels, station: &Station, id: u64) -> laravel::Result<()> {
    let is_listed = channels.of(station).autodj.upcoming().iter().any(|each| each.id == Some(id));
    if is_listed { Ok(()) } else { Err(gone()) }
}

fn gone() -> laravel::Error {
    laravel::abort_with(404, "This track is not to come any more.")
}

async fn change(channels: &Channels, station: &Station, change: Change, id: u64) -> laravel::Result<NoContent> {
    find(channels, station, id)?;
    if !channels.of(station).autodj.change(change).await {
        return Err(gone());
    }
    Ok(NoContent)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audience::now;
    use crate::autodj::{Planner, Request};
    use crate::testing::{editor, station, stranger};
    use laravel::model::create;
    use laravel::testing::prelude::*;

    #[laravel::test(app = crate::testing::create)]
    async fn an_editor_changes_what_comes_next(app: Application) -> laravel::Result<()> {
        let editor = editor().await?;
        let station = station().await?;
        let channels = app.resolve::<Channels>().await;
        let channel = channels.of(&station);
        let media = channel.library.media.clone();
        std::fs::create_dir_all(&media)?;
        for index in 0..8 {
            let name = format!("upcoming {index}");
            std::fs::write(media.join(&name), "")?;
            create!(Track {
                station_id: station.id,
                path: &name,
                title: &name,
                category: if index == 7 { Category::Ad } else { Category::Music },
                duration_ms: 60_000,
                size: 0,
                modified_at: 0,
                fingerprint: &name,
                added_at: 0,
            })
            .await?;
        }
        let url = |id: &str| format!("/api/stations/1/upcoming{id}");
        app.delete(url("")).acting_as(&editor).await.assert_no_content();
        app.delete(url("/1")).acting_as(&editor).await.assert_not_found();

        let mut planner = Planner::new(station.id, media);
        planner.next(None, false).await?;
        channel.autodj.set_upcoming(planner.look_ahead(now(), false).await?);
        let autodj = channel.autodj.clone();
        let answers = laravel::task::spawn(async move {
            let mut inbox = autodj.inbox.lock().await;
            for _ in 0..3 {
                if let Some(Request::Change(change, answer)) = inbox.recv().await {
                    let _ = answer.send(planner.change(change, now()).is_some());
                    autodj.set_upcoming(planner.look_ahead(now(), false).await.unwrap());
                }
            }
        });
        let ids: Vec<_> = channel.autodj.upcoming().iter().filter_map(|each| each.id).collect();
        assert_eq!(ids.len(), 3);
        let second = url(&format!("/{}", ids[1]));
        app.delete(&second).acting_as(&stranger().await?).await.assert_not_found();
        app.put(&second).acting_as(&editor).json(json!({ "track_id": 8 })).await.assert_unprocessable();
        app.put(&second).acting_as(&editor).json(json!({ "track_id": 99 })).await.assert_unprocessable();
        app.put(&second).acting_as(&editor).json(json!({ "track_id": 7 })).await.assert_no_content();
        app.delete(url(&format!("/{}", ids[0]))).acting_as(&editor).await.assert_no_content();
        app.delete(url("")).acting_as(&editor).await.assert_no_content();
        answers.await.unwrap();
        let after = channel.autodj.upcoming();
        assert!(after.len() == 3 && after.iter().all(|each| !each.by_hand && !ids.contains(&each.id.unwrap())));
        app.get("/api/stations/1/now")
            .acting_as(&editor)
            .await
            .assert_ok()
            .assert_json(json!({ "upcoming": [{ "title": after[0].title, "kind": "music" }, {}, {}] }));
        app.delete(&second).acting_as(&editor).await.assert_not_found();
        Ok(())
    }
}
