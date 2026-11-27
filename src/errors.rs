//! Turns errors into short messages for the status line. Technical details go to the log only.

use crate::i18n::{Msg, UiError};

/// What went wrong, as far as the user can do something about it.
#[derive(Debug, PartialEq)]
pub enum Kind {
    /// No route, DNS failure, refused, timeout, TLS: the server cannot be reached right now.
    Unreachable,
    /// The server answered with 5xx.
    ServerError(u16),
    /// 404 on the API: the address does not point to Readeck (or the path is wrong).
    NotReadeck,
    /// The device storage is full.
    StorageFull,
    Other,
}

pub fn kind(e: &anyhow::Error) -> Kind {
    for c in e.chain() {
        if let Some(u) = c.downcast_ref::<ureq::Error>() {
            return match u {
                ureq::Error::Status(code, _) if *code >= 500 => Kind::ServerError(*code),
                ureq::Error::Status(404, _) => Kind::NotReadeck,
                ureq::Error::Status(..) => Kind::Other,
                ureq::Error::Transport(t) => match t.kind() {
                    ureq::ErrorKind::InvalidUrl | ureq::ErrorKind::UnknownScheme => Kind::Other,
                    _ => Kind::Unreachable,
                },
            };
        }
        if let Some(io) = c.downcast_ref::<std::io::Error>() {
            // ENOSPC; ErrorKind::StorageFull is not stable on our toolchain for all targets.
            if io.raw_os_error() == Some(28) {
                return Kind::StorageFull;
            }
            if matches!(
                io.kind(),
                std::io::ErrorKind::TimedOut
                    | std::io::ErrorKind::ConnectionReset
                    | std::io::ErrorKind::ConnectionAborted
                    | std::io::ErrorKind::UnexpectedEof
            ) {
                return Kind::Unreachable;
            }
        }
    }
    Kind::Other
}

/// Status line text for a failed sync.
pub fn describe(e: &anyhow::Error) -> Msg {
    if let Some(UiError(m)) = e.downcast_ref::<UiError>() {
        return m.clone();
    }
    match kind(e) {
        Kind::Unreachable => Msg::new("Readeck not reachable – showing what is already here"),
        Kind::ServerError(code) => {
            Msg::with("Readeck has a problem ({code}) – try again later", &[("code", &code)])
        }
        Kind::NotReadeck => Msg::new("No Readeck at this address (Settings → Server)"),
        Kind::StorageFull => Msg::new("Device storage is full"),
        Kind::Other => Msg::with("Error: {e}", &[("e", e)]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fetch(url: &str) -> anyhow::Error {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(3))
            .build();
        anyhow::Error::from(agent.get(url).call().unwrap_err()).context("list articles")
    }

    #[test]
    fn refused_and_unresolvable_are_unreachable() {
        // Port 9 (discard) on localhost: nothing listens there.
        assert_eq!(kind(&fetch("http://127.0.0.1:9/api/bookmarks")), Kind::Unreachable);
        // .invalid never resolves (RFC 2606).
        assert_eq!(kind(&fetch("http://readeck.invalid/api/bookmarks")), Kind::Unreachable);
    }

    #[test]
    fn storage_full() {
        let e = anyhow::Error::from(std::io::Error::from_raw_os_error(28)).context("write epub");
        assert_eq!(kind(&e), Kind::StorageFull);
    }

    #[test]
    fn ui_error_passes_through() {
        let e: anyhow::Error = UiError(Msg::new("Sign-in failed")).into();
        assert_eq!(describe(&e), Msg::new("Sign-in failed"));
    }
}
