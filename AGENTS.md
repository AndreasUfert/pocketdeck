# AGENTS.md

Notes for AI coding agents (and humans) working on this repository. User documentation:
`README.md`; device internals: `docs/firmware-notes.md`.

## Project

Pocketdeck is a native PocketBook app (Rust, [inkview-rs](https://github.com/simmsb/inkview-rs),
feature `sdk-6-10`) that syncs unread articles from a Readeck instance as EPUB, opens them in the
firmware's reader, reports reading progress back and archives finished articles.

| Path | Content |
|---|---|
| `src/bin/pocketdeck.rs` | the app: UI, event loop, timers, sync worker |
| `src/readeck.rs`, `src/auth.rs` | Readeck API client, OAuth device code flow |
| `src/sync.rs`, `src/tracking.rs` | local article folder, reading progress and archiving rules |
| `src/readercache.rs`, `src/progress.rs` | reading position from the firmware's files |
| `src/desktop.rs` | entry in the firmware's app list (`view.json`) |
| `src/i18n.rs` | UI strings: English source, translations looked up by the English text |
| `src/bin/readeck-cli.rs` | host tool for the Readeck side |
| `assets/` | icon sources (AGPL-3.0-only, see `assets/README.md`), `scripts/icons.sh` renders them |

## Build and test

- `scripts/build.sh` cross-builds in Docker (`docker/Dockerfile`) → `out/pocketdeck.app`.
- `scripts/test.sh` runs the unit tests on the host inside the same image.
- There is no emulator: behaviour on the device is tested by copying the app to a reader.
  Never mount the reader's USB volume into a container (Docker Desktop keeps files open and the
  reader can't be ejected); copy files off the reader first.

## Rules

- The InkView event loop must never block (the firmware restarts the device). Network and other
  slow work belongs in a thread that only touches shared state; InkView calls stay on the main
  thread.
- Treat the reader's own files as read-only, except `view.json` (our entry only, with a backup).
  Read SQLite databases of the firmware from a copy.
- No tokens, passwords, server addresses or other personal details in code, comments, docs or
  commits. Placeholders in examples: `https://readeck.example.org`.
- Code, comments and docs in English. New UI strings go through `tr`/`Msg` and get a German
  translation in `src/i18n.rs`.
