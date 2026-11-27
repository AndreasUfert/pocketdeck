//! OAuth 2.0 Device Code Flow against Readeck (see docs/firmware-notes.md).

use anyhow::{bail, Context, Result};
use serde::Deserialize;
use serde_json::json;
use std::time::{Duration, Instant};

const GRANT_DEVICE_CODE: &str = "urn:ietf:params:oauth:grant-type:device_code";
pub const SCOPES: &str = "bookmarks:read bookmarks:write";

/// What the user needs to see to approve the device.
#[derive(Debug, Clone)]
pub struct UserPrompt {
    /// Code with a dash in the middle, e.g. "ABCD-EFGH".
    pub user_code: String,
    pub verification_uri: String,
    pub verification_uri_complete: String,
    pub expires_in: u64,
}

#[derive(Deserialize)]
struct ClientResponse {
    client_id: String,
}

#[derive(Deserialize)]
struct DeviceResponse {
    device_code: String,
    user_code: String,
    verification_uri: String,
    verification_uri_complete: String,
    expires_in: u64,
    interval: u64,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: Option<String>,
    error: Option<String>,
}

/// Turns an HTTP status error into an error that includes the response body (OAuth error JSON).
fn with_body(e: ureq::Error) -> anyhow::Error {
    match e {
        ureq::Error::Status(code, r) => {
            let body = r.into_string().unwrap_or_default();
            anyhow::anyhow!("HTTP {code}: {}", body.chars().take(500).collect::<String>())
        }
        other => other.into(),
    }
}

fn format_user_code(code: &str) -> String {
    if code.len() == 8 && code.is_ascii() {
        format!("{}-{}", &code[..4], &code[4..])
    } else {
        code.to_string()
    }
}

/// Runs the device flow. `show` is called once with the code to display;
/// returns the access token once the user approved it in Readeck.
pub fn device_login(
    agent: &ureq::Agent,
    base: &str,
    show: impl FnOnce(&UserPrompt),
) -> Result<String> {
    let base = base.trim_end_matches('/');

    // Readeck clients are ephemeral: register a new one for every login.
    let client: ClientResponse = agent
        .post(&format!("{base}/api/oauth/client"))
        .send_json(json!({
            "client_name": crate::CLIENT_NAME,
            "client_uri": crate::CLIENT_URI,
            "software_id": crate::SOFTWARE_ID,
            "software_version": env!("CARGO_PKG_VERSION"),
            "grant_types": [GRANT_DEVICE_CODE],
        }))
        .map_err(with_body)
        .context("register OAuth client")?
        .into_json()?;

    let device: DeviceResponse = agent
        .post(&format!("{base}/api/oauth/device"))
        .send_json(json!({ "client_id": client.client_id, "scope": SCOPES }))
        .map_err(with_body)
        .context("request device code")?
        .into_json()?;

    show(&UserPrompt {
        user_code: format_user_code(&device.user_code),
        verification_uri: device.verification_uri.clone(),
        verification_uri_complete: device.verification_uri_complete.clone(),
        expires_in: device.expires_in,
    });

    let deadline = Instant::now() + Duration::from_secs(device.expires_in);
    let mut interval = Duration::from_secs(device.interval.max(5));
    while Instant::now() < deadline {
        std::thread::sleep(interval);
        let resp = agent
            .post(&format!("{base}/api/oauth/token"))
            .send_json(json!({
                "grant_type": GRANT_DEVICE_CODE,
                "client_id": client.client_id,
                "device_code": device.device_code,
            }));
        // OAuth errors come back as 4xx with a JSON body.
        let resp = match resp {
            Ok(r) => r,
            Err(ureq::Error::Status(code, r)) if code < 500 => r,
            Err(e) => return Err(e).context("poll token"),
        };
        let token: TokenResponse = resp.into_json()?;
        if let Some(t) = token.access_token {
            return Ok(t);
        }
        match token.error.as_deref() {
            Some("authorization_pending") => {}
            Some("slow_down") => interval += Duration::from_secs(5),
            Some("access_denied") => bail!("access denied in Readeck"),
            Some("expired_token") => bail!("code expired"),
            other => bail!("token error: {}", other.unwrap_or("unknown")),
        }
    }
    bail!("code expired")
}

/// Revokes a token on the server (best effort when logging out).
pub fn revoke(agent: &ureq::Agent, base: &str, token: &str) -> Result<()> {
    agent
        .post(&format!("{}/api/oauth/revoke", base.trim_end_matches('/')))
        .set("Authorization", &format!("Bearer {token}"))
        .send_json(json!({ "token": token }))
        .map_err(with_body)
        .context("revoke token")?;
    Ok(())
}

