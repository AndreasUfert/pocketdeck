//! Pocketdeck, a Readeck client for PocketBook: shows the local article list at once, syncs in a
//! worker thread, opens an article in the built-in reader on tap. Never deletes anything (yet).
//!
//! Threads: the InkView event loop, drawing and NetConnect stay on the main thread. Login and
//! downloads run in a worker that only touches `STATE`; a timer on the main thread redraws when
//! the state changed. Blocking the event loop for long makes the firmware restart the device.
//!
//! Log for debugging: /mnt/ext1/system/config/pocketdeck/log.txt

use anyhow::{bail, Result};
use inkview::bindings::{self, Inkview, APPLICATION_ATTRIBUTE_APPLICATION_READER};
use inkview::event::Key;
use inkview::Event;
use pocketdeck::sync::{self, Article};
use pocketdeck::config::{self, Config};
use pocketdeck::i18n::{fill, tr, Msg, UiError};
use pocketdeck::{agent, auth, progress, readeck, readeck::Client, readercache, store, tracking};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::{c_int, c_void, CString};
use std::io::Write;
use std::path::Path;
use std::time::{Duration, SystemTime};
use std::sync::Mutex;

const STATE_DIR: &str = "/mnt/ext1/system/config/pocketdeck";
/// The library skips dot directories, so articles stay out of it (and out of PocketBook Cloud),
/// see docs/firmware-notes.md.
const ARTICLE_DIR: &str = "/mnt/ext1/.pocketdeck";

const FONT: &str = "LiberationSans";
const HEADER_H: c_int = 170;
const FOOTER_H: c_int = 90;
const ROW_H: c_int = 198;
const THUMB_W: c_int = 220;
const THUMB_H: c_int = 124;
/// Grace period: read articles stay this long, then they are archived and removed.
const ARCHIVE_AFTER_SECS: u64 = 7 * 24 * 3600;
/// Press longer than this opens the article menu.
const LONG_PRESS: Duration = Duration::from_millis(600);
/// Movement in pixels that still counts as holding still.
const MOVE_SLOP: c_int = 30;
/// Progress from which an article counts as read.
const READ_DONE: f32 = 0.99;
const MARGIN: c_int = 40;
/// Header icons (gear, magnifier) and their tap areas, top right.
const ICON: c_int = 60;
const ICON_TAP: c_int = 110;
/// Clear-search cross at the right end of the status line.
const CROSS: c_int = 30;
/// Favourite star in the list.
const STAR: c_int = 26;
const SETTINGS_ROW_H: c_int = 150;

// ---------------------------------------------------------------------------------------------
// Shared state (worker writes, main thread reads and draws)

#[derive(Default)]
struct State {
    /// Line under the title: what the sync is doing or its result.
    status: Msg,
    /// Shown full screen while waiting for the device-flow approval.
    login: Option<auth::UserPrompt>,
    /// Sorted for display: unread and started first, read ones at the end.
    articles: Vec<Article>,
    /// Reading progress per article ID from the firmware's books.db.
    progress: HashMap<String, f32>,
    /// Favourites changed on the device and not yet in Readeck (wins over `Article::is_marked`).
    marks: HashMap<String, bool>,
    busy: bool,
    dirty: bool,
    /// Settings screen instead of the list.
    settings: bool,
    /// From config.json, for the settings screen.
    server: Option<String>,
    user: Option<String>,
    /// A token is stored (settings show "Sign out" instead of "Sign in").
    signed_in: bool,
    /// Search text; the list shows only matching articles.
    query: Option<String>,
    /// Flight mode was on at the last check: no network, sync and sign-in greyed out.
    flight: bool,
}

impl State {
    /// Articles shown in the list (filtered by the search).
    fn visible(&self) -> Vec<Article> {
        match &self.query {
            None => self.articles.clone(),
            Some(q) => {
                let q = q.to_lowercase();
                self.articles
                    .iter()
                    .filter(|a| a.title.to_lowercase().contains(&q) || a.site_name.to_lowercase().contains(&q))
                    .cloned()
                    .collect()
            }
        }
    }

    /// Text of the status line: the search while searching, else the sync status.
    fn status_line(&self) -> String {
        match &self.query {
            Some(q) => fill(tr("Search: {q}"), &[("q", q)]),
            None => self.status.render(),
        }
    }
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn update(f: impl FnOnce(&mut State)) {
    let mut guard = STATE.lock().unwrap();
    let s = guard.get_or_insert_with(State::default);
    f(s);
    // Newest first within each group; read articles go to the end.
    let progress = &s.progress;
    let is_read = |a: &Article| progress.get(&a.id).is_some_and(|p| *p >= READ_DONE);
    s.articles.sort_by(|a, b| is_read(a).cmp(&is_read(b)).then(b.created.cmp(&a.created)));
    s.dirty = true;
}

fn tracking() -> tracking::Tracking {
    tracking::Tracking::load(Path::new(ARTICLE_DIR))
}

fn save_tracking(t: &tracking::Tracking) {
    if let Err(e) = t.save() {
        log(&format!("progress.json: {e:#}"));
    }
}

/// Re-reads the reading progress: our own tracking ("the last position counts", refreshed from
/// the reader cache); books.db only for articles we have no record of (opened outside the app).
/// No InkView calls, so the worker may use it too.
fn load_progress() {
    let mut tr = tracking();
    if tr.refresh_from_cache(Path::new(readercache::READER_CACHE)) {
        save_tracking(&tr);
    }
    let mut merged = tr.progress();
    let work = Path::new(STATE_DIR).join("books-copy");
    match progress::read_progress(Path::new(progress::BOOKS_DB), ARTICLE_DIR, &work) {
        Ok(fw) => {
            for (id, p) in fw {
                merged.entry(id).or_insert(p);
            }
        }
        Err(e) => log(&format!("progress: {e:#}")),
    }
    let marks = tr.pending_marks().into_iter().collect();
    update(|s| {
        s.progress = merged;
        s.marks = marks;
    });
}

/// Favourite as shown in the list.
fn is_favourite(s: &State, a: &Article) -> bool {
    s.marks.get(&a.id).copied().unwrap_or(a.is_marked)
}

/// Sends the progress to Readeck right away if Wi-Fi is up; otherwise the next sync does.
fn report_progress() {
    if !tracking().has_pending() {
        return;
    }
    let online = unsafe { iv().QueryNetwork() } as u32 & bindings::NET_CONNECTED != 0;
    let busy = STATE.lock().unwrap().as_ref().is_some_and(|s| s.busy);
    if online && !busy {
        std::thread::spawn(push_pending);
    }
}

/// Worker: sends changed progress (no-op without server or token).
fn push_pending() {
    let state = Path::new(STATE_DIR);
    let (Some(server), Ok(Some(token))) = (Config::load(state).server, store::load_token(state)) else {
        return;
    };
    let client = Client::new(agent(), &server, &token);
    let mut tr = tracking();
    if !tr.has_pending() {
        return;
    }
    let (sent, failed) = tr.push(&client);
    save_tracking(&tr);
    log(&format!("reported progress: {sent} sent, {failed} failed"));
}

/// After returning from the reader: the newest reader-cache entry is the book we opened.
/// The firmware writes it at about the moment we get Foreground, so this is retried.
/// Returns true once recorded (or given up); false to try again later.
fn record_return(give_up: bool) -> bool {
    let Some((id, opened)) = LAST_OPEN.with(|c| c.take()) else {
        return true;
    };
    // FAT timestamps have 2 s resolution.
    let since = opened - Duration::from_secs(3);
    match readercache::newest_since(Path::new(readercache::READER_CACHE), since) {
        Some(entry) => {
            log(&format!("progress {id}: page {} of {} ({})", entry.page, entry.pages, entry.hash));
            let mut tr = tracking();
            tr.record_read(&id, &entry);
            save_tracking(&tr);
            true
        }
        None if give_up => {
            log(&format!("progress {id}: no reader cache entry"));
            true
        }
        None => {
            LAST_OPEN.with(|c| c.set(Some((id, opened))));
            false
        }
    }
}

// Main-thread-only data.
thread_local! {
    static IV: Cell<Option<&'static Inkview>> = const { Cell::new(None) };
    static PAGE: Cell<usize> = const { Cell::new(0) };
    /// Article opened last and when, to match the reader cache on return.
    static LAST_OPEN: Cell<Option<(String, SystemTime)>> = const { Cell::new(None) };
    /// Signature of what the list area showed at the last full draw (None = nothing drawn yet).
    static DRAWN: Cell<Option<u64>> = const { Cell::new(None) };
    /// Attempts of the delayed redraw after Foreground.
    static REDRAW_TRIES: Cell<u32> = const { Cell::new(0) };
    /// A delayed redraw is scheduled (Show and Foreground both arrive on return).
    static REDRAW_PENDING: Cell<bool> = const { Cell::new(false) };
    /// Position of the current touch while it may still become a long press.
    static PRESS: Cell<Option<(c_int, c_int)>> = const { Cell::new(None) };
    /// Article the menu was opened for.
    static MENU_ARTICLE: RefCell<Option<Article>> = const { RefCell::new(None) };
    /// Scaled thumbnails per article ID (null = no picture), loaded once.
    static THUMBS: RefCell<HashMap<String, *mut bindings::ibitmap>> = RefCell::new(HashMap::new());
}

extern "C" {
    fn malloc(n: usize) -> *mut c_void;
    fn free(p: *mut c_void);
}

/// Builds an 8-bit grayscale InkView bitmap (malloc'ed, as the firmware's own bitmaps).
fn make_bitmap(g: &pocketdeck::thumb::Gray) -> *mut bindings::ibitmap {
    let header = std::mem::size_of::<bindings::ibitmap>();
    unsafe {
        let p = malloc(header + g.pixels.len()) as *mut bindings::ibitmap;
        if p.is_null() {
            return p;
        }
        (*p).width = g.width as u16;
        (*p).height = g.height as u16;
        (*p).depth = 8;
        (*p).scanline = g.width as u16;
        let data = (p as *mut u8).add(header);
        std::ptr::copy_nonoverlapping(g.pixels.as_ptr(), data, g.pixels.len());
        p
    }
}

/// Thumbnail bitmap for an article, scaled to the thumbnail box (cached).
fn thumb(id: &str) -> *mut bindings::ibitmap {
    THUMBS.with(|t| {
        *t.borrow_mut().entry(id.to_string()).or_insert_with(|| {
            let path = sync::thumb_path(Path::new(ARTICLE_DIR), id);
            if !path.exists() {
                return std::ptr::null_mut();
            }
            // Decoded here: the firmware's LoadJPEG returned NULL for Readeck's thumbnails.
            match pocketdeck::thumb::load_gray(&path, THUMB_W as usize, THUMB_H as usize) {
                Ok(g) => make_bitmap(&g),
                Err(e) => {
                    log(&format!("thumb {id}: {e:#}"));
                    std::ptr::null_mut()
                }
            }
        })
    })
}

#[allow(dead_code)]
fn drop_thumbs() {
    THUMBS.with(|t| {
        for (_, b) in t.borrow_mut().drain() {
            if !b.is_null() {
                unsafe { free(b.cast()) };
            }
        }
    });
}

fn iv() -> &'static Inkview {
    IV.with(|c| c.get().expect("inkview not loaded"))
}

// ---------------------------------------------------------------------------------------------

/// Set once the app removed itself: logging would create the state directory again.
static UNINSTALLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn log(msg: &str) {
    if UNINSTALLED.load(std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let _ = std::fs::create_dir_all(STATE_DIR);
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(Path::new(STATE_DIR).join("log.txt"))
    {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(f, "{secs} {msg}");
    }
}

fn cstr(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}

// ---------------------------------------------------------------------------------------------
// Drawing (main thread)

fn rows_per_page() -> usize {
    let iv = iv();
    let h = unsafe { iv.ScreenHeight() };
    ((h - HEADER_H - FOOTER_H) / ROW_H).max(1) as usize
}

fn text(x: c_int, y: c_int, w: c_int, h: c_int, size: c_int, color: u32, s: &str, flags: u32) {
    let iv = iv();
    unsafe {
        let font_name = cstr(FONT);
        let font = iv.OpenFont(font_name.as_ptr(), size, 0);
        iv.SetFont(font, color as c_int);
        let t = cstr(s);
        iv.DrawTextRect(x, y, w, h, t.as_ptr(), flags as c_int);
        iv.CloseFont(font);
    }
}

/// Fingerprint of everything except the status line; if unchanged, only the status is redrawn.
fn list_signature() -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let guard = STATE.lock().unwrap();
    if let Some(s) = guard.as_ref() {
        s.login.as_ref().map(|p| p.user_code.clone()).hash(&mut h);
        (s.settings, &s.server, &s.user, s.signed_in, &s.query, s.flight).hash(&mut h);
        for a in &s.visible() {
            a.id.hash(&mut h);
            s.progress.get(&a.id).map(|p| (p * 100.0).round() as i32).hash(&mut h);
            is_favourite(s, a).hash(&mut h);
        }
    }
    PAGE.with(|p| p.get()).hash(&mut h);
    h.finish()
}

/// Redraws only the header (status line) with a partial e-ink update: no flashing.
fn draw_status() {
    let iv = iv();
    let (status, searching) = {
        let mut guard = STATE.lock().unwrap();
        let s = guard.get_or_insert_with(State::default);
        s.dirty = false;
        (s.status_line(), s.query.is_some())
    };
    unsafe {
        let w = iv.ScreenWidth();
        iv.FillArea(0, 100, w, HEADER_H - 104, col(bindings::WHITE) as c_int);
        draw_status_line(&status, searching);
        iv.PartialUpdate(0, 100, w, HEADER_H - 104);
    }
}

fn draw_status_line(status: &str, searching: bool) {
    let iv = iv();
    unsafe {
        let w = iv.ScreenWidth();
        let right = if searching { CROSS + 30 } else { 0 };
        text(MARGIN, 105, w - 2 * MARGIN - right, 45, 26, col(bindings::DGRAY), status,
            bindings::ALIGN_LEFT | bindings::VALIGN_MIDDLE | bindings::DOTS);
        if searching {
            iv.DrawBitmap(w - MARGIN - CROSS, 105 + (45 - CROSS) / 2, icon("cross"));
        }
    }
}

/// UI icon bitmaps, made once per name and mode (light or dark).
fn icon(name: &'static str) -> *mut bindings::ibitmap {
    thread_local! {
        static ICONS: RefCell<HashMap<(&'static str, bool), *mut bindings::ibitmap>> = RefCell::new(HashMap::new());
    }
    let dark = is_dark();
    ICONS.with(|m| {
        *m.borrow_mut().entry((name, dark)).or_insert_with(|| {
            use pocketdeck::icons;
            let mut g = match name {
                "gear" => icons::gear(ICON as usize),
                "search" => icons::magnifier(ICON as usize),
                "star" => icons::star(STAR as usize),
                _ => icons::cross(CROSS as usize),
            };
            if dark {
                g.pixels.iter_mut().for_each(|p| *p = 255 - *p);
            }
            make_bitmap(&g)
        })
    })
}

/// Full redraw if the list changed (or `force`), otherwise only the status line.
fn refresh(force: bool) {
    let sig = list_signature();
    if force || DRAWN.with(|d| d.get()) != Some(sig) {
        log(&format!("draw full (lang {})", pocketdeck::i18n::tr("Settings")));
        draw();
        DRAWN.with(|d| d.set(Some(sig)));
    } else {
        draw_status();
    }
}

fn draw() {
    let iv = iv();
    let (status, login, articles, progress, settings, server, user, searching, favourites) = {
        let mut guard = STATE.lock().unwrap();
        let s = guard.get_or_insert_with(State::default);
        let favourites: std::collections::HashSet<String> =
            s.articles.iter().filter(|a| is_favourite(s, a)).map(|a| a.id.clone()).collect();
        s.dirty = false;
        (s.status_line(), s.login.clone(), s.visible(), s.progress.clone(),
            s.settings, s.server.clone(), s.user.clone(), s.query.is_some(), favourites)
    };
    unsafe {
        let w = iv.ScreenWidth();
        let h = iv.ScreenHeight();
        iv.FillArea(0, 0, iv.ScreenWidth(), iv.ScreenHeight(), col(bindings::WHITE) as c_int);

        if let Some(p) = login {
            text(MARGIN, h / 5, w - 2 * MARGIN, 140, 48, col(bindings::BLACK), tr("Sign in"),
                bindings::ALIGN_CENTER);
            let body = fill(
                tr("Open on your phone:\n{url}\n\nand confirm this code:\n\n{code}\n\n(valid for {min} minutes)"),
                &[("url", &p.verification_uri), ("code", &p.user_code), ("min", &(p.expires_in / 60))],
            );
            text(MARGIN, h / 5 + 180, w - 2 * MARGIN, h / 2, 34, col(bindings::BLACK), &body,
                bindings::ALIGN_CENTER);
            iv.FullUpdate();
            return;
        }

        if settings {
            let sync_status = STATE.lock().unwrap().as_ref().map(|s| s.status.render()).unwrap_or_default();
            draw_settings(&sync_status, server.as_deref(), user.as_deref());
            return;
        }

        // Header
        text(MARGIN, 30, w - 2 * MARGIN - 2 * ICON_TAP, 70, 48, col(bindings::BLACK), "Pocketdeck",
            bindings::ALIGN_LEFT | bindings::VALIGN_MIDDLE);
        let iy = 30 + (70 - ICON) / 2;
        iv.DrawBitmap(w - MARGIN - ICON, iy, icon("gear"));
        iv.DrawBitmap(w - MARGIN - ICON_TAP - ICON, iy, icon("search"));
        draw_status_line(&status, searching);
        iv.DrawLine(0, HEADER_H - 2, w, HEADER_H - 2, col(bindings::BLACK) as c_int);

        // Rows
        let per_page = rows_per_page();
        let pages = articles.len().div_ceil(per_page).max(1);
        let page = PAGE.with(|p| {
            let v = p.get().min(pages - 1);
            p.set(v);
            v
        });
        if articles.is_empty() {
            let msg = if searching {
                tr("No matching articles.")
            } else {
                tr("No articles.\nShared articles appear here after syncing.")
            };
            text(MARGIN, HEADER_H + 80, w - 2 * MARGIN, 200, 32, col(bindings::DGRAY), msg,
                bindings::ALIGN_CENTER);
        }
        for (i, a) in articles.iter().skip(page * per_page).take(per_page).enumerate() {
            let y = HEADER_H + i as c_int * ROW_H;
            let p = progress.get(&a.id).copied();
            let read = p.is_some_and(|p| p >= READ_DONE);

            // Thumbnail (or an empty frame), vertically centred in the row
            let ty = y + (ROW_H - THUMB_H) / 2;
            let bmp = thumb(&a.id);
            if bmp.is_null() {
                iv.DrawRect(MARGIN, ty, THUMB_W, THUMB_H, col(bindings::LGRAY) as c_int);
            } else {
                let b = &*bmp;
                iv.DrawBitmap(MARGIN + (THUMB_W - b.width as c_int) / 2,
                    ty + (THUMB_H - b.height as c_int) / 2, bmp);
            }

            let tx = MARGIN + THUMB_W + 30;
            let tw = w - tx - MARGIN;
            let title_color = if read { col(bindings::DGRAY) } else { col(bindings::BLACK) };
            text(tx, y + 22, tw, 88, 34, title_color, &a.title,
                bindings::ALIGN_LEFT | bindings::VALIGN_TOP | bindings::DOTS);

            let mut meta = a.site_name.clone();
            if let Some(m) = a.reading_time {
                meta.push_str(&fill(tr(" · {m} min"), &[("m", &m)]));
            }
            meta.push_str(match p {
                _ if read => tr(" · read"),
                Some(v) if v > 0.0 => "",
                _ => tr(" · new"),
            });
            if let Some(v) = p.filter(|v| *v > 0.0 && *v < READ_DONE) {
                meta.push_str(&fill(tr(" · {p} % read"), &[("p", &((v * 100.0).round() as i32))]));
            }
            // Favourites get a star in front of the meta line.
            let (mx, mw) = if favourites.contains(&a.id) {
                iv.DrawBitmap(tx, y + 120 + (40 - STAR) / 2, icon("star"));
                (tx + STAR + 10, tw - STAR - 10)
            } else {
                (tx, tw)
            };
            text(mx, y + 120, mw, 40, 26, col(bindings::DGRAY), &meta,
                bindings::ALIGN_LEFT | bindings::VALIGN_MIDDLE | bindings::DOTS);
            iv.DrawLine(MARGIN, y + ROW_H - 1, w - MARGIN, y + ROW_H - 1, col(bindings::LGRAY) as c_int);
        }

        // Footer
        let footer = if pages > 1 {
            fill(tr("Page {p} of {n}   ·   buttons turn pages"), &[("p", &(page + 1)), ("n", &pages)])
        } else {
            String::new()
        };
        text(MARGIN, h - FOOTER_H, w - 2 * MARGIN, FOOTER_H, 24, col(bindings::DGRAY), &footer,
            bindings::ALIGN_CENTER | bindings::VALIGN_MIDDLE);

        iv.FullUpdate();
    }
}

fn signed_in() -> bool {
    store::load_token(Path::new(STATE_DIR)).ok().flatten().is_some()
}

fn settings_items(signed_in: bool) -> [&'static str; 6] {
    [
        tr("Server"),
        tr("Signed in as"),
        tr("Sync now"),
        if signed_in { tr("Sign out") } else { tr("Sign in") },
        tr("Remove Pocketdeck from this device"),
        tr("Back to list"),
    ]
}

/// Settings rows that only make sense with network: "Sync now", and "Sign in" when signed out.
fn needs_network(row: usize, signed_in: bool) -> bool {
    row == 2 || row == 3 && !signed_in
}

fn draw_settings(status: &str, server: Option<&str>, user: Option<&str>) {
    let iv = iv();
    unsafe {
        let w = iv.ScreenWidth();
        let h = iv.ScreenHeight();
        text(MARGIN, 30, w - 2 * MARGIN, 70, 48, col(bindings::BLACK), tr("Settings"),
            bindings::ALIGN_LEFT | bindings::VALIGN_MIDDLE);
        text(MARGIN, 105, w - 2 * MARGIN, 45, 26, col(bindings::DGRAY), status,
            bindings::ALIGN_LEFT | bindings::VALIGN_MIDDLE | bindings::DOTS);
        iv.DrawLine(0, HEADER_H - 2, w, HEADER_H - 2, col(bindings::BLACK) as c_int);
        let flight = STATE.lock().unwrap().as_ref().is_some_and(|s| s.flight);
        let signed = signed_in();
        for (i, label) in settings_items(signed).iter().enumerate() {
            let y = HEADER_H + i as c_int * SETTINGS_ROW_H;
            let value = match i {
                0 => server.unwrap_or(tr("not set – tap to enter")).to_string(),
                1 => user.unwrap_or(tr("not signed in")).to_string(),
                _ => String::new(),
            };
            if value.is_empty() {
                let color = if needs_network(i, signed) && flight { col(bindings::LGRAY) } else { col(bindings::BLACK) };
                text(MARGIN, y, w - 2 * MARGIN, SETTINGS_ROW_H, 36, color, label,
                    bindings::ALIGN_LEFT | bindings::VALIGN_MIDDLE);
            } else {
                text(MARGIN, y + 25, w - 2 * MARGIN, 45, 26, col(bindings::DGRAY), label,
                    bindings::ALIGN_LEFT | bindings::VALIGN_MIDDLE);
                text(MARGIN, y + 70, w - 2 * MARGIN, 50, 34, col(bindings::BLACK), &value,
                    bindings::ALIGN_LEFT | bindings::VALIGN_MIDDLE | bindings::DOTS);
            }
            iv.DrawLine(MARGIN, y + SETTINGS_ROW_H - 1, w - MARGIN, y + SETTINGS_ROW_H - 1,
                col(bindings::LGRAY) as c_int);
        }
        let footer = format!("Pocketdeck {} · {}", env!("CARGO_PKG_VERSION"), tr("Readeck client for PocketBook"));
        text(MARGIN, h - FOOTER_H, w - 2 * MARGIN, FOOTER_H, 24, col(bindings::DGRAY), &footer,
            bindings::ALIGN_CENTER | bindings::VALIGN_MIDDLE);
        iv.FullUpdate();
    }
}

fn show_settings(on: bool) {
    update(|s| s.settings = on);
    refresh(false);
}

fn settings_tap(y: c_int) {
    if y < HEADER_H {
        return;
    }
    let row = (y - HEADER_H) / SETTINGS_ROW_H;
    let flight = STATE.lock().unwrap().as_ref().is_some_and(|s| s.flight);
    if flight && row >= 0 && needs_network(row as usize, signed_in()) {
        return;
    }
    match row {
        0 => open_server_keyboard(),
        2 => start_sync(),
        // Not signed in: a sync starts the device flow.
        3 if !signed_in() => {
            show_settings(false);
            start_sync();
        }
        3 => unsafe {
            let title = cstr(tr("Sign out"));
            let msg = cstr(tr("This device signs out of Readeck. Downloaded articles stay. The next sync needs a new code."));
            let (yes, no) = (cstr(tr("Sign out")), cstr(tr("Cancel")));
            iv().Dialog(bindings::ICON_QUESTION as c_int, title.as_ptr(), msg.as_ptr(),
                yes.as_ptr(), no.as_ptr(), Some(on_logout_dialog));
        },
        4 => unsafe {
            let title = cstr(tr("Remove Pocketdeck"));
            let msg = cstr(tr("Deletes the app, its downloaded articles and the sign-in from this reader. The articles stay in Readeck. Reading progress not yet sent is lost. The app list updates after a restart of the reader."));
            let (yes, no) = (cstr(tr("Remove")), cstr(tr("Cancel")));
            iv().Dialog(bindings::ICON_WARNING as c_int, title.as_ptr(), msg.as_ptr(),
                yes.as_ptr(), no.as_ptr(), Some(on_uninstall_dialog));
        },
        5 => show_settings(false),
        _ => {}
    }
}

/// Set by the worker when the token is revoked (or revoking gave up).
static REVOKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

unsafe extern "C" fn on_uninstall_dialog(button: c_int) {
    if button != 1 {
        refresh(true);
        return;
    }
    log("uninstall");
    update(|s| {
        s.status = Msg::new("Removing ...");
        s.busy = true;
    });
    refresh(true);
    // Revoke the token on the server first (best effort, short), then delete everything.
    let state = Path::new(STATE_DIR);
    let online = iv().QueryNetwork() as u32 & bindings::NET_CONNECTED != 0;
    match (online, Config::load(state).server, store::load_token(state).ok().flatten()) {
        (true, Some(server), Some(token)) => {
            std::thread::spawn(move || {
                if let Err(e) = auth::revoke(&agent(), &server, &token) {
                    log(&format!("revoke: {e:#}"));
                }
                REVOKED.store(true, std::sync::atomic::Ordering::SeqCst);
            });
        }
        _ => REVOKED.store(true, std::sync::atomic::Ordering::SeqCst),
    }
    REDRAW_TRIES.with(|t| t.set(0));
    iv().SetWeakTimer(c"readeck-uninstall".as_ptr(), Some(on_uninstall_tick), 300);
}

unsafe extern "C" fn on_uninstall_tick() {
    let tries = REDRAW_TRIES.with(|t| {
        t.set(t.get() + 1);
        t.get()
    });
    // At most ~5 s for the revoke; the event loop must not block.
    if !REVOKED.load(std::sync::atomic::Ordering::SeqCst) && tries < 16 {
        iv().SetWeakTimer(c"readeck-uninstall".as_ptr(), Some(on_uninstall_tick), 300);
        return;
    }
    uninstall();
    iv().CloseApp();
}

/// Removes the app list entry, icons, articles, state and the app file itself.
fn uninstall() {
    use pocketdeck::desktop;
    let name = app_name();
    let view = Path::new(desktop::VIEW_JSON);
    if let Ok(text) = std::fs::read_to_string(view) {
        match desktop::unregister(&text, &name) {
            Ok(Some(new)) => {
                let tmp = view.with_extension("json.pocketdeck");
                match std::fs::write(&tmp, new).and_then(|_| std::fs::rename(&tmp, view)) {
                    Ok(()) => log(&format!("view.json: removed U_{name}")),
                    Err(e) => log(&format!("view.json: {e}")),
                }
            }
            Ok(None) => {}
            Err(e) => log(&format!("view.json: {e:#}")),
        }
    }
    let icons = Path::new(desktop::ICON_DIR);
    for file in [format!("{name}.bmp"), format!("{name}_f.bmp")] {
        let _ = std::fs::remove_file(icons.join(file));
    }
    UNINSTALLED.store(true, std::sync::atomic::Ordering::SeqCst);
    let _ = std::fs::remove_dir_all(ARTICLE_DIR);
    let _ = std::fs::remove_dir_all(STATE_DIR);
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(exe);
    }
}

/// Name and icon in the firmware's task list (otherwise the file name and a default icon).
/// Best effort: the calls are undocumented, and older firmware may lack them.
fn set_task_info(iv: &Inkview) {
    use pocketdeck::desktop::ICON_DIR;
    if iv.GetCurrentTask.is_err() || iv.SetTaskParameters.is_err() {
        log("task info: not supported by this firmware");
        return;
    }
    let name = app_name();
    let appname = cstr(&name);
    let title = cstr("Pocketdeck");
    let icon_path = cstr(&format!("{ICON_DIR}/{name}.bmp"));
    unsafe {
        let task = iv.GetCurrentTask();
        let icon = if iv.LoadBitmap.is_ok() { iv.LoadBitmap(icon_path.as_ptr()) } else { std::ptr::null_mut() };
        // The icon must stay valid while the task lives: it is never freed.
        let rc = iv.SetTaskParameters(task, appname.as_ptr(), title.as_ptr(), icon,
            bindings::TASK_DONTCHANGE);
        if iv.SetSubtaskInfo.is_ok() {
            iv.SetSubtaskInfo(task, 0, title.as_ptr(), std::ptr::null());
        }
        log(&format!("task info: task {task}, icon {}, rc {rc}", !icon.is_null()));
    }
}

/// File name of the app without .app (also the key in view.json).
fn app_name() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "pocketdeck".into())
}

unsafe extern "C" fn on_logout_dialog(button: c_int) {
    if button != 1 {
        return;
    }
    let state = Path::new(STATE_DIR);
    let token = store::load_token(state).ok().flatten();
    let _ = std::fs::remove_file(store::token_path(state));
    let mut cfg = Config::load(state);
    cfg.user = None;
    let _ = cfg.save(state);
    log("logged out");
    update(|s| {
        s.user = None;
        s.status = Msg::new("Signed out");
        s.signed_in = false;
    });
    refresh(false);
    // Revoke on the server in the background, best effort.
    if let (Some(t), Some(server)) = (token, cfg.server) {
        std::thread::spawn(move || {
            if let Err(e) = auth::revoke(&agent(), &server, &t) {
                log(&format!("revoke: {e:#}"));
            }
        });
    }
}

/// Buffer the firmware keyboard edits in place; must outlive the keyboard.
static mut KBD_BUF: [u8; 512] = [0; 512];

fn open_server_keyboard() {
    let current = Config::load(Path::new(STATE_DIR)).server.unwrap_or_else(|| "https://".into());
    unsafe {
        let buf = &mut *std::ptr::addr_of_mut!(KBD_BUF);
        buf.fill(0);
        let n = current.len().min(buf.len() - 1);
        buf[..n].copy_from_slice(&current.as_bytes()[..n]);
        let title = cstr(tr("Readeck server address"));
        iv().OpenKeyboard(title.as_ptr(), buf.as_mut_ptr().cast(), (buf.len() - 1) as c_int,
            bindings::KBD_URL as c_int, Some(on_server_entered));
    }
}

unsafe extern "C" fn on_server_entered(text: *mut std::ffi::c_char) {
    // NULL means the keyboard was cancelled.
    if text.is_null() {
        refresh(true);
        return;
    }
    let input = std::ffi::CStr::from_ptr(text).to_string_lossy().into_owned();
    let Some(server) = config::normalize_server(&input) else {
        refresh(true);
        return;
    };
    log(&format!("server entered: {server}"));
    update(|s| s.status = Msg::with("Checking {server} ...", &[("server", &server)]));
    refresh(true);
    if connect_wifi(iv()).is_err() {
        update(|s| s.status = Msg::new("No Wi-Fi"));
        refresh(false);
        return;
    }
    // Check and save in the worker, then sync (which logs in if needed).
    update(|s| s.busy = true);
    iv().SetAutoPowerOff(false);
    std::thread::spawn(move || {
        match readeck::check_server(&agent(), &server) {
            Ok(version) => {
                let state = Path::new(STATE_DIR);
                let mut cfg = Config::load(state);
                if cfg.server.as_deref().is_some_and(|old| old != server) {
                    // A token belongs to one server.
                    let _ = std::fs::remove_file(store::token_path(state));
                    cfg.user = None;
                }
                cfg.server = Some(server.clone());
                if let Err(e) = cfg.save(state) {
                    log(&format!("config: {e:#}"));
                }
                log(&format!("server ok: {server} (Readeck {version})"));
                update(|s| {
                    s.server = Some(server);
                    s.user = cfg.user.clone();
                    s.settings = false;
                });
                worker();
            }
            Err(e) => {
                log(&format!("server check: {e:#}"));
                update(|s| {
                    s.busy = false;
                    s.status = Msg::with("Server check failed: {e}", &[("e", &e)]);
                });
            }
        }
    });
    iv().SetHardTimer(c"readeck-tick".as_ptr(), Some(on_tick), 500);
}

/// The device language: "language=" in global.cfg (current even while we run), else the
/// firmware's currentLang() (read once at process start). Returns true if it changed.
/// The firmware's dark mode ("screen_mode_inverted=1" in global.cfg, checked on firmware 6.10).
static DARK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn is_dark() -> bool {
    DARK.load(std::sync::atomic::Ordering::Relaxed)
}

/// Colour for drawing: as given in light mode, inverted in dark mode (white text on black).
/// Thumbnails are drawn unchanged.
fn col(c: u32) -> u32 {
    if is_dark() { 0xFF_FF_FF - (c & 0xFF_FF_FF) } else { c }
}

/// A value from the firmware's global.cfg.
fn global_cfg(key: &str) -> Option<String> {
    let prefix = format!("{key}=");
    std::fs::read_to_string("/mnt/ext1/system/config/global.cfg")
        .ok()?
        .lines()
        .find_map(|l| l.strip_prefix(&prefix).map(|v| v.trim().to_string()))
}

/// Follows the firmware's dark mode; true if it changed.
fn update_dark_mode() -> bool {
    let dark = global_cfg("screen_mode_inverted").as_deref() == Some("1");
    let changed = DARK.swap(dark, std::sync::atomic::Ordering::Relaxed) != dark;
    if changed {
        log(&format!("dark mode {dark}"));
    }
    changed
}

fn update_language() -> bool {
    let from_cfg = global_cfg("language").filter(|v| !v.is_empty());
    let lang = from_cfg.unwrap_or_else(|| unsafe {
        let p = iv().currentLang();
        if p.is_null() { String::new() } else { std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned() }
    });
    let changed = pocketdeck::i18n::set_lang(&lang);
    if changed {
        log(&format!("language {lang}"));
    }
    changed
}

/// Article under a tap, if any.
fn article_at(y: c_int) -> Option<Article> {
    if y < HEADER_H {
        return None;
    }
    let idx = PAGE.with(|p| p.get()) * rows_per_page() + ((y - HEADER_H) / ROW_H) as usize;
    let guard = STATE.lock().unwrap();
    guard.as_ref()?.visible().get(idx).cloned()
}

/// Taps in the header: gear, magnifier, clear search.
fn header_tap(x: c_int, y: c_int) {
    let w = unsafe { iv().ScreenWidth() };
    if y < 100 {
        if x > w - MARGIN - ICON_TAP + 20 {
            show_settings(true);
        } else if x > w - MARGIN - 2 * ICON_TAP {
            open_search_keyboard();
        }
    } else {
        let searching = STATE.lock().unwrap().as_ref().is_some_and(|s| s.query.is_some());
        if searching && x > w - MARGIN - CROSS - 60 {
            set_query(None);
        }
    }
}

fn set_query(q: Option<String>) {
    PAGE.with(|p| p.set(0));
    update(|s| s.query = q);
    refresh(true);
}

fn open_search_keyboard() {
    let current = STATE.lock().unwrap().as_ref().and_then(|s| s.query.clone()).unwrap_or_default();
    unsafe {
        let buf = &mut *std::ptr::addr_of_mut!(KBD_BUF);
        buf.fill(0);
        let n = current.len().min(buf.len() - 1);
        buf[..n].copy_from_slice(&current.as_bytes()[..n]);
        let title = cstr(tr("Search"));
        // KBD_NORMAL: the layout of the device language (KBD_URL is always Latin).
        iv().OpenKeyboard(title.as_ptr(), buf.as_mut_ptr().cast(), (buf.len() - 1) as c_int,
            bindings::KBD_NORMAL as c_int, Some(on_search_entered));
    }
}

unsafe extern "C" fn on_search_entered(text: *mut std::ffi::c_char) {
    if text.is_null() {
        refresh(true);
        return;
    }
    let q = std::ffi::CStr::from_ptr(text).to_string_lossy().trim().to_string();
    set_query(if q.is_empty() { None } else { Some(q) });
}

/// Long press on an article: the firmware's popup menu (archive now, mark as unread, favourite).
/// Tapping outside the menu cancels it.
fn open_article_menu(a: Article, y: c_int) {
    let favourite = {
        let guard = STATE.lock().unwrap();
        guard.as_ref().is_some_and(|s| is_favourite(s, &a))
    };
    let items: [(u32, i16, String); 4] = [
        (bindings::ITEM_HEADER, 0, a.title.clone()),
        (bindings::ITEM_ACTIVE, MENU_ARCHIVE, tr("Archive now").into()),
        (bindings::ITEM_ACTIVE, MENU_UNREAD, tr("Mark as unread").into()),
        if favourite {
            (bindings::ITEM_ACTIVE, MENU_UNFAVOURITE, tr("Remove from favourites").into())
        } else {
            (bindings::ITEM_ACTIVE, MENU_FAVOURITE, tr("Add to favourites").into())
        },
    ];
    MENU_ARTICLE.with(|m| *m.borrow_mut() = Some(a));
    // The firmware keeps pointers to the menu and its texts while it is open: keep them alive
    // in a thread-local until the next menu replaces them.
    MENU.with(|m| {
        let mut m = m.borrow_mut();
        m.texts = items.iter().map(|(_, _, t)| cstr(t)).collect();
        m.entries = items
            .iter()
            .zip(&m.texts)
            .map(|((kind, index, _), text)| bindings::imenu {
                type_: *kind as i16,
                index: *index,
                text: text.as_ptr() as *mut _,
                submenu: std::ptr::null_mut(),
            })
            .collect();
        m.entries.push(bindings::imenu { type_: 0, index: 0, text: std::ptr::null_mut(), submenu: std::ptr::null_mut() });
        unsafe {
            iv().OpenMenu(m.entries.as_mut_ptr(), MENU_ARCHIVE as c_int, MARGIN + THUMB_W, y,
                Some(on_article_menu));
        }
    });
}

const MENU_ARCHIVE: i16 = 1;
const MENU_UNREAD: i16 = 2;
const MENU_FAVOURITE: i16 = 3;
const MENU_UNFAVOURITE: i16 = 4;

#[derive(Default)]
struct MenuData {
    texts: Vec<CString>,
    entries: Vec<bindings::imenu>,
}

thread_local! {
    static MENU: RefCell<MenuData> = RefCell::new(MenuData::default());
}

unsafe extern "C" fn on_article_menu(index: c_int) {
    let Some(a) = MENU_ARTICLE.with(|m| m.borrow_mut().take()) else { return };
    match index as i16 {
        MENU_ARCHIVE => {
            log(&format!("menu: archive {}", a.id));
            let mut tr = tracking();
            tr.archive_now(&a.id);
            save_tracking(&tr);
            // The sync archives it and removes it from the device; offline it stays marked.
            start_sync();
        }
        MENU_UNREAD => {
            log(&format!("menu: unread {}", a.id));
            let mut tr = tracking();
            tr.mark_unread(&a.id);
            save_tracking(&tr);
            load_progress();
            report_progress();
            refresh(true);
        }
        MENU_FAVOURITE | MENU_UNFAVOURITE => {
            let marked = index as i16 == MENU_FAVOURITE;
            log(&format!("menu: favourite {} = {marked}", a.id));
            let mut tr = tracking();
            tr.set_mark(&a.id, marked);
            save_tracking(&tr);
            if let Err(e) = sync::set_marked_local(Path::new(ARTICLE_DIR), &a.id, marked) {
                log(&format!("index: {e:#}"));
            }
            let articles = sync::local_articles(Path::new(ARTICLE_DIR));
            update(|s| s.articles = articles);
            load_progress();
            report_progress();
            refresh(true);
        }
        _ => refresh(true),
    }
}

fn open_article(a: &Article) {
    let path = sync::epub_path(Path::new(ARTICLE_DIR), &a.id);
    log(&format!("open {}", path.display()));
    let p = cstr(&path.to_string_lossy());
    // OB_WITHRETURN: closing the book returns to this app instead of the home screen.
    LAST_OPEN.with(|c| c.set(Some((a.id.clone(), SystemTime::now()))));
    let rc = unsafe { iv().OpenBook(p.as_ptr(), std::ptr::null(), bindings::OB_WITHRETURN as c_int) };
    log(&format!("OpenBook = {rc}"));
}

// ---------------------------------------------------------------------------------------------
// Timers (main thread)

/// The finger is still down after LONG_PRESS: open the article menu right away.
unsafe extern "C" fn on_long_press() {
    let Some((_, y)) = PRESS.with(|p| p.take()) else { return };
    let settings = STATE.lock().unwrap().as_ref().is_some_and(|s| s.settings);
    if settings || y < HEADER_H {
        // No menu here; the release then does nothing, like a cancelled tap.
        return;
    }
    if let Some(a) = article_at(y) {
        open_article_menu(a, y);
    }
}

unsafe extern "C" fn on_tick() {
    let (dirty, busy) = {
        let guard = STATE.lock().unwrap();
        guard.as_ref().map(|s| (s.dirty, s.busy)).unwrap_or((false, false))
    };
    if dirty {
        refresh(false);
    }
    if busy {
        iv().SetHardTimer(c"readeck-tick".as_ptr(), Some(on_tick), 500);
    } else {
        // Sync finished: allow sleeping again.
        iv().SetAutoPowerOff(true);
    }
}

unsafe extern "C" fn on_redraw() {
    let tries = REDRAW_TRIES.with(|t| {
        t.set(t.get() + 1);
        t.get()
    });
    let active = iv().IsTaskActive();
    // Up to ~3 s: wait for the screen and for the reader's position.cfg.
    let recorded = record_return(tries >= 10);
    if (active == 0 || !recorded) && tries < 10 {
        iv().SetWeakTimer(c"readeck-redraw".as_ptr(), Some(on_redraw), 300);
        return;
    }
    REDRAW_PENDING.with(|p| p.set(false));
    log(&format!("redraw after {tries} tries, task active {active}"));
    load_progress();
    report_progress();
    refresh(true);
}

/// Runs once right after Init, so the list is on screen before the (blocking) WLAN dialog.
unsafe extern "C" fn on_start() {
    if Config::load(Path::new(STATE_DIR)).server.is_none() {
        update(|s| {
            s.status = Msg::new("Please enter the address of your Readeck server");
            s.settings = true;
        });
        refresh(true);
        open_server_keyboard();
        return;
    }
    start_sync();
}

/// Connects the WLAN (main thread) and runs a sync in the worker; no-op while one is running.
fn start_sync() {
    let iv = iv();
    let already = {
        let guard = STATE.lock().unwrap();
        guard.as_ref().is_some_and(|s| s.busy)
    };
    if already {
        return;
    }
    if flight_mode(iv) {
        // Reading offline is the point of the app; don't let the firmware ask to switch it off.
        log("flight mode on, not connecting");
        update(|s| {
            s.flight = true;
            s.status = Msg::new("Flight mode – showing what is already here");
        });
        refresh(false);
        watch_flight_mode();
        return;
    }
    update(|s| s.flight = false);
    update(|s| {
        s.status = Msg::new("Connecting to Wi-Fi ...");
        s.busy = true;
    });
    refresh(false);
    let was_online = unsafe { iv.QueryNetwork() } as u32 & bindings::NET_CONNECTED != 0;
    match connect_wifi(iv) {
        Ok(()) => {
            unsafe { iv.SetAutoPowerOff(false) };
            std::thread::spawn(worker);
        }
        Err(e) => {
            log(&format!("wifi: {e:#}"));
            update(|s| {
                s.status = Msg::new("No Wi-Fi – showing what is already here");
                s.busy = false;
            });
        }
    }
    // The firmware's WLAN dialog covered the screen only if it had to connect.
    refresh(!was_online);
    unsafe { iv.SetHardTimer(c"readeck-tick".as_ptr(), Some(on_tick), 500) };
}

/// Flight mode on? False if the firmware lacks the call (the wrapper would panic).
fn flight_mode(iv: &Inkview) -> bool {
    iv.IsFlightModeEnabled.is_ok() && unsafe { iv.IsFlightModeEnabled() }
}

/// While flight mode is on, look every few seconds whether it was switched off (e.g. in the
/// firmware's quick panel without leaving the app). A weak timer does not keep the device awake.
fn watch_flight_mode() {
    unsafe { iv().SetWeakTimer(c"readeck-flight".as_ptr(), Some(on_flight_timer), 3000) };
}

unsafe extern "C" fn on_flight_timer() {
    if STATE.lock().unwrap().as_ref().is_some_and(|s| s.flight) {
        check_flight_mode();
    }
}

/// Follows a flight mode change: switched off → sync (what was skipped), switched on → say so.
fn check_flight_mode() {
    let iv = iv();
    let now = flight_mode(iv);
    let was = STATE.lock().unwrap().as_ref().is_some_and(|s| s.flight);
    if now == was {
        if now {
            watch_flight_mode();
        }
        return;
    }
    log(&format!("flight mode {}", if now { "on" } else { "off" }));
    if now {
        let busy = STATE.lock().unwrap().as_ref().is_some_and(|s| s.busy);
        update(|s| {
            s.flight = true;
            if !busy {
                s.status = Msg::new("Flight mode – showing what is already here");
            }
        });
        refresh(false);
        watch_flight_mode();
    } else {
        update(|s| s.flight = false);
        refresh(false);
        // A moment later, so a redraw after returning to the app comes first.
        unsafe { iv.SetWeakTimer(c"readeck-start".as_ptr(), Some(on_start), 1000) };
    }
}

fn connect_wifi(iv: &Inkview) -> Result<()> {
    unsafe {
        let state = iv.QueryNetwork();
        log(&format!("QueryNetwork = {state:#x}"));
        if state as u32 & bindings::NET_CONNECTED != 0 {
            return Ok(());
        }
        // NULL: connect to the default/last network, the firmware shows its own dialog.
        let rc = iv.NetConnect(std::ptr::null());
        log(&format!("NetConnect = {rc}"));
        if rc != bindings::NET_OK as c_int {
            bail!("NetConnect {rc}, last error {}", iv.GetLastNetConnectionError());
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Worker thread: login and sync. Must not call InkView.

fn is_unauthorized(e: &anyhow::Error) -> bool {
    e.chain().any(|c| {
        matches!(c.downcast_ref::<ureq::Error>(), Some(ureq::Error::Status(401, _)))
    })
}

fn worker() {
    let result = sync_once();
    let articles = sync::local_articles(Path::new(ARTICLE_DIR));
    load_progress();
    update(|s| {
        s.login = None;
        s.articles = articles;
        s.busy = false;
        s.status = match &result {
            Ok(msg) => msg.clone(),
            Err(e) => {
                log(&format!("error: {e:#}"));
                pocketdeck::errors::describe(e)
            }
        };
    });
}

fn sync_once() -> Result<Msg> {
    let agent = agent();
    let state = Path::new(STATE_DIR);
    let mut cfg = Config::load(state);
    let Some(server) = cfg.server.clone() else {
        return Err(UiError(Msg::new("No server set (Settings → Server)")).into());
    };
    for attempt in 0..2 {
        let token = match store::load_token(state)? {
            Some(t) => t,
            None => {
                update(|s| s.status = Msg::new("Signing in ..."));
                let t = auth::device_login(&agent, &server, |p| {
                    update(|s| s.login = Some(p.clone()));
                })?;
                store::save_token(state, &t)?;
                log("token saved");
                update(|s| s.login = None);
                t
            }
        };
        update(|s| {
            s.status = Msg::new("Looking for new articles ...");
            s.signed_in = true;
        });
        let client = Client::new(agent.clone(), &server, &token);
        if cfg.user.is_none() {
            if let Ok(u) = client.username() {
                cfg.user = Some(u.clone());
                let _ = cfg.save(state);
                update(|s| s.user = Some(u));
            }
        }
        // Local changes first, so Readeck's values below already include them.
        let mut tr = tracking();
        if tr.has_pending() {
            let (sent, failed) = tr.push(&client);
            save_tracking(&tr);
            log(&format!("reported progress: {sent} sent, {failed} failed"));
        }
        match sync::pull_new(&client, Path::new(ARTICLE_DIR), |i, n, title| {
            update(|s| {
                s.status = Msg::with("Downloading {i} of {n}: {title}", &[("i", &(i + 1)), ("n", &n), ("title", &title)])
            });
        }) {
            Ok(r) => {
                for (b, e) in &r.failed {
                    log(&format!("failed {} ({}): {e}", b.id, b.title));
                }
                // Progress made elsewhere; forget removed articles; archive what was read long enough.
                let mut tr = tracking();
                for id in &r.removed {
                    tr.forget(id);
                }
                tr.apply_server(&r.server_progress);
                let mut archived = 0;
                for id in tr.due_for_archive(ARCHIVE_AFTER_SECS) {
                    match client.archive(&id) {
                        Ok(()) => {
                            sync::remove_local(Path::new(ARTICLE_DIR), &id);
                            tr.forget(&id);
                            archived += 1;
                            log(&format!("archived {id}"));
                        }
                        Err(e) => log(&format!("archive {id}: {e:#}")),
                    }
                }
                save_tracking(&tr);
                if !r.removed.is_empty() {
                    log(&format!("removed (no longer unread in Readeck): {:?}", r.removed));
                }
                let mut msg = match r.downloaded.len() {
                    0 => Msg::new("Up to date"),
                    1 => Msg::new("1 new article"),
                    n => Msg::with("{n} new articles", &[("n", &n)]),
                };
                if archived > 0 {
                    msg = msg.and(Msg::with(", {n} archived", &[("n", &archived)]));
                }
                if !r.failed.is_empty() {
                    msg = msg.and(Msg::with(", {n} failed", &[("n", &r.failed.len())]));
                }
                return Ok(msg);
            }
            // Token revoked in Readeck: forget it and log in again (once).
            Err(e) if is_unauthorized(&e) && attempt == 0 => {
                log("401, dropping token");
                let _ = std::fs::remove_file(store::token_path(state));
                cfg.user = None;
                let _ = cfg.save(state);
            }
            Err(e) => return Err(e),
        }
    }
    Err(UiError(Msg::new("Sign-in failed")).into())
}

// ---------------------------------------------------------------------------------------------

/// Puts our icons into applications/icons and registers title and icon in view.json.
/// Takes effect when the firmware reads the app list again (at the latest after a restart).
fn install_desktop() {
    use pocketdeck::desktop;
    let name = app_name();
    let icons = Path::new(desktop::ICON_DIR);
    for (file, bytes) in [
        (format!("{name}.bmp"), desktop::ICON),
        (format!("{name}_f.bmp"), desktop::ICON_FOCUSED),
    ] {
        match desktop::ensure_file(&icons.join(&file), bytes) {
            Ok(true) => log(&format!("icon {file} written")),
            Ok(false) => {}
            Err(e) => log(&format!("icon {file}: {e:#}")),
        }
    }
    let view = Path::new(desktop::VIEW_JSON);
    let Ok(text) = std::fs::read_to_string(view) else {
        log("view.json not readable, app list entry skipped");
        return;
    };
    match desktop::register(&text, &name, "Pocketdeck") {
        Ok(None) => {}
        Ok(Some(new)) => {
            // Keep the firmware's original once, in our own directory.
            let backup = Path::new(STATE_DIR).join("view.json.orig");
            if !backup.exists() {
                if let Err(e) = std::fs::write(&backup, &text) {
                    log(&format!("view.json backup: {e:#}; not changing it"));
                    return;
                }
            }
            let tmp = view.with_extension("json.pocketdeck");
            match std::fs::write(&tmp, new).and_then(|_| std::fs::rename(&tmp, view)) {
                Ok(()) => log(&format!("view.json: registered U_{name}")),
                Err(e) => log(&format!("view.json: {e}")),
            }
        }
        Err(e) => log(&format!("view.json: {e:#}")),
    }
}

fn main() {
    std::panic::set_hook(Box::new(|info| log(&format!("panic: {info}"))));
    log("start");
    install_desktop();
    let iv: &'static Inkview = Box::leak(Box::new(inkview::load()));
    IV.with(|c| c.set(Some(iv)));
    update_language();
    update_dark_mode();
    let cfg = Config::load(Path::new(STATE_DIR));
    update(|s| {
        s.articles = sync::local_articles(Path::new(ARTICLE_DIR));
        s.server = cfg.server.clone();
        s.user = cfg.user.clone();
        s.signed_in = signed_in();
    });
    load_progress();

    inkview::iv_main(iv, move |event| {
        match event {
            Event::Init => unsafe {
                // inkview-rs runs the handler on the main thread, where IV is set.
                iv.SetCurrentApplicationAttribute(APPLICATION_ATTRIBUTE_APPLICATION_READER, 1);
                set_task_info(iv);
                refresh(true);
                iv.SetWeakTimer(c"readeck-start".as_ptr(), Some(on_start), 100);
            },
            // Show/Foreground also come right after start: redraw only if something changed.
            // Coming back from the reader always needs a full redraw.
            Event::Show | Event::Foreground { .. } => {
                log(&format!("event {event:?}"));
                let returning = LAST_OPEN.with(|c| {
                    let v = c.take();
                    let r = v.is_some();
                    c.set(v);
                    r
                });
                let lang_changed = update_language() | update_dark_mode();
                check_flight_mode();
                // The firmware restores our last screen after Foreground and writes the reader
                // position about then: record and draw a moment later (on_redraw).
                if (returning || lang_changed) && !REDRAW_PENDING.with(|p| p.replace(true)) {
                    unsafe {
                        log(&format!("foreground: task active {}", iv.IsTaskActive()));
                        // Ask the firmware for EVT_REPAINT once we own the screen again ...
                        iv.Repaint();
                        // ... and as a fallback poll until the task is active.
                        REDRAW_TRIES.with(|t| t.set(0));
                        iv.SetWeakTimer(c"readeck-redraw".as_ptr(), Some(on_redraw), 300);
                    }
                } else {
                    refresh(false);
                }
            }
            Event::Hide | Event::Background { .. } | Event::Exit => log(&format!("event {event:?}")),
            Event::Repaint => {
                log("event Repaint");
                refresh(true);
            }
            Event::PointerDown { x, y } => {
                PRESS.with(|p| p.set(Some((x, y))));
                unsafe {
                    iv.SetHardTimer(c"readeck-press".as_ptr(), Some(on_long_press),
                        LONG_PRESS.as_millis() as c_int);
                }
            }
            Event::PointerMove { x, y } => {
                // Dragging is no long press.
                if PRESS.with(|p| p.get()).is_some_and(|(px, py)| (x - px).abs() > MOVE_SLOP || (y - py).abs() > MOVE_SLOP) {
                    PRESS.with(|p| p.set(None));
                    unsafe { iv.ClearTimer(Some(on_long_press)) };
                }
            }
            Event::PointerUp { x, y } => {
                unsafe { iv.ClearTimer(Some(on_long_press)) };
                // None: the long press already opened the menu (or the finger moved away).
                let tap = PRESS.with(|p| p.take()).is_some();
                let settings = STATE.lock().unwrap().as_ref().is_some_and(|s| s.settings);
                if !tap {
                } else if settings {
                    settings_tap(y);
                } else if y < HEADER_H {
                    header_tap(x, y);
                } else if let Some(a) = article_at(y) {
                    open_article(&a);
                }
            }
            Event::KeyDown { key } => {
                let pages = {
                    let guard = STATE.lock().unwrap();
                    let n = guard.as_ref().map(|s| s.visible().len()).unwrap_or(0);
                    n.div_ceil(rows_per_page()).max(1)
                };
                match key {
                    Key::Next | Key::Next2 | Key::Right | Key::Down => {
                        PAGE.with(|p| p.set((p.get() + 1).min(pages - 1)));
                        refresh(false);
                    }
                    Key::Prev | Key::Prev2 | Key::Left | Key::Up => {
                        PAGE.with(|p| p.set(p.get().saturating_sub(1)));
                        refresh(false);
                    }
                    Key::Menu => {
                        let on = STATE.lock().unwrap().as_ref().is_some_and(|s| s.settings);
                        show_settings(!on);
                    }
                    Key::Back if STATE.lock().unwrap().as_ref().is_some_and(|s| s.settings) => {
                        show_settings(false);
                    }
                    Key::Home | Key::Back => unsafe {
                        iv.SetAutoPowerOff(true);
                        iv.CloseApp();
                    },
                    _ => {}
                }
            }
            _ => {}
        }
        Some(())
    });
}
