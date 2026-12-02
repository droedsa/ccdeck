//! Account usage limits (5 hours / week).
//!
//! 1. Claude Code's cache (`cachedUsageUtilization` in .claude.json): no requests, but may be stale.
//! 2. The “Check usage limits” button: the same server request Claude Code makes for /usage:
//!    GET https://api.anthropic.com/api/oauth/usage with the account's OAuth token from
//!    <config>/.credentials.json. The token is only read and is only sent to api.anthropic.com.
//!    An expired token is NOT refreshed (a refresh could break the Claude Code sign-in).
//!    The server rate-limits, so we request at most once a minute per account.

use crate::accounts::Usage;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const URL: &str = "https://api.anthropic.com/api/oauth/usage";
const PROFILE_URL: &str = "https://api.anthropic.com/api/oauth/profile";

/// Who is actually signed in to the config, by token rather than .claude.json
/// (that one is shared: the Claude app and the VS Code extension overwrite it).
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Profile {
    pub email: Option<String>,
    pub account_uuid: Option<String>,
    pub org_uuid: Option<String>,
    pub org_name: Option<String>,
    pub fetched_ms: u64,
    /// .credentials.json mtime at check time: if the sign-in changed, the profile is stale
    pub creds_mtime: u64,
}

pub fn creds_mtime(config_dir: &Path) -> u64 {
    fs::metadata(config_dir.join(".credentials.json"))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Parses the utilization object: { five_hour: {utilization, resets_at}, seven_day: {...} }.
pub fn parse(ut: &Value, fetched_ms: Option<u64>) -> Usage {
    let pick = |k: &str| -> (Option<f64>, Option<String>) {
        match ut.get(k) {
            Some(w) if !w.is_null() => (
                w.get("utilization").and_then(|x| x.as_f64()),
                w.get("resets_at").and_then(|x| x.as_str()).map(String::from),
            ),
            _ => (None, None),
        }
    };
    let (fh, fhr) = pick("five_hour");
    let (sd, sdr) = pick("seven_day");
    Usage {
        five_hour: fh,
        five_hour_resets: fhr,
        seven_day: sd,
        seven_day_resets: sdr,
        fetched_ms,
        live: false,
    }
}

fn token(config_dir: &Path) -> Result<String, String> {
    let text = fs::read_to_string(config_dir.join(".credentials.json")).map_err(|_| {
        if cfg!(target_os = "macos") {
            "On macOS the sign-in is stored in Keychain, so usage limits here come only from Claude Code's cache for now.".to_string()
        } else {
            "You're not signed in to this account.".to_string()
        }
    })?;
    let v: Value = serde_json::from_str(&text).map_err(|_| "Couldn't read the sign-in data.".to_string())?;
    let o = v.get("claudeAiOauth").ok_or("You're not signed in to this account.")?;
    let expires = o.get("expiresAt").and_then(|x| x.as_u64()).unwrap_or(0);
    if expires != 0 && expires < now_ms() + 60_000 {
        return Err("This sign-in hasn't been refreshed in a while. Open any chat with this account (Claude Code refreshes it automatically) and check again.".into());
    }
    o.get("accessToken")
        .and_then(|x| x.as_str())
        .map(String::from)
        .ok_or_else(|| "You're not signed in to this account.".into())
}

/// GET to api.anthropic.com with the account token; returns user-friendly errors.
fn get_json(config_dir: &Path, url: &str) -> Result<Value, String> {
    let token = token(config_dir)?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(8)))
        .http_status_as_error(false)
        .build()
        .into();
    let mut resp = agent
        .get(url)
        .header("Authorization", &format!("Bearer {token}"))
        .header("anthropic-beta", "oauth-2025-04-20")
        .header("User-Agent", "ccdeck")
        .call()
        .map_err(|e| format!("Couldn't reach the server: {e}"))?;
    let status = resp.status().as_u16();
    match status {
        200 => {}
        429 => {
            let wait = resp
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .map(|s| format!(" in {s} s"))
                .unwrap_or_else(|| " a bit later".into());
            return Err(format!("The server is rate-limiting requests. Try again{wait}."));
        }
        401 | 403 => return Err("This sign-in has expired. Open a chat with this account or sign in again.".into()),
        s => return Err(format!("The server responded with {s}.")),
    }
    resp.body_mut().read_json().map_err(|_| "Unexpected server response.".to_string())
}

/// Fetch usage limits from the server.
pub fn fetch(config_dir: &Path) -> Result<Usage, String> {
    let v = get_json(config_dir, URL)?;
    let mut u = parse(&v, Some(now_ms()));
    if u.five_hour.is_none() && u.seven_day.is_none() {
        return Err("The server didn't return usage limits.".into());
    }
    u.live = true;
    Ok(u)
}

/// Find out who is signed in to the config.
pub fn fetch_profile(config_dir: &Path) -> Result<Profile, String> {
    let mtime = creds_mtime(config_dir);
    let v = get_json(config_dir, PROFILE_URL)?;
    let s = |p: &str| v.pointer(p).and_then(|x| x.as_str()).map(String::from);
    Ok(Profile {
        email: s("/account/email"),
        account_uuid: s("/account/uuid"),
        org_uuid: s("/organization/uuid"),
        org_name: s("/organization/name"),
        fetched_ms: now_ms(),
        creds_mtime: mtime,
    })
}

#[cfg(test)]
mod tests {
    /// Manual check on the developer machine: cargo test usage -- --ignored --nocapture
    #[test]
    #[ignore]
    fn fetch_both_accounts() {
        for dir in [crate::accounts::default_claude_dir(), crate::accounts::home().join(".claude-work")] {
            if let Ok(p) = super::fetch_profile(&dir) {
                println!("{}: profile {:?} / {:?}", dir.display(), p.email.as_deref().and_then(|e| e.split('@').nth(1)), p.org_name);
            }
            match super::fetch(&dir) {
                Ok(u) => println!("{}: 5h {:?}% · week {:?}%", dir.display(), u.five_hour, u.seven_day),
                Err(e) => println!("{}: {e}", dir.display()),
            }
        }
    }
}
