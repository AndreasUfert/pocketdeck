# Firmware notes

What Pocketdeck relies on, found on a PocketBook Verse Pro (PB634) with firmware 6.10
(U634.6.10.3425). Nothing of this is documented by PocketBook; other models or firmware versions
may differ. Paths are relative to the user storage `/mnt/ext1`.

## Apps

- An app is a native ARM Linux executable (`applications/<name>.app`) using `libinkview.so`.
  The device uses soft-float glibc (`ld-linux.so.3`); Pocketdeck is built for
  `armv7-unknown-linux-gnueabi` against glibc 2.23.
- The InkView event loop must not block: a handler that waits for the network for long makes the
  firmware restart the device. Network work runs in a thread; drawing, `NetConnect` and dialogs
  stay on the main thread, timers poll the thread's state.
- `NetConnect(NULL)` connects to the last network and shows the firmware's own dialog. In flight
  mode it asks the user to switch flight mode off; `IsFlightModeEnabled()` avoids that.
- `OpenBook(path, NULL, OB_WITHRETURN)` opens a file in the reader; closing the book returns to the
  app (`Background` on open, `Foreground` on return, same process). Without the flag the reader
  returns to the home screen.
- After `Foreground` the firmware restores the app's last screen a moment later. `Repaint()` plus a
  short timer that waits for `IsTaskActive()` gets a fresh full redraw.
- The UI language is `language=` in `system/config/global.cfg` (ISO 639-1 codes; seen: `de`, `es`, `uk`, `no` (not `nb`),
  `fr`, `cs`, `sk`); it can change while the app is in
  the background, so it is read again on `Foreground`.
- Dark mode is `screen_mode_inverted=1` in `system/config/global.cfg` (0 when off). The firmware
  does not invert apps: they have to draw white on black themselves. Like the language it can
  change while the app is in the background.
- The user storage is FAT: `std::fs::copy` fails with EPERM (copies are written by hand), and
  file times are shown as UTC.
- `LoadJPEG` returned nothing for Readeck's thumbnails; Pocketdeck decodes them itself.

## Library and hidden files

- The library does not index `system/` or directories starting with a dot. Files there neither
  show up in the library nor get synced to PocketBook Cloud. Pocketdeck keeps articles in
  `.pocketdeck/`.

## Reading progress

- For files opened from outside the library, the firmware keeps notes and progress in
  `system/config/books.db` (SQLite, WAL mode). Even opening it read-only creates `-wal`/`-shm`
  files, so Pocketdeck reads a copy. `doc.read_progress` there becomes `1.0` as soon as the last
  page was shown once, so it says "has seen the end", not "where the reader stopped".
- The reader's position is in `system/state/cache/reader/<hash>/`: `position.cfg`, `pages.cfg`
  (`0.page_number`) and `settings.cfg` (`page_count`). The hash could not be derived from path or
  content, and the cache only keeps the last four books. Pocketdeck therefore remembers which
  article it opened and when, and on return takes the cache entry whose `position.cfg` was written
  after that. The firmware writes it at about the time the app gets `Foreground`, so the app
  retries for a few seconds.
- Pocketdeck's rule: the page an article is left on counts; leaving it on the last page means
  read.

## App list (`system/config/desktop/view.json`)

- The file documents its format in its `_comment` fields. User apps go under `"applications"` as
  `"U_<name>"` (`<name>` = file name without `.app`) with `path`, `title`, `icon`,
  `focused_icon`; groups under `"view"."groups"` list app keys.
- `path` must be **absolute** (`/mnt/ext1/applications/<name>.app`); with the relative form from
  the firmware's own example the launcher opened the library instead of the app.
- Icon paths must be **relative** to the user storage (`applications/icons/<name>.bmp`); absolute
  ones were not shown.
- Changes show after a restart of the reader. `hash.txt` next to it holds an MD5 of the original
  `view.json`, apparently to detect user changes on firmware updates.
- The task list (task manager) does not use `view.json`: it shows the file name and a default
  icon unless the app calls `SetTaskParameters(GetCurrentTask(), appname, name, icon,
  TASK_DONTCHANGE)` (icon from `LoadBitmap`) and `SetSubtaskInfo(task, 0, name, NULL)` at start.
- The firmware's icons are line drawings, roughly 75 px high on a 128 px square; in dark mode it
  inverts all icons, user icons included.

## Readeck side

- Sign-in: OAuth device code flow (`/api/oauth/client`, `/api/oauth/device`, `/api/oauth/token`,
  revoke via `/api/oauth/revoke`). The client registration needs an https `client_uri` that
  resolves to a public address.
- `PATCH /api/bookmarks/<id>` with `read_progress` (percent) or `is_archived`.
- EPUB: `GET /api/bookmarks/<id>/article.epub`; downloading does not change the reading state.
