//! Readeck client and sync logic, shared by the device app and the host CLI.

pub mod auth;
pub mod config;
pub mod desktop;
pub mod errors;
pub mod i18n;
pub mod icons;
pub mod progress;
pub mod readeck;
pub mod readercache;
pub mod store;
pub mod sync;
pub mod thumb;
pub mod tracking;

/// Stable identifier of this application, sent during OAuth client registration.
pub const SOFTWARE_ID: &str = "6f0c2b7e-3d4a-4c1e-9b8f-2a5d7e9c1f30";
pub const CLIENT_NAME: &str = "Pocketdeck (PocketBook)";
/// Readeck requires an https URI that resolves to a public address (a host that resolves to a
/// private address inside the LAN is rejected): the project page.
pub const CLIENT_URI: &str = "https://codeberg.org/AndreasUfert/pocketdeck";

pub fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(15))
        .timeout_read(std::time::Duration::from_secs(60))
        .user_agent(concat!("pocketdeck/", env!("CARGO_PKG_VERSION")))
        .build()
}
