// SPDX-License-Identifier: AGPL-3.0-only
use app::testing::{admin, configure, editor};
use laravel::http::client::Attachment;
use laravel::testing::prelude::*;
use std::os::unix::fs::PermissionsExt;

const STANDBY: &str = "/api/stations/1/standby";
const SOUND: &str = "/api/stations/1/standby/sound";

/// Ten frames of silence: MPEG-1 layer III, 128 kb/s, 44.1 kHz.
fn mp3() -> Vec<u8> {
    let mut frame = vec![0; 417];
    frame[..4].copy_from_slice(&[0xFF, 0xFB, 0x90, 0x64]);
    frame.repeat(10)
}

/// With a Liquidsoap that says a word, then plays the same frames whatever the script.
fn with_liquidsoap() -> Application {
    let folder = std::env::temp_dir().join(format!("fadrcast-tests-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let (program, sound) = (folder.join("liquidsoap"), folder.join("frames.mp3"));
    std::fs::write(&sound, [b"hello ".as_slice(), &mp3()].concat()).unwrap();
    std::fs::write(&program, format!("#!/bin/sh\ncat {}\n", sound.display())).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    // Nobody answers there.
    let program = program.to_string_lossy();
    configure().with_envs([("LIQUIDSOAP_COMMAND", program.as_ref()), ("ICECAST_PORT", "1")]).create()
}

#[laravel::test(app = with_liquidsoap)]
async fn a_station_has_a_sound_for_those_who_wait(app: Application) -> laravel::Result<()> {
    let admin = admin().await?;
    app.get(STANDBY)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_json_path("sound", false)
        .assert_json_path("ready", serde_json::Value::Null);

    let wrong = Attachment::from_data(&b"not audio at all"[..], "sound.mp3");
    app.post(SOUND)
        .acting_as(&admin)
        .attach("sound", wrong)
        .header("accept", "application/json")
        .await
        .assert_unprocessable();
    app.get(STANDBY).acting_as(&admin).await.assert_json_path("sound", false);

    let sound = Attachment::from_data(mp3(), "sound.mp3");
    app.post(SOUND).acting_as(&admin).attach("sound", sound).await.assert_ok().assert_json_path("sound", true);
    let folder = std::env::temp_dir().join(format!("fadrcast-tests-{}/data/standby", std::process::id()));
    assert_eq!(std::fs::read(folder.join("1.mp3"))?, mp3());
    assert_eq!(std::fs::read_dir(&folder)?.count(), 1, "the work files are gone");

    app.get(STANDBY).acting_as(&editor().await?).await.assert_forbidden();
    app.delete(SOUND).acting_as(&admin).await.assert_ok().assert_json_path("sound", false);
    Ok(())
}
