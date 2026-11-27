# Pocketdeck – Readeck client for PocketBook

Pocketdeck brings the unread articles from your [Readeck](https://readeck.org) instance to a
PocketBook e-reader and opens them in the reader's own book viewer.

- **One tap:** open the app, new articles are downloaded as EPUB, tap one to read it.
- **Progress goes back to Readeck:** the page you leave an article on is reported as reading
  progress, and progress made elsewhere (e.g. on your phone) shows up on the reader.
- **Nothing piles up:** an article you finished is archived in Readeck after 7 days and removed
  from the reader. Archived or deleted in Readeck? Gone from the reader at the next sync.
- **Stays out of the library:** articles live in a hidden folder, not in the reader's library or
  PocketBook Cloud.
- **Offline friendly:** in flight mode the app just shows what is already on the device and
  syncs once flight mode is off.
- **No password on the device:** sign-in uses Readeck's device code flow. The app shows a code,
  you confirm it in Readeck on your phone.
- 20 languages, following the reader's language (see [Languages](#languages)), and the reader's
  dark mode.

Not affiliated with Readeck or PocketBook.

<p>
  <img src="docs/screenshots/list.png" width="268" alt="Article list with thumbnails, site, reading time and state">
  <img src="docs/screenshots/settings.png" width="268" alt="Settings: server, account, sync, sign out, remove">
</p>
<p>
  <img src="docs/screenshots/sign-in.png" width="268" alt="Sign-in screen with the address to open and the code to confirm">
  <img src="docs/screenshots/search.png" width="268" alt="List filtered by a search">
</p>

<sub>Thumbnails in the screenshots are pixelated; they show the articles' own pictures on the device.</sub>

## Status

Pocketdeck is a small project, made for one reader in one household and in daily use there.
It does what it does reliably, but it is young: expect rough edges on devices and firmware
versions nobody has tried yet.

- **Tested:** PocketBook Verse Pro (PB634), firmware 6.10 (U634.6.10.3425), Readeck 0.23.
- **Probably works:** other PocketBook models with firmware 6.10.
- **Untested:** other firmware versions (see [Compatibility](#compatibility)).

Bug reports, reports from other devices, translations and pull requests are welcome. Please open
an [issue](https://github.com/AndreasUfert/pocketdeck/issues).

## Installing

1. Download `pocketdeck-<version>.zip` from the [releases](https://github.com/AndreasUfert/pocketdeck/releases),
   unzip it and check `pocketdeck.app` against `SHA256SUMS` (`shasum -a 256 pocketdeck.app`).
2. Connect the reader via USB and copy `pocketdeck.app` into the folder `applications/` on the reader.
3. Eject. In the app list the app shows up as **@pocketdeck** (its file name). Start it once:
   it adds its proper name and icon to the app list.
4. Restart the reader. From now on it is listed as **Pocketdeck** with its icon.

**On macOS:** `pocketdeck.app` is a Linux program for the reader, not a Mac app. Finder may call it
damaged if you open it; that is expected. Copy it in Terminal rather than with Finder, which leaves
`._` files on the reader:

```sh
cp -X pocketdeck.app /Volumes/<reader>/applications/
dot_clean -m /Volumes/<reader>/applications
```

**Updating:** copy the new `pocketdeck.app` over the old one. Sign-in, articles and reading
progress are kept.

## Setting up

1. Start Pocketdeck. It asks for the address of your Readeck server, e.g.
   `https://readeck.example.org`.
2. The app connects to Wi-Fi and shows a **code** and an address.
3. On your phone or computer, signed in to Readeck as the person who will read on this device,
   open the address and confirm the code (valid for a few minutes).
4. The app downloads your unread articles. Done.

The reader needs to reach your Readeck server over HTTPS. The app brings its own list of
certificate authorities, so a certificate from a public CA (e.g. Let's Encrypt) works out of the
box; a self-signed certificate does not.

## Using it

- **Open the app:** it syncs right away (new articles, progress, clean-up) and shows the list
  meanwhile. The line under the title says what it is doing.
- **Read:** tap an article. It opens in the reader. Close the book (back arrow) to return to the
  list.
- **Turn list pages:** with the page buttons.
- **Search:** the magnifier filters the list by title and site; the cross clears the search.
- **Long press** an article (hold for about half a second) to open its menu; tap outside to close it:
  - **Archive now:** archives it in Readeck and removes it from the reader.
  - **Mark as unread:** sets its progress back to 0 %.
  - **Add to favourites** / **Remove from favourites:** marks it as favourite in Readeck (shown
    with a star). Favourites are archived like any other article and stay findable in Readeck.
- **Settings** (gear icon): server address, sign in or out, **Sync now**, remove the app.
- **Flight mode:** the app does not try to connect and shows what is on the device. Reading
  progress is kept and sent once flight mode is off; the app then syncs by itself.

The list shows for each article its site, reading time and state: *new*, a percentage, or *read*;
favourites have a star.

## Languages

English, German, Spanish, French, Italian, Dutch, Portuguese, Polish, Czech, Slovak, Slovenian,
Croatian, Romanian, Ukrainian, Russian, Danish, Norwegian, Swedish, Finnish and Turkish. The app
follows the language set on the reader; for any other language it uses English.

The translations were made with AI. German has been checked by a native speaker, the others not
yet; English, German, Spanish, French, Slovak, Czech, Ukrainian and Norwegian are confirmed to work on a device. Corrections are very
welcome: each language is one table in [`src/i18n.rs`](src/i18n.rs). If the app stays in English
although your reader is set to one of these languages, please open an issue with the value of
`language=` in `system/config/global.cfg`.

## How Pocketdeck decides

- **Readeck is the source of truth.** The reader holds the unread, non-archived articles of
  your Readeck account. An article archived or deleted in Readeck is removed from the reader at
  the next sync.
- **Reading progress:** the page you leave an article on counts. Leaving it on the last page
  means read (100 %); flipping to the end to look at the sources and going back does not. Every
  change is sent to Readeck. A value changed in Readeck since the last sync (e.g. read further on
  your phone) is taken over, unless the reader has a newer change of its own that was not sent
  yet.
- **Archiving:** an article that has been read for **7 days** is archived in Readeck and removed
  from the reader at the next sync. Opening it again and leaving it before the end stops the
  clock.
- **Only articles:** Readeck bookmarks of type *article* with extracted content. Photos and
  videos are skipped.

## Privacy and data

- The app talks to **your Readeck server only**: no telemetry, no other servers. During sign-in it
  registers itself with your server as an OAuth client named "Pocketdeck (PocketBook)", with this
  project page as its address.
- The token may read and change bookmarks (`bookmarks:read`, `bookmarks:write`): needed to report
  progress and to archive. It is stored on the reader in `system/config/pocketdeck/token` and can
  be revoked any time in Readeck or with **Sign out** in the app.

### Where things are on the reader

| Path | Content |
|---|---|
| `applications/pocketdeck.app` | the app |
| `applications/icons/pocketdeck*.bmp` | icons for the app list |
| `.pocketdeck/` | articles (`<id>.epub`), thumbnails, list index, reading progress |
| `system/config/pocketdeck/` | server address, token, log (`log.txt`), backup of `view.json` |
| `system/config/desktop/view.json` | the firmware's app list; the app adds the entry `U_pocketdeck` |

`.pocketdeck/` belongs to the app: files you put there may be deleted.

## Troubleshooting

| Message or behaviour | What it means |
|---|---|
| *No Wi-Fi – showing what is already here* | The reader could not connect to Wi-Fi. |
| *Readeck not reachable – showing what is already here* | Wi-Fi works, but the server does not answer (address, DNS, firewall, server down). |
| *Readeck has a problem (5xx) – try again later* | The server answered with an error. Check Readeck's logs. |
| *No Readeck at this address (Settings → Server)* | The address points to something that is not Readeck, or to the wrong path. |
| *Device storage is full* | Free some space on the reader. |
| The sign-in code appears again | The token was revoked in Readeck. Confirm the new code. |
| No name or icon in the app list | Restart the reader once after the first start. |

Details of every error are in `system/config/pocketdeck/log.txt`; please attach the relevant part
to bug reports (it contains no token).

## Removing

Settings (gear icon) → **Remove Pocketdeck from this device**. This revokes the app's token in
Readeck, removes the app list entry and icons, deletes the downloaded articles, the app's data and
the app itself. Your articles stay in Readeck. The app list updates after a restart of the reader.

## Compatibility

The app loads the firmware's `libinkview.so` at runtime through
[inkview-rs](https://github.com/simmsb/inkview-rs), whose bindings exist per SDK version. Releases
are built with the feature `sdk-6-10` for firmware 6.10. For other firmware lines, building with
`sdk-5-19`, `sdk-6-5`, `sdk-6-8` or `sdk-6-11` may work; this is untested. If you try it, please
report the result in an issue.

How the app finds reading positions and registers in the app list relies on undocumented firmware
behaviour, described in [docs/firmware-notes.md](docs/firmware-notes.md). A firmware update may
change it.

## Development

Requires Docker. The build image contains Rust, Zig and
[cargo-zigbuild](https://github.com/rust-cross/cargo-zigbuild); the app is cross-compiled for
`armv7-unknown-linux-gnueabi` against glibc 2.23.

| Script | Purpose |
|---|---|
| `scripts/build.sh` | build `out/pocketdeck.app` |
| `scripts/test.sh` | run the unit tests on the host |
| `scripts/cli.sh` | build and run `readeck-cli`, to try the Readeck side (sign-in, list, download) without a reader: `READECK_URL=https://readeck.example.org scripts/cli.sh login` |
| `scripts/icons.sh` | render the icons in `assets/` |
| `scripts/release.sh` | tag a release; GitHub Actions then builds and publishes it |

GitHub Actions tests and builds every push (the app is attached to each run) and builds the
releases from their tags, so every published binary comes from a visible commit.

**Builds are reproducible:** `scripts/build.sh` always builds on `linux/amd64` (emulated on ARM
machines such as Apple silicon, so a bit slower there), like GitHub Actions. The same commit gives
the same `pocketdeck.app`, byte for byte, so you can check a release against `SHA256SUMS` by
building the tagged commit yourself.

There is no emulator: changes to the app are tested by copying it to a reader. Code layout and
rules for contributors (and AI agents): [AGENTS.md](AGENTS.md). Device internals:
[docs/firmware-notes.md](docs/firmware-notes.md).

## How this was made

Pocketdeck was built with [Claude](https://claude.ai) (AI), which wrote much of the code. The
design, the decisions and all testing on a real reader were done by me. Commits written together
with Claude say so in a `Co-Authored-By` line.

## Credits

- [Readeck](https://readeck.org) by Olivier Meunier, whose logo the icon is derived from.
- [inkview-rs](https://github.com/simmsb/inkview-rs), Rust bindings for PocketBook's InkView.
- [plop-reader](https://github.com/pmartin/plop-reader), a wallabag client for PocketBook, which
  showed that this kind of app works on these devices.

## License

- Code: [MIT](LICENSE).
- The icon (`assets/logo.svg`, `assets/icon.svg` and the files generated from them in
  `assets/icons/`) is derived from the Readeck logo and is licensed under
  [AGPL-3.0-only](LICENSES/AGPL-3.0-only.txt), see [assets/README.md](assets/README.md).
  The app embeds the icon files for the app list.
