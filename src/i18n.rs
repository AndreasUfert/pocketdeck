//! User-facing strings. English is the source language; translations are looked up by the
//! English text. Placeholders like `{n}` are filled with [`fill`].
//!
//! To add a language: add a `match` arm in [`translate`] and a function like [`de`].

use std::sync::RwLock;

static LANG: RwLock<String> = RwLock::new(String::new());

/// Sets the UI language from the firmware's language code (e.g. "de", "en", "de_DE").
/// Returns true if it changed.
pub fn set_lang(code: &str) -> bool {
    let short = code.split(['_', '-']).next().unwrap_or("").to_ascii_lowercase();
    let mut lang = LANG.write().unwrap();
    if *lang == short {
        return false;
    }
    *lang = short;
    true
}

/// Translates an English UI string into the current language (falls back to English).
pub fn tr(en: &'static str) -> &'static str {
    translate(&LANG.read().unwrap(), en)
}

/// Replaces `{key}` placeholders.
pub fn fill(s: &str, args: &[(&str, &dyn std::fmt::Display)]) -> String {
    let mut out = s.to_string();
    for (k, v) in args {
        out = out.replace(&format!("{{{k}}}"), &v.to_string());
    }
    out
}

/// A UI message kept untranslated (English key + arguments) and translated when drawn,
/// so it follows a language change. Several parts are concatenated.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Msg {
    parts: Vec<(&'static str, Vec<(&'static str, String)>)>,
}

impl Msg {
    pub fn new(key: &'static str) -> Self {
        Self { parts: vec![(key, Vec::new())] }
    }

    pub fn with(key: &'static str, args: &[(&'static str, &dyn std::fmt::Display)]) -> Self {
        let args = args.iter().map(|(k, v)| (*k, v.to_string())).collect();
        Self { parts: vec![(key, args)] }
    }

    /// Appends another message (e.g. "Up to date" + ", 1 failed").
    pub fn and(mut self, other: Msg) -> Self {
        self.parts.extend(other.parts);
        self
    }

    pub fn render(&self) -> String {
        self.parts
            .iter()
            .map(|(key, args)| {
                let args: Vec<(&str, &dyn std::fmt::Display)> =
                    args.iter().map(|(k, v)| (*k, v as &dyn std::fmt::Display)).collect();
                fill(tr(key), &args)
            })
            .collect()
    }
}

impl std::fmt::Display for Msg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.render())
    }
}

/// An error whose text is a translatable message.
#[derive(Debug)]
pub struct UiError(pub Msg);

impl std::fmt::Display for UiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for UiError {}

fn translate(lang: &str, en: &'static str) -> &'static str {
    match lang {
        "de" => de(en),
        _ => None,
    }
    .unwrap_or(en)
}

fn de(en: &str) -> Option<&'static str> {
    Some(match en {
        // List
        "No articles.\nShared articles appear here after syncing." => {
            "Keine Artikel.\nGeteilte Artikel erscheinen hier nach dem Abgleich."
        }
        " · {m} min" => " · {m} Min.",
        " · new" => " · neu",
        " · read" => " · gelesen",
        " · {p} % read" => " · {p} % gelesen",
        "Page {p} of {n}   ·   buttons turn pages" => "Seite {p} von {n}   ·   Tasten blättern",
        "Menu" => "Menü",
        "Search" => "Suchen",
        "Search: {q}" => "Suche: {q}",
        "No matching articles." => "Keine passenden Artikel.",
        // Status line
        "Connecting to Wi-Fi ..." => "Verbinde mit dem WLAN ...",
        "No Wi-Fi – showing what is already here" => "Kein WLAN – gezeigt wird, was schon da ist",
        "No Wi-Fi" => "Kein WLAN",
        "Flight mode – showing what is already here" => "Flugmodus – gezeigt wird, was schon da ist",
        "Signing in ..." => "Melde an ...",
        "Looking for new articles ..." => "Suche neue Artikel ...",
        "Downloading {i} of {n}: {title}" => "Lade {i} von {n}: {title}",
        "Up to date" => "Aktuell",
        "1 new article" => "1 neuer Artikel",
        "{n} new articles" => "{n} neue Artikel",
        ", {n} failed" => ", {n} fehlgeschlagen",
        ", {n} archived" => ", {n} archiviert",
        "Archive now" => "Jetzt archivieren",
        "Mark as unread" => "Als ungelesen markieren",
        "Error: {e}" => "Fehler: {e}",
        "Readeck not reachable – showing what is already here" => {
            "Readeck nicht erreichbar – gezeigt wird, was schon da ist"
        }
        "Readeck has a problem ({code}) – try again later" => {
            "Readeck hat ein Problem ({code}) – später noch einmal versuchen"
        }
        "No Readeck at this address (Settings → Server)" => {
            "Unter dieser Adresse ist kein Readeck (Einstellungen → Server)"
        }
        "Device storage is full" => "Der Speicher des Readers ist voll",
        "No server set (Settings → Server)" => "Kein Server eingestellt (Einstellungen → Server)",
        "Sign-in failed" => "Anmeldung fehlgeschlagen",
        "Signed out" => "Abgemeldet",
        "Checking {server} ..." => "Prüfe {server} ...",
        "Please enter the address of your Readeck server" => {
            "Bitte die Adresse des Readeck-Servers eingeben"
        }
        "Server check failed: {e}" => "Server nicht erreichbar: {e}",
        // Sign-in screen
        "Sign in" => "Anmelden",
        "Open on your phone:\n{url}\n\nand confirm this code:\n\n{code}\n\n(valid for {min} minutes)" => {
            "Am Handy öffnen:\n{url}\n\nund diesen Code bestätigen:\n\n{code}\n\n(gültig {min} Minuten)"
        }
        // Settings
        "Settings" => "Einstellungen",
        "Server" => "Server",
        "Signed in as" => "Angemeldet als",
        "not set – tap to enter" => "nicht eingestellt – antippen",
        "not signed in" => "nicht angemeldet",
        "Sync now" => "Jetzt abgleichen",
        "Sign out" => "Abmelden",
        "Back to list" => "Zurück zur Liste",
        "Remove Pocketdeck from this device" => "Pocketdeck vom Reader entfernen",
        "Remove Pocketdeck" => "Pocketdeck entfernen",
        "Remove" => "Entfernen",
        "Removing ..." => "Wird entfernt …",
        "Deletes the app, its downloaded articles and the sign-in from this reader. The articles stay in Readeck. Reading progress not yet sent is lost. The app list updates after a restart of the reader." => {
            "Löscht die App, die geladenen Artikel und die Anmeldung von diesem Reader. In Readeck bleiben die Artikel erhalten. Noch nicht gemeldeter Lesestand geht verloren. Die App-Liste ändert sich nach einem Neustart des Readers."
        }
        "Readeck client for PocketBook" => "Readeck-Client für PocketBook",
        "Readeck server address" => "Adresse des Readeck-Servers",
        "This device signs out of Readeck. Downloaded articles stay. The next sync needs a new code." => {
            "Das Gerät meldet sich bei Readeck ab. Geladene Artikel bleiben. Beim nächsten Abgleich ist ein neuer Code nötig."
        }
        "Cancel" => "Abbrechen",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn german_and_fallback() {
        assert_eq!(translate("de", "Sync now"), "Jetzt abgleichen");
        assert_eq!(translate("fr", "Sync now"), "Sync now");
        assert_eq!(translate("de", "unknown text"), "unknown text");
        assert_eq!(fill("{n} new articles", &[("n", &3)]), "3 new articles");
        let m = Msg::new("Up to date").and(Msg::with(", {n} failed", &[("n", &2)]));
        assert_eq!(m.render(), "Up to date, 2 failed");
    }
}
