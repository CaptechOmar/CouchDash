# Working on BrewDash

## Rules
- Conventional Commits for every commit and PR title.
- No private details anywhere in the repo, commits or PRs: no LAN addresses, hostnames, API keys, SSH aliases or personal paths. Tests use generic private addresses such as `192.168.1.20` or `fd00::1`.
- Tests never contact real services or a TV. All network code goes through `core::http::Transport`; tests use `domain::api::fake::Fake`, previews use `tools/mock-server.mjs`, whose data lives in `tools/mock-data.mjs` (also the browser demo's data: keep it invented and generic).
- License: Apache-2.0. Keep `NOTICE` up to date when adding third-party material, and mark adapted files at the top. After changing `Cargo.lock` or adding a font, icon set, bundled library or adapted code, run `node tools/third-party-licenses.mjs` (add new non-crate material to its `extra` list) and commit `licenses/` with the change.
- Missing assets (icons, images, fonts): flag them and ask; do not invent placeholders.
- Desktop tests do not prove TV behaviour; say so when reporting.

## Checks
```sh
cargo fmt --all -- --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo clippy --locked --all-targets --features webos -- -D warnings
node tools/third-party-licenses.mjs --check
```
Before reporting UI work, run `sh tools/screenshots.sh` and look at the result. `sh tools/startup-smoke.sh <binary>` starts the app the way webOS does (launch JSON in `argv[1]`, unwritable home) and must pass: the app must never refuse to start over arguments or storage.
In WSL, build from the Linux side and set `CARGO_TARGET_DIR` to a Linux path (for example `~/.cache/brewdash-target`); builds on `/mnt/<drive>` are slow.

## Security
- API keys and proxy passwords are masked on screen (`config::mask`) and redacted from `Debug`.
- Settings are written atomically with mode 0600.
- Host and base-URL input is validated (`config::valid_host`, `normalize_base_url`); the HTTP client never follows redirects, so keys are not replayed elsewhere.
