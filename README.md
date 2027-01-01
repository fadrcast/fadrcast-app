# Fadrcast

Webradio automation software written in Rust: a light, modern alternative to AzuraCast with clear audience statistics.

**Status:** early development (v0.2). The whole chain works, but it has not run for long on a public station yet. The interface and the documentation are in French.

- Media library, playlists, clocks, weekly schedule, crossfade and loudness normalisation
- Live shows from BUTT, Mixxx or any Icecast source client
- Audience statistics: listeners, listening time, retention, and which tracks make people leave
- Stays on air through crashes, a full disk, broken files and silence
- One binary, SQLite, no other service than Icecast

## Install

[Documentation](docs/README.md) (in French). With Docker:

```sh
git clone https://github.com/fadrcast/fadrcast-app.git
cd fadrcast-app/docker && mkdir media && sudo chown 1000:1000 media && docker compose up -d
```

## Architecture

Rust control plane driving Liquidsoap + Icecast, behind an `Engine` trait so the audio engine can be replaced by a pure Rust one later.

| Folder | Role |
|---|---|
| `crates/api` | HTTP API and `fadrcast` binary ([Laravel Rust](https://laravel.com/rust), SQLite) |
| `crates/engine` | Liquidsoap + Icecast control |
| `crates/updater` | installs new versions, with Docker Compose |
| `crates/library` | audio files: tags, loudness |
| `crates/schedule` | schedule and choice of tracks |
| `crates/stats` | from raw connections to audience figures |
| `crates/core` | shared types |
| `web` | interface (SvelteKit), compiled into the binary |

## Development

Rust 1.99, Node.js 24 and Docker.

```sh
cp .env.example .env             # then fill in both Icecast passwords
(cd web && npm ci && npm run build)
cargo run -- key:generate
cargo run -- icecast:config && docker compose up -d
cargo run                        # http://localhost:8080
cargo test --workspace
```

## License

[AGPL-3.0-only](LICENSE)
