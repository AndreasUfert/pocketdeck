# Pocketdeck – Readeck client for PocketBook

Pocketdeck brings the unread articles from your [Readeck](https://readeck.org) instance to a
PocketBook e-reader and opens them in the reader's own book viewer.

- **One tap:** open the app, new articles are downloaded as EPUB, tap one to read it.
- **Progress goes back to Readeck:** the page you leave an article on is reported as reading
  progress, and progress made elsewhere (e.g. on your phone) shows up on the reader.
- **Nothing piles up:** an article you finished is archived in Readeck after 7 days and removed
  from the reader. Archived or deleted in Readeck? Gone from the reader at the next sync.
  Long press an article to archive it right away or to mark it as unread.
- **Stays out of the library:** articles live in a hidden folder, not in the reader's library or
  PocketBook Cloud.
- **Offline friendly:** in flight mode the app just shows what is already on the device and
  syncs once flight mode is off.
- **No password on the device:** sign-in uses Readeck's device code flow. The app shows a code,
  you confirm it in Readeck on your phone.
- English, German, Spanish and French, following the reader's language. Adding a language is
  one table in `src/i18n.rs`.

Not affiliated with Readeck or PocketBook.

## Status

Early, but in daily use. Tested on a **PocketBook Verse Pro (PB634) with firmware 6.10**. Other
devices with firmware 6.10 will probably work; older firmware needs a different SDK feature (see
[Building](#building)) and is untested.

## Installing

1. Connect the reader via USB.
2. Download `pocketdeck.app` from the [releases](https://codeberg.org/AndreasUfert/pocketdeck/releases)
   and copy it into the folder `applications/` on the reader.
   On macOS: `cp -X pocketdeck.app /Volumes/<reader>/applications/ && dot_clean -m /Volumes/<reader>/applications`
   (otherwise macOS leaves `._` files behind).
3. Eject, start **Pocketdeck** from the app list.
4. Enter the address of your Readeck server, then confirm the code shown on the reader in Readeck.

On first start the app adds its name and icon to the app list (`system/config/desktop/view.json`,
a backup of the original is kept). They appear after the next restart of the reader.

## Removing

Settings (gear icon) → **Remove Pocketdeck from this device**. This revokes the app's token in
Readeck, removes the app list entry and icons, deletes the downloaded articles, the app's data and
the app itself. Your articles stay in Readeck.

## Where things are on the reader

| Path | Content |
|---|---|
| `applications/pocketdeck.app` | the app |
| `applications/icons/pocketdeck*.bmp` | icons for the app list |
| `.pocketdeck/` | articles (`<id>.epub`), thumbnails, list index, reading progress |
| `system/config/pocketdeck/` | server address, token, log (`log.txt`) |

## Building

Requires Docker. The build image contains Rust, Zig and
[cargo-zigbuild](https://github.com/rust-cross/cargo-zigbuild); the app is cross-compiled for
`armv7-unknown-linux-gnueabi` against glibc 2.23 and uses
[inkview-rs](https://github.com/simmsb/inkview-rs) (feature `sdk-6-10`).

```sh
scripts/build.sh          # → out/pocketdeck.app
```

`scripts/test.sh` runs the unit tests. `scripts/release.sh` tags a release, builds it into
`dist/` and, with `--publish`, uploads it to Codeberg.

`scripts/cli.sh` builds and runs `readeck-cli`, a small host tool to try the Readeck side
(sign-in, list, download) without a reader:

```sh
READECK_URL=https://readeck.example.org scripts/cli.sh login
```

Technical notes about the firmware (where it keeps reading progress, how the app list works, …):
[docs/firmware-notes.md](docs/firmware-notes.md).

## How this was made

Pocketdeck was built with [Claude](https://claude.ai) (AI), which wrote much of the code. The
design, the decisions and all testing on a real reader were done by me. Commits written together
with Claude say so in a `Co-Authored-By` line.

## License

- Code: [MIT](LICENSE).
- The icon (`assets/logo.svg`, `assets/icon.svg` and the files generated from them in
  `assets/icons/`) is derived from the Readeck logo and is licensed under
  [AGPL-3.0-only](LICENSES/AGPL-3.0-only.txt), see [assets/README.md](assets/README.md).
  The app embeds the icon files for the app list.
