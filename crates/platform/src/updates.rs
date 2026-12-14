//! Update checking against the GitHub Releases API, mirroring
//! `FlameshotDaemon::checkForUpdates` (24 h polling is driven by the
//! binary's startup thread; the tray's manual check calls
//! [`check_latest_release`] synchronously).
//!
//! Uses `ureq` with rustls; failures are reported as strings for the
//! tray/logger to surface. No release logic depends on this succeeding.

/// Latest-release coordinates parsed from the GitHub API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseInfo {
    /// Tag name, e.g. `v15.0.0`.
    pub tag: String,
    /// Release page URL.
    pub url: String,
}

/// Parse a `/releases/latest` JSON payload. `Ok(None)` when the payload
/// carries no tag (unexpected shape), `Err` on malformed JSON.
pub fn parse_latest_release(json: &str) -> Result<Option<ReleaseInfo>, String> {
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("invalid release JSON: {e}"))?;
    let tag = value.get("tag_name").and_then(|v| v.as_str());
    let url = value.get("html_url").and_then(|v| v.as_str());
    match (tag, url) {
        (Some(tag), Some(url)) => Ok(Some(ReleaseInfo {
            tag: tag.to_string(),
            url: url.to_string(),
        })),
        (None, None) => Ok(None),
        _ => Err("release JSON missing tag_name or html_url".to_string()),
    }
}

fn parse_version(v: &str) -> (Vec<u32>, Option<String>) {
    let v = v.trim().trim_start_matches('v');
    let (base, pre) = match v.split_once('-') {
        Some((b, p)) => (b, Some(p.to_string())),
        None => (v, None),
    };
    let nums = base
        .split('.')
        .map(|part| {
            let digits: String = part.chars().take_while(char::is_ascii_digit).collect();
            digits.parse::<u32>().unwrap_or(0)
        })
        .collect();
    (nums, pre)
}

/// True when `latest_tag` is a newer release than `current`
/// (a stable tag outranks its own prereleases: `15.0.0` > `15.0.0-beta.1`).
#[must_use]
pub fn is_newer_version(current: &str, latest_tag: &str) -> bool {
    let (cur, cur_pre) = parse_version(current);
    let (new, new_pre) = parse_version(latest_tag);
    let len = cur.len().max(new.len());
    for i in 0..len {
        let c = cur.get(i).copied().unwrap_or(0);
        let n = new.get(i).copied().unwrap_or(0);
        if n != c {
            return n > c;
        }
    }
    // Same numeric base: stable beats prerelease; between prereleases,
    // compare dot-separated identifiers (numeric when both numeric).
    match (cur_pre, new_pre) {
        (Some(_), None) => true,
        (None, _) => false,
        (Some(a), Some(b)) => {
            let ap: Vec<&str> = a.split('.').collect();
            let bp: Vec<&str> = b.split('.').collect();
            for i in 0..ap.len().max(bp.len()) {
                let (x, y) = (ap.get(i), bp.get(i));
                match (x, y) {
                    (None, Some(_)) => return true,
                    (Some(_) | None, None) => return false,
                    (Some(x), Some(y)) => {
                        if x == y {
                            continue;
                        }
                        return match (x.parse::<u32>(), y.parse::<u32>()) {
                            (Ok(xn), Ok(yn)) => yn > xn,
                            _ => y > x,
                        };
                    }
                }
            }
            false
        }
    }
}

/// Query `https://api.github.com/repos/<repo>/releases/latest`.
pub fn check_latest_release(repo: &str) -> Result<Option<ReleaseInfo>, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(8))
        .build();
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let body = agent
        .get(&url)
        .set("User-Agent", "flameshot-rust")
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("update check request failed: {e}"))?
        .into_string()
        .map_err(|e| format!("update check response unreadable: {e}"))?;
    parse_latest_release(&body)
}
