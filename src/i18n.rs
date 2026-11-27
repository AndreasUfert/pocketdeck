//! User-facing strings. English is the source language; translations are looked up by the
//! English text. Placeholders like `{n}` are filled with [`fill`].
//!
//! To add a language: add a table like [`DE`] and list it in [`LANGUAGES`].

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

/// Translation tables: English text → translation. Every table has the same keys (tested).
const LANGUAGES: &[(&str, &[(&str, &str)])] = &[("de", DE), ("es", ES), ("fr", FR)];

fn translate(lang: &str, en: &'static str) -> &'static str {
    LANGUAGES
        .iter()
        .find(|(code, _)| *code == lang)
        .and_then(|(_, table)| table.iter().find(|(k, _)| *k == en))
        .map(|(_, t)| *t)
        .unwrap_or(en)
}

/// German.
const DE: &[(&str, &str)] = &[
    ("No articles.\nShared articles appear here after syncing.",
     "Keine Artikel.\nGeteilte Artikel erscheinen hier nach dem Abgleich."),
    (" · {m} min",
     " · {m} Min."),
    (" · new",
     " · neu"),
    (" · read",
     " · gelesen"),
    (" · {p} % read",
     " · {p} % gelesen"),
    ("Page {p} of {n}   ·   buttons turn pages",
     "Seite {p} von {n}   ·   Tasten blättern"),
    ("Search",
     "Suchen"),
    ("Search: {q}",
     "Suche: {q}"),
    ("No matching articles.",
     "Keine passenden Artikel."),
    ("Connecting to Wi-Fi ...",
     "Verbinde mit dem WLAN ..."),
    ("No Wi-Fi – showing what is already here",
     "Kein WLAN – gezeigt wird, was schon da ist"),
    ("No Wi-Fi",
     "Kein WLAN"),
    ("Flight mode – showing what is already here",
     "Flugmodus – gezeigt wird, was schon da ist"),
    ("Signing in ...",
     "Melde an ..."),
    ("Looking for new articles ...",
     "Suche neue Artikel ..."),
    ("Downloading {i} of {n}: {title}",
     "Lade {i} von {n}: {title}"),
    ("Up to date",
     "Aktuell"),
    ("1 new article",
     "1 neuer Artikel"),
    ("{n} new articles",
     "{n} neue Artikel"),
    (", {n} failed",
     ", {n} fehlgeschlagen"),
    (", {n} archived",
     ", {n} archiviert"),
    ("Archive now",
     "Jetzt archivieren"),
    ("Mark as unread",
     "Als ungelesen markieren"),
    ("Error: {e}",
     "Fehler: {e}"),
    ("Readeck not reachable – showing what is already here",
     "Readeck nicht erreichbar – gezeigt wird, was schon da ist"),
    ("Readeck has a problem ({code}) – try again later",
     "Readeck hat ein Problem ({code}) – später noch einmal versuchen"),
    ("No Readeck at this address (Settings → Server)",
     "Unter dieser Adresse ist kein Readeck (Einstellungen → Server)"),
    ("Device storage is full",
     "Der Speicher des Readers ist voll"),
    ("No server set (Settings → Server)",
     "Kein Server eingestellt (Einstellungen → Server)"),
    ("Sign-in failed",
     "Anmeldung fehlgeschlagen"),
    ("Signed out",
     "Abgemeldet"),
    ("Checking {server} ...",
     "Prüfe {server} ..."),
    ("Please enter the address of your Readeck server",
     "Bitte die Adresse des Readeck-Servers eingeben"),
    ("Server check failed: {e}",
     "Server nicht erreichbar: {e}"),
    ("Sign in",
     "Anmelden"),
    ("Open on your phone:\n{url}\n\nand confirm this code:\n\n{code}\n\n(valid for {min} minutes)",
     "Am Handy öffnen:\n{url}\n\nund diesen Code bestätigen:\n\n{code}\n\n(gültig {min} Minuten)"),
    ("Settings",
     "Einstellungen"),
    ("Server",
     "Server"),
    ("Signed in as",
     "Angemeldet als"),
    ("not set – tap to enter",
     "nicht eingestellt – antippen"),
    ("not signed in",
     "nicht angemeldet"),
    ("Sync now",
     "Jetzt abgleichen"),
    ("Sign out",
     "Abmelden"),
    ("Back to list",
     "Zurück zur Liste"),
    ("Remove Pocketdeck from this device",
     "Pocketdeck vom Reader entfernen"),
    ("Remove Pocketdeck",
     "Pocketdeck entfernen"),
    ("Remove",
     "Entfernen"),
    ("Removing ...",
     "Wird entfernt …"),
    ("Deletes the app, its downloaded articles and the sign-in from this reader. The articles stay in Readeck. Reading progress not yet sent is lost. The app list updates after a restart of the reader.",
     "Löscht die App, die geladenen Artikel und die Anmeldung von diesem Reader. In Readeck bleiben die Artikel erhalten. Noch nicht gemeldeter Lesestand geht verloren. Die App-Liste ändert sich nach einem Neustart des Readers."),
    ("Readeck client for PocketBook",
     "Readeck-Client für PocketBook"),
    ("Readeck server address",
     "Adresse des Readeck-Servers"),
    ("This device signs out of Readeck. Downloaded articles stay. The next sync needs a new code.",
     "Das Gerät meldet sich bei Readeck ab. Geladene Artikel bleiben. Beim nächsten Abgleich ist ein neuer Code nötig."),
    ("Cancel",
     "Abbrechen"),
];

/// Spanish.
const ES: &[(&str, &str)] = &[
    ("No articles.\nShared articles appear here after syncing.",
     "No hay artículos.\nLos artículos compartidos aparecen aquí tras sincronizar."),
    (" · {m} min",
     " · {m} min"),
    (" · new",
     " · nuevo"),
    (" · read",
     " · leído"),
    (" · {p} % read",
     " · {p} % leído"),
    ("Page {p} of {n}   ·   buttons turn pages",
     "Página {p} de {n}   ·   los botones pasan página"),
    ("Search",
     "Buscar"),
    ("Search: {q}",
     "Búsqueda: {q}"),
    ("No matching articles.",
     "Ningún artículo coincide."),
    ("Connecting to Wi-Fi ...",
     "Conectando a la wifi ..."),
    ("No Wi-Fi – showing what is already here",
     "Sin wifi – se muestra lo que ya está aquí"),
    ("No Wi-Fi",
     "Sin wifi"),
    ("Flight mode – showing what is already here",
     "Modo avión – se muestra lo que ya está aquí"),
    ("Signing in ...",
     "Iniciando sesión ..."),
    ("Looking for new articles ...",
     "Buscando artículos nuevos ..."),
    ("Downloading {i} of {n}: {title}",
     "Descargando {i} de {n}: {title}"),
    ("Up to date",
     "Al día"),
    ("1 new article",
     "1 artículo nuevo"),
    ("{n} new articles",
     "{n} artículos nuevos"),
    (", {n} failed",
     ", {n} con error"),
    (", {n} archived",
     ", {n} archivados"),
    ("Archive now",
     "Archivar ahora"),
    ("Mark as unread",
     "Marcar como no leído"),
    ("Error: {e}",
     "Error: {e}"),
    ("Readeck not reachable – showing what is already here",
     "Readeck no responde – se muestra lo que ya está aquí"),
    ("Readeck has a problem ({code}) – try again later",
     "Readeck tiene un problema ({code}) – inténtalo más tarde"),
    ("No Readeck at this address (Settings → Server)",
     "No hay Readeck en esta dirección (Ajustes → Servidor)"),
    ("Device storage is full",
     "La memoria del lector está llena"),
    ("No server set (Settings → Server)",
     "No hay servidor configurado (Ajustes → Servidor)"),
    ("Sign-in failed",
     "Error al iniciar sesión"),
    ("Signed out",
     "Sesión cerrada"),
    ("Checking {server} ...",
     "Comprobando {server} ..."),
    ("Please enter the address of your Readeck server",
     "Introduce la dirección de tu servidor Readeck"),
    ("Server check failed: {e}",
     "No se pudo comprobar el servidor: {e}"),
    ("Sign in",
     "Iniciar sesión"),
    ("Open on your phone:\n{url}\n\nand confirm this code:\n\n{code}\n\n(valid for {min} minutes)",
     "Abre en tu móvil:\n{url}\n\ny confirma este código:\n\n{code}\n\n(válido durante {min} minutos)"),
    ("Settings",
     "Ajustes"),
    ("Server",
     "Servidor"),
    ("Signed in as",
     "Sesión iniciada como"),
    ("not set – tap to enter",
     "sin configurar – toca para introducir"),
    ("not signed in",
     "sin sesión iniciada"),
    ("Sync now",
     "Sincronizar ahora"),
    ("Sign out",
     "Cerrar sesión"),
    ("Back to list",
     "Volver a la lista"),
    ("Remove Pocketdeck from this device",
     "Quitar Pocketdeck de este lector"),
    ("Remove Pocketdeck",
     "Quitar Pocketdeck"),
    ("Remove",
     "Quitar"),
    ("Removing ...",
     "Quitando ..."),
    ("Deletes the app, its downloaded articles and the sign-in from this reader. The articles stay in Readeck. Reading progress not yet sent is lost. The app list updates after a restart of the reader.",
     "Borra la aplicación, los artículos descargados y la sesión de este lector. Los artículos se conservan en Readeck. Se pierde el progreso de lectura aún no enviado. La lista de aplicaciones se actualiza tras reiniciar el lector."),
    ("Readeck client for PocketBook",
     "Cliente de Readeck para PocketBook"),
    ("Readeck server address",
     "Dirección del servidor Readeck"),
    ("This device signs out of Readeck. Downloaded articles stay. The next sync needs a new code.",
     "Este lector cerrará la sesión en Readeck. Los artículos descargados se conservan. La próxima sincronización necesitará un código nuevo."),
    ("Cancel",
     "Cancelar"),
];

/// French.
const FR: &[(&str, &str)] = &[
    ("No articles.\nShared articles appear here after syncing.",
     "Aucun article.\nLes articles partagés apparaissent ici après la synchronisation."),
    (" · {m} min",
     " · {m} min"),
    (" · new",
     " · nouveau"),
    (" · read",
     " · lu"),
    (" · {p} % read",
     " · lu à {p} %"),
    ("Page {p} of {n}   ·   buttons turn pages",
     "Page {p} sur {n}   ·   les boutons tournent les pages"),
    ("Search",
     "Rechercher"),
    ("Search: {q}",
     "Recherche : {q}"),
    ("No matching articles.",
     "Aucun article correspondant."),
    ("Connecting to Wi-Fi ...",
     "Connexion au Wi-Fi ..."),
    ("No Wi-Fi – showing what is already here",
     "Pas de Wi-Fi – affichage de ce qui est déjà là"),
    ("No Wi-Fi",
     "Pas de Wi-Fi"),
    ("Flight mode – showing what is already here",
     "Mode avion – affichage de ce qui est déjà là"),
    ("Signing in ...",
     "Connexion ..."),
    ("Looking for new articles ...",
     "Recherche de nouveaux articles ..."),
    ("Downloading {i} of {n}: {title}",
     "Téléchargement {i} sur {n} : {title}"),
    ("Up to date",
     "À jour"),
    ("1 new article",
     "1 nouvel article"),
    ("{n} new articles",
     "{n} nouveaux articles"),
    (", {n} failed",
     ", {n} en échec"),
    (", {n} archived",
     ", {n} archivés"),
    ("Archive now",
     "Archiver maintenant"),
    ("Mark as unread",
     "Marquer comme non lu"),
    ("Error: {e}",
     "Erreur : {e}"),
    ("Readeck not reachable – showing what is already here",
     "Readeck injoignable – affichage de ce qui est déjà là"),
    ("Readeck has a problem ({code}) – try again later",
     "Readeck rencontre un problème ({code}) – réessayez plus tard"),
    ("No Readeck at this address (Settings → Server)",
     "Pas de Readeck à cette adresse (Paramètres → Serveur)"),
    ("Device storage is full",
     "La mémoire de la liseuse est pleine"),
    ("No server set (Settings → Server)",
     "Aucun serveur configuré (Paramètres → Serveur)"),
    ("Sign-in failed",
     "Échec de la connexion"),
    ("Signed out",
     "Déconnecté"),
    ("Checking {server} ...",
     "Vérification de {server} ..."),
    ("Please enter the address of your Readeck server",
     "Saisissez l'adresse de votre serveur Readeck"),
    ("Server check failed: {e}",
     "Échec de la vérification du serveur : {e}"),
    ("Sign in",
     "Se connecter"),
    ("Open on your phone:\n{url}\n\nand confirm this code:\n\n{code}\n\n(valid for {min} minutes)",
     "Ouvrez sur votre téléphone :\n{url}\n\net confirmez ce code :\n\n{code}\n\n(valable {min} minutes)"),
    ("Settings",
     "Paramètres"),
    ("Server",
     "Serveur"),
    ("Signed in as",
     "Connecté en tant que"),
    ("not set – tap to enter",
     "non défini – touchez pour saisir"),
    ("not signed in",
     "non connecté"),
    ("Sync now",
     "Synchroniser maintenant"),
    ("Sign out",
     "Se déconnecter"),
    ("Back to list",
     "Retour à la liste"),
    ("Remove Pocketdeck from this device",
     "Supprimer Pocketdeck de cette liseuse"),
    ("Remove Pocketdeck",
     "Supprimer Pocketdeck"),
    ("Remove",
     "Supprimer"),
    ("Removing ...",
     "Suppression ..."),
    ("Deletes the app, its downloaded articles and the sign-in from this reader. The articles stay in Readeck. Reading progress not yet sent is lost. The app list updates after a restart of the reader.",
     "Supprime l'application, les articles téléchargés et la connexion de cette liseuse. Les articles restent dans Readeck. La progression de lecture pas encore envoyée est perdue. La liste des applications est mise à jour après un redémarrage de la liseuse."),
    ("Readeck client for PocketBook",
     "Client Readeck pour PocketBook"),
    ("Readeck server address",
     "Adresse du serveur Readeck"),
    ("This device signs out of Readeck. Downloaded articles stay. The next sync needs a new code.",
     "Cette liseuse se déconnecte de Readeck. Les articles téléchargés restent. La prochaine synchronisation demandera un nouveau code."),
    ("Cancel",
     "Annuler"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn german_and_fallback() {
        assert_eq!(translate("de", "Sync now"), "Jetzt abgleichen");
        assert_eq!(translate("fr", "Sync now"), "Synchroniser maintenant");
        assert_eq!(translate("it", "Sync now"), "Sync now");
        assert_eq!(translate("de", "unknown text"), "unknown text");
        assert_eq!(fill("{n} new articles", &[("n", &3)]), "3 new articles");
        let m = Msg::new("Up to date").and(Msg::with(", {n} failed", &[("n", &2)]));
        assert_eq!(m.render(), "Up to date, 2 failed");
    }

    #[test]
    fn all_languages_have_all_texts() {
        let keys = |t: &[(&'static str, &'static str)]| t.iter().map(|(k, _)| *k).collect::<std::collections::BTreeSet<_>>();
        for (code, table) in LANGUAGES {
            assert_eq!(keys(table), keys(DE), "{code} differs from de");
            assert_eq!(keys(table).len(), table.len(), "{code} has duplicates");
            for (k, v) in *table {
                // Same placeholders in the translation.
                let ph = |s: &str| s.split('{').skip(1).filter_map(|p| p.split('}').next()).map(String::from).collect::<std::collections::BTreeSet<_>>();
                assert_eq!(ph(k), ph(v), "{code}: placeholders of {k:?}");
            }
        }
    }
}
