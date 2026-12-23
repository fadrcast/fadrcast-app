# Fadrcast

Webradio automation software written in Rust: a light, modern alternative to AzuraCast with clear audience statistics.

**Status:** early development (v0.1, nothing usable yet).

## Architecture

Rust control plane driving Liquidsoap + Icecast, behind an `Engine` trait so the audio engine can be replaced by a pure Rust one later.

| Crate | Role |
|---|---|
| `crates/core` | shared domain types (station, listener events) |
| `crates/api` | HTTP API and `fadrcast` binary ([Laravel Rust](https://laravel.com/rust), SQLite) |
| `crates/engine` | Liquidsoap + Icecast control |
| `crates/stats` | raw listener events to audience aggregates |

## Development

```sh
cp .env.example .env
cargo run -- key:generate
cargo run           # http://127.0.0.1:8080/health
cargo test
docker compose up   # Liquidsoap + Icecast, on 127.0.0.1:8000
```

## Roadmap

1. Minimal engine: a playlist streamed continuously to Icecast
2. Media library, playlists, schedule
3. Web UI
4. Statistics
5. Stabilisation, Docker, docs
6. AI features (configurable provider)

## License

[AGPL-3.0-only](LICENSE)
