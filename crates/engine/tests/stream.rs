// SPDX-License-Identifier: AGPL-3.0-only
//! Real Icecast and Liquidsoap, in containers. Needs Docker, ffmpeg and curl:
//! `cargo test -p fadrcast-engine --test stream -- --ignored --test-threads=1`

use async_trait::async_trait;
use fadrcast_engine::files::audio_files;
use fadrcast_engine::icecast::{FeedEvent, MountState};
use fadrcast_engine::standby::{Shelter, encode, mount_of, stand_by};
use fadrcast_engine::{
    Bed, Engine, EngineEvent, EngineState, IcecastClient, IcecastConfig, Item, Kind, LEAD, LiquidsoapConfig, Mix,
};
use fadrcast_engine::{LiquidsoapEngine, LiveDoor, Program, Stream, TrackStarted};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::broadcast::Receiver;

/// Has nothing to play: the engine falls back on the files.
struct NoProgram;

#[async_trait]
impl Program for NoProgram {
    async fn next(&self, _: Option<u64>, _: bool) -> Option<Item> {
        None
    }
    async fn authorize_live(&self, _: &str, _: &str) -> bool {
        false
    }
}

/// Plays the same file under a new number each time, with a jingle in second position.
struct Numbered {
    path: PathBuf,
    count: AtomicI64,
    title: Mutex<String>,
}

#[async_trait]
impl Program for Numbered {
    async fn next(&self, _: Option<u64>, _: bool) -> Option<Item> {
        let track_id = self.count.fetch_add(1, Ordering::SeqCst);
        Some(Item {
            path: self.path.clone(),
            track_id,
            origin: r#"{"playlist":5,"name":"a, \"b\""}"#.into(),
            kind: if track_id == 2 { Kind::Jingle } else { Kind::Music },
            title: self.title.lock().unwrap().clone(),
            artist: Some("A \"quoted\" artist".into()),
            gain: -6.,
            tail: 1.,
            mix: Mix { seconds: if track_id > 3 { 1. } else { 0. }, fade_in: true },
            ..Item::default()
        })
    }
    async fn authorize_live(&self, user: &str, password: &str) -> bool {
        (user, password) == ("ana", "p\"ss: w")
    }
}

/// Remembers what it believes to be heard, from what the engine says.
struct Counted {
    path: PathBuf,
    count: AtomicI64,
    aired: Mutex<Vec<i64>>,
}

#[async_trait]
impl Program for Counted {
    async fn next(&self, after: Option<u64>, _: bool) -> Option<Item> {
        if let Some(after) = after {
            let mut aired = self.aired.lock().unwrap();
            if aired.last() != Some(&(after as i64)) {
                aired.push(after as i64);
            }
        }
        // Long enough for a refresh to come in the middle.
        tokio::time::sleep(Duration::from_millis(60)).await;
        let track_id = self.count.fetch_add(1, Ordering::SeqCst) + 1;
        Some(Item { path: self.path.clone(), number: track_id as u64, track_id, ..Item::default() })
    }
    async fn authorize_live(&self, _: &str, _: &str) -> bool {
        false
    }
}

/// Remembers after what each track was asked for.
struct Asked {
    path: PathBuf,
    asked: Mutex<Vec<Option<u64>>>,
}

#[async_trait]
impl Program for Asked {
    async fn next(&self, after: Option<u64>, _: bool) -> Option<Item> {
        let mut asked = self.asked.lock().unwrap();
        asked.push(after);
        let number = asked.len() as u64;
        Some(Item { path: self.path.clone(), number, track_id: number as i64, ..Item::default() })
    }
    async fn authorize_live(&self, _: &str, _: &str) -> bool {
        false
    }
}

/// Long tracks that the next one may play over for their last four seconds, and something short when they are cut.
struct Punctual {
    media: PathBuf,
    count: AtomicI64,
}

#[async_trait]
impl Program for Punctual {
    async fn next(&self, _: Option<u64>, cut: bool) -> Option<Item> {
        let number = self.count.fetch_add(1, Ordering::SeqCst) as u64 + 1;
        let (file, tail, seconds) = if cut { ("short.mp3", 0., 1.5) } else { ("long.mp3", 4., 0.) };
        let mix = Mix { seconds, fade_in: false };
        Some(Item { path: self.media.join(file), number, title: file.into(), tail, mix, ..Item::default() })
    }
    async fn authorize_live(&self, _: &str, _: &str) -> bool {
        false
    }
}

/// Plays these files once, in order: how many were heard or refused.
struct Listed(Vec<PathBuf>, Mutex<usize>);

#[async_trait]
impl Program for Listed {
    async fn next(&self, after: Option<u64>, _: bool) -> Option<Item> {
        let mut done = self.1.lock().unwrap();
        *done = (*done).max(after.unwrap_or(0) as usize);
        let path = self.0.get(*done)?.clone();
        Some(Item { path, number: *done as u64 + 1, track_id: 1, title: "Listed".into(), ..Item::default() })
    }
    async fn unreadable(&self, number: u64) {
        *self.1.lock().unwrap() = number as usize;
    }
    async fn authorize_live(&self, _: &str, _: &str) -> bool {
        false
    }
}

async fn next_event(events: &mut Receiver<EngineEvent>) -> EngineEvent {
    tokio::time::timeout(Duration::from_secs(20), events.recv()).await.expect("no event").unwrap()
}

async fn next_track(events: &mut Receiver<EngineEvent>) -> TrackStarted {
    loop {
        if let EngineEvent::Track(track) = next_event(events).await {
            return track;
        }
    }
}

struct Lab {
    folder: PathBuf,
    config: LiquidsoapConfig,
    icecast_container: String,
}

fn sh(command: &str) -> String {
    let output = Command::new("sh").args(["-c", command]).output().unwrap();
    assert!(output.status.success(), "{command}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

impl Lab {
    fn new(name: &str, port: u16) -> Self {
        let folder = std::env::temp_dir().join(format!("fadrcast-it-{name}"));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join("media")).unwrap();
        // Quotes and an interpolation in the name: they must not break anything on the way.
        for (file, tone) in [("first \"#{track}\".mp3", 440), ("second_track.mp3", 660)] {
            let target = folder.join("media").join(file);
            let status = Command::new("ffmpeg")
                .args(["-v", "error", "-f", "lavfi", "-i", &format!("sine={tone}"), "-t", "4"])
                .arg(target)
                .status();
            assert!(status.unwrap().success());
        }
        let config = LiquidsoapConfig {
            command: vec![concat!(env!("CARGO_MANIFEST_DIR"), "/../../bin/liquidsoap-docker").into()],
            data: folder.join("data"),
            media: folder.join("media"),
            icecast: IcecastConfig {
                host: "127.0.0.1".into(),
                port,
                bind: "127.0.0.1".into(),
                source_password: "s<ource&".into(),
                admin_password: "adm\"in".into(),
                trusted_proxies: vec!["127.0.0.1".parse().unwrap()],
                max_listeners: 10,
                max_sources: 10,
                listener_check: None,
                sheltered: Vec::new(),
            },
            live: None,
            max_silence: None,
            start_timeout: Duration::from_secs(20),
        };
        let lab = Self { config, icecast_container: format!("fadrcast-it-{name}"), folder };
        let _ = Command::new("docker").args(["rm", "-f", &lab.icecast_container]).output();
        lab
    }

    fn stream(&self) -> Stream {
        Stream {
            mount: "/live".into(),
            name: "Test \"radio\"".into(),
            live_mount: Some("/dj".into()),
            backup: audio_files(&self.config.media, &[]).unwrap(),
            genre: "lofi,chill".into(),
            website: "https://radio.test".into(),
            headers: vec![("icy-index-metadata".into(), "1".into()), ("icy-country-code".into(), "FR".into())],
        }
    }

    fn start_icecast(&self) {
        let xml = self.folder.join("icecast/icecast.xml");
        self.config.icecast.write_xml(&xml).unwrap();
        sh(&format!(
            "docker run -d --name {} --network host -v {}:/etc/icecast.xml:ro libretime/icecast:2.5.0",
            self.icecast_container,
            xml.display()
        ));
    }

    fn listen(&self, seconds: u32, agent: &str, forwarded_for: &str) -> Child {
        Command::new("curl")
            .args(["-s", "-m", &seconds.to_string(), "-A", agent, "-H", &format!("X-Forwarded-For: {forwarded_for}")])
            .args(["-o".into(), self.folder.join(format!("{agent}.mp3")).display().to_string()])
            .arg(format!("http://127.0.0.1:{}/live", self.config.icecast.port))
            .stdout(Stdio::null())
            .spawn()
            .unwrap()
    }

    /// How loud this tone is in what a listener heard, twice a second.
    fn level(&self, agent: &str, tone: u32) -> Vec<f64> {
        let filters = format!(
            "aresample=44100,bandpass=f={tone}:width_type=h:w=60,bandpass=f={tone}:width_type=h:w=60,\
             asetnsamples=22050,astats=metadata=1:reset=1,ametadata=print:key=lavfi.astats.Overall.RMS_level:file=-"
        );
        let file = self.folder.join(format!("{agent}.mp3"));
        let lines = sh(&format!("ffmpeg -v error -i {} -af '{filters}' -f null -", file.display()));
        lines
            .lines()
            .filter_map(|line| line.split_once("RMS_level="))
            .map(|(_, level)| level.parse().unwrap())
            .collect()
    }

    fn liquidsoap_container(&self) -> String {
        sh(&format!("docker ps -q --filter name=fadrcast-liquidsoap --filter volume={}", self.config.data.display()))
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = Command::new("docker").args(["rm", "-f", &self.icecast_container]).output();
    }
}

async fn wait_for(engine: &LiquidsoapEngine, state: EngineState) -> String {
    let mut status = engine.status();
    let status = tokio::time::timeout(Duration::from_secs(40), status.wait_for(|status| status.state == state))
        .await
        .unwrap_or_else(|_| panic!("never reached {state:?}, still {:?}", *engine.status().borrow()))
        .unwrap();
    status.message.clone().unwrap_or_default()
}

#[tokio::test]
#[ignore = "needs Docker"]
async fn streams_reports_tracks_and_sees_listeners() {
    let lab = Lab::new("stream", 18101);
    lab.start_icecast();
    let engine = LiquidsoapEngine::new(lab.config.clone(), Arc::new(NoProgram));
    let mut events = engine.events();

    engine.start(lab.stream()).await.unwrap();
    engine.start(lab.stream()).await.expect("starting twice changes nothing");
    assert_eq!(engine.status().borrow().state, EngineState::Running);

    // Both tracks go on air, titled after their file name, then the playlist loops.
    let mut titles = Vec::new();
    while titles.len() < 4 {
        let TrackStarted { title, path, .. } = next_track(&mut events).await;
        assert!(path.starts_with(lab.config.media.to_str().unwrap()), "{path}");
        titles.push(title);
    }
    assert!(titles.contains(&"first \"#{track}\"".to_owned()), "{titles:?}");
    assert!(titles.contains(&"second track".to_owned()), "{titles:?}");

    let icecast = IcecastClient::new(&lab.config.icecast);
    let mut feed = icecast.feed().await.unwrap();
    let mut player = lab.listen(6, "player", "203.0.113.9");
    let attached = loop {
        match tokio::time::timeout(Duration::from_secs(5), feed.next()).await.unwrap().unwrap().unwrap() {
            FeedEvent::ListenerAttached { id, ip, user_agent, .. } => break (id, ip, user_agent),
            _ => continue,
        }
    };
    assert_eq!((attached.1, attached.2.as_deref()), ("203.0.113.9".parse().ok(), Some("player")));
    let listeners = icecast.listeners("/live").await.unwrap();
    assert_eq!(listeners.iter().map(|listener| listener.id).collect::<Vec<_>>(), [attached.0]);
    player.wait().unwrap();
    while !matches!(
        tokio::time::timeout(Duration::from_secs(5), feed.next()).await.unwrap().unwrap(),
        Some(FeedEvent::ListenersChanged { .. })
    ) {}

    let format = sh(&format!(
        "ffprobe -v error -show_entries stream=codec_name,bit_rate -of csv=p=0 {}/player.mp3",
        lab.folder.display()
    ));
    assert_eq!(format, "mp3,128000");
    let logs = sh(&format!("docker logs {} 2>&1", lab.icecast_container));
    assert!(!logs.contains("203.0.113.9"), "Icecast logged the address of a listener");

    engine.stop().await.unwrap();
    engine.stop().await.expect("stopping twice changes nothing");
    assert_eq!(lab.liquidsoap_container(), "");
    assert_eq!(icecast.mount("/live").await.unwrap(), MountState::Missing);
}

#[tokio::test]
#[ignore = "needs Docker"]
async fn recovers_when_liquidsoap_dies() {
    let lab = Lab::new("crash", 18102);
    lab.start_icecast();
    let engine = LiquidsoapEngine::new(lab.config.clone(), Arc::new(NoProgram));
    engine.start(lab.stream()).await.unwrap();

    sh(&format!("docker kill {}", lab.liquidsoap_container()));
    let message = wait_for(&engine, EngineState::Error).await;
    assert!(message.starts_with("Liquidsoap stopped"), "{message}");
    let killed = Instant::now();
    wait_for(&engine, EngineState::Running).await;
    println!("back on air {:?} after the crash", killed.elapsed());
    assert_eq!(engine.status().borrow().restarts, 1);
    engine.stop().await.unwrap();
}

/// The only listener of this mount point.
async fn alone_on(icecast: &IcecastClient, mount: &str) -> u64 {
    for _ in 0..80 {
        if let [listener] = &icecast.listeners(mount).await.unwrap()[..] {
            return listener.id;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    panic!("nobody on {mount}");
}

#[tokio::test]
#[ignore = "needs Docker"]
async fn listeners_wait_while_the_station_is_down() {
    // Icecast knows the station from its configuration, or not: it was created later.
    for (name, port, known) in [("standby", 18111, true), ("standby-new", 18112, false)] {
        let mut lab = Lab::new(name, port);
        if known {
            lab.config.icecast.sheltered = vec!["/live".into()];
        }
        lab.start_icecast();
        let icecast = IcecastClient::new(&lab.config.icecast);
        let standby = mount_of("/live");

        let tone = lab.folder.join("standby.wav");
        sh(&format!("ffmpeg -v error -f lavfi -i sine=880 -t 3 -ac 1 -ar 48000 {}", tone.display()));
        let shelter = Shelter { folder: lab.folder.join("standby") };
        let (command, wav) = (&lab.config.command, std::fs::read(tone).unwrap());
        let sound = encode(command, &lab.folder.join("work"), &lab.config.media, &wav).await.unwrap();
        // 38 frames a second.
        assert!((110..125).contains(&(sound.len() / 417)), "{} bytes", sound.len());
        shelter.set_sound(1, &sound).unwrap();
        shelter.open(1, "/live").unwrap();
        let (leave, asked) = tokio::sync::oneshot::channel::<()>();
        let mut service = tokio::spawn(stand_by(lab.config.icecast.clone(), shelter.clone(), async {
            let _ = asked.await;
        }));

        let engine = LiquidsoapEngine::new(lab.config.clone(), Arc::new(NoProgram));
        engine.start(lab.stream()).await.unwrap();
        tokio::time::sleep(Duration::from_secs(3)).await;
        assert!(icecast.is_fed(&standby).await.unwrap());
        let mut player = lab.listen(120, "player", "203.0.113.9");
        let listener = alone_on(&icecast, "/live").await;

        for last in [false, true] {
            tokio::time::sleep(Duration::from_secs(4)).await;
            engine.stop().await.unwrap();
            assert_eq!(alone_on(&icecast, &standby).await, listener);
            assert_eq!(icecast.mount("/live").await.unwrap(), MountState::Missing, "nothing streams there");
            tokio::time::sleep(Duration::from_secs(4)).await;
            if last {
                break;
            }
            engine.start(lab.stream()).await.unwrap();
            assert_eq!(alone_on(&icecast, "/live").await, listener);
        }
        // Updated as well: it does not leave before the station is back.
        let server = shelter.watched().unwrap();
        leave.send(()).unwrap();
        assert!(tokio::time::timeout(Duration::from_secs(3), &mut service).await.is_err(), "it left them alone");
        engine.start(lab.stream()).await.unwrap();
        tokio::time::timeout(Duration::from_secs(15), service).await.expect("it stays for nothing").unwrap();
        assert_eq!(alone_on(&icecast, "/live").await, listener);
        assert!(player.try_wait().unwrap().is_none(), "the player was cut");
        player.kill().unwrap();
        player.wait().unwrap();
        let heard = lab.level("player", 880).iter().filter(|level| **level > -40.).count();
        println!("{name}: the standby sound was heard for {} s", heard as f64 / 2.);
        assert!(heard >= 12, "{heard}");
        engine.stop().await.unwrap();

        // Without Fadrcast, there is nothing to wait for.
        drop(server);
        let service = stand_by(lab.config.icecast.clone(), shelter, tokio::time::sleep(Duration::from_secs(2)));
        tokio::time::timeout(Duration::from_secs(4), service).await.expect("it stays for nothing");
    }
}

#[tokio::test]
#[ignore = "needs Docker"]
async fn silence_and_broken_files_do_not_stay_on_air() {
    let mut lab = Lab::new("silence", 18107);
    lab.config.max_silence = Some(Duration::from_secs(2));
    lab.start_icecast();
    // Out of the music folder: they are chosen, never picked for want of anything else.
    std::fs::create_dir_all(&lab.config.data).unwrap();
    let silent = lab.config.data.join("silent.mp3");
    sh(&format!("ffmpeg -v error -f lavfi -i anullsrc -t 60 {}", silent.display()));
    let broken = lab.config.data.join("broken.mp3");
    std::fs::write(&broken, vec![0x55; 200_000]).unwrap();
    let sound = lab.config.media.join("second_track.mp3");

    // The chosen files first, then silence twice in a row: both are cut short.
    let program = Arc::new(Listed(vec![broken, silent.clone(), silent.clone(), sound], Mutex::default()));
    let engine = LiquidsoapEngine::new(lab.config.clone(), program);
    let mut events = engine.events();
    let mut status = engine.status();
    engine.start(lab.stream()).await.unwrap();
    // Any other file covers the time to ask again.
    let mut heard = Vec::new();
    while heard.iter().filter(|path| **path == silent).count() < 2 {
        heard.push(PathBuf::from(next_track(&mut events).await.path));
    }
    let asked = Instant::now();
    assert!(next_track(&mut events).await.path.ends_with("second_track.mp3"), "{heard:?}");
    assert!(asked.elapsed() < Duration::from_secs(8), "silence lasted {:?}", asked.elapsed());
    assert!(!heard.iter().any(|path| path.ends_with("broken.mp3")));
    tokio::time::timeout(Duration::from_secs(5), status.wait_for(|status| !status.silent)).await.unwrap().unwrap();
    assert_eq!(engine.status().borrow().restarts, 0);
    engine.stop().await.unwrap();
}

#[tokio::test]
#[ignore = "needs Docker"]
async fn each_failure_has_its_own_message() {
    let mut lab = Lab::new("failures", 18103);
    lab.config.start_timeout = Duration::from_secs(6);

    // Icecast is down, then comes back: the stream follows without a new start.
    let engine = LiquidsoapEngine::new(lab.config.clone(), Arc::new(NoProgram));
    let error = engine.start(lab.stream()).await.unwrap_err().to_string();
    assert!(error.contains("Icecast does not answer"), "{error}");
    lab.start_icecast();
    wait_for(&engine, EngineState::Running).await;
    engine.stop().await.unwrap();

    let mut wrong = lab.config.clone();
    wrong.icecast.source_password = "wrong".into();
    let engine = LiquidsoapEngine::new(wrong, Arc::new(NoProgram));
    let error = engine.start(lab.stream()).await.unwrap_err().to_string();
    assert!(error.contains("nothing is streaming on /live"), "{error}");
    engine.stop().await.unwrap();

    let mut wrong = lab.config.clone();
    wrong.icecast.admin_password = "wrong".into();
    let engine = LiquidsoapEngine::new(wrong, Arc::new(NoProgram));
    let error = engine.start(lab.stream()).await.unwrap_err().to_string();
    assert!(error.contains("refused the admin password"), "{error}");
    engine.stop().await.unwrap();

    let mut wrong = lab.config.clone();
    wrong.command = vec!["/nowhere/liquidsoap".into()];
    let engine = LiquidsoapEngine::new(wrong, Arc::new(NoProgram));
    let error = engine.start(lab.stream()).await.unwrap_err().to_string();
    assert!(error.contains("cannot run `/nowhere/liquidsoap`"), "{error}");
    engine.stop().await.unwrap();
}

#[tokio::test]
#[ignore = "needs Docker"]
async fn plays_what_the_program_chooses() {
    let lab = Lab::new("program", 18104);
    lab.start_icecast();
    let program = Arc::new(Numbered {
        path: lab.config.media.join("second_track.mp3"),
        count: AtomicI64::new(1),
        title: Mutex::new("Été \"1\"".into()),
    });
    let engine = LiquidsoapEngine::new(lab.config.clone(), program.clone());
    let mut events = engine.events();
    engine.start(lab.stream()).await.unwrap();

    let first = next_track(&mut events).await;
    assert_eq!((first.track_id, first.kind), (Some(1), Kind::Music));
    assert_eq!(first.origin, r#"{"playlist":5,"name":"a, \"b\""}"#, "given back as it was");
    assert_eq!((first.title.as_str(), first.artist.as_deref()), ("Été \"1\"", Some("A \"quoted\" artist")));
    let second = next_track(&mut events).await;
    assert_eq!((second.track_id, second.kind), (Some(2), Kind::Jingle));
    assert_eq!(next_track(&mut events).await.track_id, Some(3));

    // Track 4 is ready in advance. A change of program replaces it, and a skip does not wait for the end of 3.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    *program.title.lock().unwrap() = "New program".into();
    engine.refresh();
    tokio::time::sleep(Duration::from_millis(700)).await;
    let asked = Instant::now();
    engine.skip().await.unwrap();
    let next = next_track(&mut events).await;
    println!("skipped in {:?}", asked.elapsed());
    assert_eq!(next.title, "New program");
    engine.stop().await.unwrap();
}

#[tokio::test]
#[ignore = "needs Docker"]
async fn a_cut_falls_on_time() {
    let lab = Lab::new("cut", 18109);
    lab.start_icecast();
    for (file, tone, seconds) in [("long.mp3", 440, 60), ("short.mp3", 1000, 2)] {
        let file = lab.config.media.join(file);
        sh(&format!("ffmpeg -v error -y -f lavfi -i sine={tone}:duration={seconds} {}", file.display()));
    }
    let program = Arc::new(Punctual { media: lab.config.media.clone(), count: AtomicI64::new(0) });
    let engine = LiquidsoapEngine::new(lab.config.clone(), program);
    let mut events = engine.events();
    engine.start(lab.stream()).await.unwrap();
    assert_eq!(next_track(&mut events).await.title, "long.mp3");
    let now = || SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs_f64();
    for _ in 0..3 {
        tokio::time::sleep(Duration::from_secs(3)).await;
        // Four seconds of the long one are on their way, and the short one only covers one and a half.
        let at = now().ceil() as i64 + LEAD + 3;
        engine.cut(at);
        assert_eq!(next_track(&mut events).await.title, "short.mp3");
        let late = now() - at as f64;
        println!("{late:+.3} s from the time asked");
        assert!(late.abs() < 0.5, "{late} s late");
        assert_eq!(next_track(&mut events).await.title, "long.mp3");
    }
    tokio::time::sleep(Duration::from_secs(3)).await;
    let asked = now();
    engine.skip().await.unwrap();
    next_track(&mut events).await;
    println!("skipped in {:.3} s", now() - asked);
    engine.stop().await.unwrap();
}

/// Twenty seconds each time, the last six under the start of the next one. A cut plays another file.
struct Mixed(PathBuf, AtomicI64);

#[async_trait]
impl Program for Mixed {
    async fn next(&self, _: Option<u64>, cut: bool) -> Option<Item> {
        let number = self.1.fetch_add(1, Ordering::SeqCst) as u64 + 1;
        let file = if cut { "signal.mp3" } else { "long.mp3" };
        let (ends_at, tail) = if cut { (None, 0.) } else { (Some(20.), 6.) };
        let mix = Mix { seconds: 6., fade_in: false };
        Some(Item { path: self.0.join(file), number, title: file.into(), ends_at, tail, mix, ..Item::default() })
    }
    async fn authorize_live(&self, _: &str, _: &str) -> bool {
        false
    }
}

#[tokio::test]
#[ignore = "needs Docker"]
async fn a_cut_falls_on_time_between_two_tracks() {
    let lab = Lab::new("between", 18110);
    lab.start_icecast();
    for (file, tone, seconds) in [("long.mp3", 440, 60), ("signal.mp3", 1000, 8)] {
        let file = lab.config.media.join(file);
        sh(&format!("ffmpeg -v error -y -f lavfi -i sine={tone}:duration={seconds} {}", file.display()));
    }
    let program = Arc::new(Mixed(lab.config.media.clone(), AtomicI64::new(0)));
    let engine = LiquidsoapEngine::new(lab.config.clone(), program);
    let mut events = engine.events();
    engine.start(lab.stream()).await.unwrap();
    assert_eq!(next_track(&mut events).await.title, "long.mp3");
    let now = || SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs_f64();
    // The next one would start after 14 seconds, and this one end after 20: before, during, and just after.
    for (seconds, others) in [(12., 0), (17., 0), (19., 0), (24., 1)] {
        let started = now();
        let at = (started + seconds).round() as i64;
        tokio::time::sleep(Duration::from_secs_f64(at as f64 - now() - (LEAD + 6) as f64)).await;
        engine.cut(at);
        for _ in 0..others {
            assert_eq!(next_track(&mut events).await.title, "long.mp3");
        }
        assert_eq!(next_track(&mut events).await.title, "signal.mp3", "{seconds}");
        let late = now() - at as f64;
        println!("{late:+.3} s from the time asked, {seconds} s after the start");
        assert!(late.abs() < 0.5, "{late} s late");
        assert_eq!(next_track(&mut events).await.title, "long.mp3");
    }
    engine.stop().await.unwrap();
}

#[tokio::test]
#[ignore = "needs Docker"]
async fn the_program_knows_what_went_on_air_despite_refreshes() {
    let lab = Lab::new("refresh", 18108);
    lab.start_icecast();
    let path = lab.config.media.join("second_track.mp3");
    let program = Arc::new(Counted { path, count: AtomicI64::new(0), aired: Mutex::default() });
    let engine = LiquidsoapEngine::new(lab.config.clone(), program.clone());
    let mut events = engine.events();
    engine.start(lab.stream()).await.unwrap();

    // The engine may start with one of its files.
    let mut heard = Vec::new();
    while heard.is_empty() {
        heard.extend(next_track(&mut events).await.track_id);
    }
    let refreshes = async {
        loop {
            engine.refresh();
            tokio::time::sleep(Duration::from_millis(70)).await;
        }
    };
    let mut unready = 0;
    let listen = async {
        while heard.len() < 6 {
            match next_track(&mut events).await.track_id {
                Some(track_id) => heard.push(track_id),
                None => unready += 1,
            }
        }
    };
    tokio::select! {
        () = refreshes => {}
        () = listen => {}
    }
    engine.stop().await.unwrap();
    let (aired, count) = (program.aired.lock().unwrap(), program.count.load(Ordering::SeqCst));
    println!("heard {heard:?} of {count}");
    // Replacing a track takes a few milliseconds: a track that ends right then gives way to a file of the engine.
    assert!(unready <= 1, "nothing was ready {unready} times");
    assert!(count > 40, "the refreshes had no effect");
    // The one that just started may not be counted yet.
    assert!(*aired == heard || *aired == heard[..5], "believed {aired:?}, heard {heard:?}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker"]
async fn what_just_started_is_never_asked_for_again() {
    let lab = Lab::new("again", 18118);
    lab.start_icecast();
    // Short, to start many of them, and slow to open because of its cover.
    let path = lab.config.media.join("short.mp3");
    let cover = "-f lavfi -i testsrc=s=1400x1400";
    sh(&format!(
        "ffmpeg -v error -f lavfi -i sine=500 {cover} -map 0 -map 1 -t 1.2 -frames:v 1 -c:v png -write_xing 0 '{}'",
        path.display()
    ));
    let program = Arc::new(Asked { path, asked: Mutex::default() });
    let engine = LiquidsoapEngine::new(lab.config.clone(), program.clone());
    let mut events = engine.events();
    engine.start(lab.stream()).await.unwrap();
    let mut heard = Vec::new();
    while heard.len() < 40 {
        heard.extend(next_track(&mut events).await.track_id);
    }
    engine.stop().await.unwrap();
    let asked = program.asked.lock().unwrap();
    // One number after the other: the first time, nothing was on air.
    let expected: Vec<_> = std::iter::once(None).chain((1..asked.len() as u64).map(Some)).collect();
    assert_eq!(*asked, expected);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker"]
async fn a_person_takes_the_air_and_gives_it_back() {
    let mut lab = Lab::new("live", 18105);
    let door = Arc::new(LiveDoor::new("127.0.0.1", 18106));
    lab.config.live = Some(door.clone());
    tokio::spawn(async move { door.serve().await });
    lab.start_icecast();
    let program = Arc::new(Numbered {
        path: lab.config.media.join("second_track.mp3"),
        count: AtomicI64::new(1),
        title: Mutex::new("Automation".into()),
    });
    let engine = LiquidsoapEngine::new(lab.config.clone(), program);
    let mut events = engine.events();
    engine.start(lab.stream()).await.unwrap();
    next_track(&mut events).await;

    let broadcast = |password: &str| {
        Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-re",
                "-f",
                "lavfi",
                "-i",
                "sine=220",
                "-t",
                "12",
                "-c:a",
                "libmp3lame",
                "-f",
                "mp3",
            ])
            .args(["-content_type", "audio/mpeg", "-ice_name", "Live show"])
            .arg(format!("icecast://ana:{password}@127.0.0.1:18106/dj"))
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    };
    assert!(!broadcast("wrong").wait().unwrap().success(), "a wrong password is refused");
    let mut show = broadcast("p\"ss: w");
    while next_event(&mut events).await != EngineEvent::LiveStarted {}
    while next_event(&mut events).await != EngineEvent::LiveStopped {}
    show.wait().unwrap();
    // The automation goes on by itself.
    next_track(&mut events).await;
    engine.stop().await.unwrap();
}

/// A song, an intro, two voices over a bed, then the same with a bed that cannot be read.
struct Voices(PathBuf, AtomicI64);

#[async_trait]
impl Program for Voices {
    async fn next(&self, _: Option<u64>, _: bool) -> Option<Item> {
        let number = self.1.fetch_add(1, Ordering::SeqCst) as u64 + 1;
        let (file, bed) = match number {
            2 => ("intro.mp3", None),
            3 | 4 => ("voice.mp3", Some((1, "the \"bed\".mp3"))),
            6 => ("voice.mp3", Some((2, "broken.mp3"))),
            7 | 8 => ("voice.mp3", Some((3, "the \"bed\".mp3"))),
            _ => ("song.mp3", None),
        };
        // The last voice comes after its bed.
        let silent = number == 7;
        let ends_at = silent.then_some(3.);
        let bed = bed.map(|(number, file)| Bed { number, path: self.0.join(file), gain: -12., ..Bed::default() });
        Some(Item { path: self.0.join(file), number, title: file.into(), ends_at, bed, silent, ..Item::default() })
    }
    async fn authorize_live(&self, _: &str, _: &str) -> bool {
        false
    }
}

// Two threads: the program still answers while this one waits for the listener.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker"]
async fn a_bed_plays_under_the_voices_only() {
    let lab = Lab::new("bed", 18111);
    lab.start_icecast();
    // The bed is shorter than the voices: it starts over.
    for (file, tone, seconds) in
        [("song", 300, 5.), ("intro", 500, 3.), ("voice", 1000, 4.), ("the \\\"bed\\\"", 3000, 2.5)]
    {
        let file = format!("{}/{file}.mp3", lab.config.media.display());
        sh(&format!("ffmpeg -v error -y -f lavfi -i sine={tone}:duration={seconds} -metadata title=Bed \"{file}\""));
    }
    std::fs::write(lab.config.media.join("broken.mp3"), "not music").unwrap();
    let engine =
        LiquidsoapEngine::new(lab.config.clone(), Arc::new(Voices(lab.config.media.clone(), AtomicI64::new(0))));
    let mut events = engine.events();
    engine.start(lab.stream()).await.unwrap();
    let mut listener = lab.listen(40, "bed", "203.0.113.9");
    let mut titles = Vec::new();
    while titles.len() < 8 {
        titles.push(next_track(&mut events).await.title);
    }
    assert_eq!(
        titles,
        ["song", "intro", "voice", "voice", "song", "voice", "voice", "song"].map(|title| format!("{title}.mp3")),
        "the bed is never announced"
    );
    listener.wait().unwrap();
    engine.stop().await.unwrap();

    let level = |tone| lab.level("bed", tone);
    let (voice, bed) = (level(1000), level(3000));
    println!("voice {voice:.0?}\nbed   {bed:.0?}");
    let spoken: Vec<_> =
        (1..voice.len() - 1).filter(|at| voice[at - 1..=at + 1].iter().all(|level| *level > -30.)).collect();
    // Two voices in a row, the voice without its bed, and the last one.
    let mut runs: Vec<Vec<usize>> = Vec::new();
    for at in spoken {
        match runs.last_mut() {
            Some(run) if run.last() == Some(&(at - 1)) => run.push(at),
            _ => runs.push(vec![at]),
        }
    }
    let [first, second, last] = &runs[..] else { panic!("{runs:?}") };
    let loud = first.iter().map(|at| bed[*at]).fold(f64::INFINITY, f64::min);
    assert!(loud > voice[first[2]] - 15., "it never stops, from one voice to the next and when it starts over");
    assert!(bed[second[2]] < loud - 20., "a voice whose bed cannot be read goes on alone");
    assert!(bed[last[2]] > loud - 2., "the next bed plays");
    let alone = (second[0]..last[0]).filter(|at| voice[*at] < -45. && bed[*at] > loud - 2.).count();
    assert!((4..=6).contains(&alone), "the bed is heard alone for three seconds before the last voice: {alone}");
    // It fades out over the half second that follows the last voice.
    let silent = (1..bed.len())
        .filter(|at| !(second[0]..last[0]).contains(at))
        .filter(|at| voice[at - 1] < -45. && voice[*at] < -45.)
        .map(|at| bed[at])
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(silent < loud - 10., "nothing of it is left under the songs and the intro");
}

/// An intro, its bed over the end of it, for less long than that end lasts, then the voice. Again and again.
struct ShortLead(PathBuf, AtomicI64);

#[async_trait]
impl Program for ShortLead {
    async fn next(&self, _: Option<u64>, _: bool) -> Option<Item> {
        // As on a busy server.
        tokio::time::sleep(Duration::from_millis(400)).await;
        let number = self.1.fetch_add(1, Ordering::SeqCst) as u64 + 1;
        let round = number.div_ceil(3);
        let bed = Bed { number: round, path: self.0.join("bed.mp3"), gain: -12., ..Bed::default() };
        let item = Item { number, ..Item::default() };
        let lead = 2.5;
        Some(match number % 3 {
            1 => {
                Item { path: self.0.join("intro.mp3"), title: "intro".into(), tail: 3.11, ends_at: Some(9.123), ..item }
            }
            2 => Item {
                path: self.0.join("voice.mp3"),
                title: "wait".into(),
                ends_at: Some(lead),
                mix: Mix { seconds: lead, fade_in: false },
                bed: Some(bed),
                silent: true,
                ..item
            },
            _ => Item { path: self.0.join("voice.mp3"), title: "voice".into(), bed: Some(bed), ..item },
        })
    }
    async fn authorize_live(&self, _: &str, _: &str) -> bool {
        false
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker"]
async fn nothing_slips_in_between_a_short_lead_and_its_voice() {
    let lab = Lab::new("lead", 18112);
    lab.start_icecast();
    for (file, tone, seconds) in [("intro", 500, 11.), ("voice", 1000, 4.), ("bed", 3000, 20.)] {
        let file = format!("{}/{file}.mp3", lab.config.media.display());
        sh(&format!("ffmpeg -v error -y -f lavfi -i sine={tone}:duration={seconds} -metadata title=Backup \"{file}\""));
    }
    let engine =
        LiquidsoapEngine::new(lab.config.clone(), Arc::new(ShortLead(lab.config.media.clone(), AtomicI64::new(0))));
    let mut events = engine.events();
    engine.start(lab.stream()).await.unwrap();
    let mut listener = lab.listen(48, "lead", "203.0.113.9");
    let mut titles = Vec::new();
    while titles.len() < 8 {
        titles.push(next_track(&mut events).await.title);
    }
    assert_eq!(titles, ["intro", "voice"].repeat(4), "no file of the backup");
    listener.wait().unwrap();
    engine.stop().await.unwrap();
    let (voice, bed) = (lab.level("lead", 1000), lab.level("lead", 3000));
    println!("voice {voice:.0?}\nbed   {bed:.0?}");
    // The bed rises within its first half second, which may only hold the start of it.
    let first = |tone: &[f64], from: usize| from + tone[from..].iter().position(|level| *level > -55.).unwrap();
    let mut from = 0;
    for _ in 0..3 {
        let (starts, speaks) = (first(&bed, from), first(&voice, from));
        assert!((4..=6).contains(&(speaks - starts)), "the voice comes two seconds and a half after its bed");
        from = speaks + 12;
    }
}

/// A filler, and a signal when it is cut.
struct Filled(PathBuf, AtomicI64);

#[async_trait]
impl Program for Filled {
    async fn next(&self, _: Option<u64>, cut: bool) -> Option<Item> {
        let number = self.1.fetch_add(1, Ordering::SeqCst) as u64 + 1;
        let (file, kind) = if cut { ("signal", Kind::Jingle) } else { ("filler", Kind::Filler) };
        let path = self.0.join(format!("{file}.mp3"));
        Some(Item { path, number, kind, title: file.into(), ..Item::default() })
    }
    async fn authorize_live(&self, _: &str, _: &str) -> bool {
        false
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker"]
async fn a_filler_fades_out_before_what_starts_on_time() {
    let lab = Lab::new("filler", 18113);
    lab.start_icecast();
    for (file, tone, seconds) in [("filler", 440, 60), ("signal", 1000, 4)] {
        let file = lab.config.media.join(format!("{file}.mp3"));
        sh(&format!("ffmpeg -v error -y -f lavfi -i sine={tone}:duration={seconds} {}", file.display()));
    }
    let program = Arc::new(Filled(lab.config.media.clone(), AtomicI64::new(0)));
    let engine = LiquidsoapEngine::new(lab.config.clone(), program);
    let mut events = engine.events();
    engine.start(lab.stream()).await.unwrap();
    let mut listener = lab.listen(40, "filler", "203.0.113.9");
    let now = || SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs_f64();
    for _ in 0..3 {
        assert_eq!(next_track(&mut events).await.title, "filler");
        tokio::time::sleep(Duration::from_secs(3)).await;
        let at = now().ceil() as i64 + LEAD + 2;
        engine.cut(at);
        assert_eq!(next_track(&mut events).await.title, "signal");
        let late = now() - at as f64;
        println!("{late:+.3} s from the time asked");
        assert!(late.abs() < 0.5, "{late} s late");
    }
    listener.wait().unwrap();
    engine.stop().await.unwrap();
    let (filler, signal) = (lab.level("filler", 440), lab.level("filler", 1000));
    println!("filler {filler:.0?}\nsignal {signal:.0?}");
    let starts = |index: &usize| signal[*index] > -30. && signal[index - 1] <= -30.;
    let starts: Vec<_> = (6..signal.len()).filter(starts).collect();
    assert!(starts.len() >= 3, "{starts:?}");
    for start in starts {
        assert!(filler[start - 2] < filler[start - 5] - 2., "it fades out");
        assert!(filler[start + 1] < filler[start - 5] - 20., "nothing of it under the next one");
    }
}
