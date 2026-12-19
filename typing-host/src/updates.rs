//! Untrusted direct-feed validation and selection. No networking or native UI.
use serde::Deserialize;
use std::collections::HashSet;
use typing_core::{Message, msg};

pub const FEED_URL: &str = "https://xdetail.org/downloads/typing/releases.json";
pub const RESPONSE_LIMIT: usize = 64 * 1024;
pub const TIMEOUT_SECONDS: f64 = 10.;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Version {
    numbers: [u32; 3],
    final_release: bool,
}
impl Version {
    pub fn parse(value: &str) -> Option<Self> {
        let (numeric, final_release) = value
            .strip_suffix("-beta")
            .map_or((value, true), |v| (v, false));
        let parts: Vec<_> = numeric.split('.').collect();
        if parts.len() != 3 || value.len() > 48 {
            return None;
        }
        Some(Self {
            numbers: [number(parts[0])?, number(parts[1])?, number(parts[2])?],
            final_release,
        })
    }
}
fn number(value: &str) -> Option<u32> {
    (!value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()))
        .then(|| value.parse().ok())
        .flatten()
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct OsVersion(pub [u32; 3]);
impl OsVersion {
    pub fn parse(value: &str) -> Option<Self> {
        if value.len() > 32 {
            return None;
        }
        let mut result = [0; 3];
        let parts: Vec<_> = value.split('.').collect();
        if parts.is_empty() || parts.len() > 3 {
            return None;
        }
        for (i, part) in parts.iter().enumerate() {
            result[i] = number(part)?;
        }
        Some(Self(result))
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Windows,
    Macos,
}
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Architecture {
    X86,
    X64,
    Arm64,
}
#[derive(Debug, Deserialize)]
struct Feed {
    schema_version: u32,
    releases: Vec<Release>,
}
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Release {
    pub version: String,
    pub name: String,
    pub platform: Platform,
    release_date: String,
    pub page_url: String,
    packages: Vec<Package>,
}
#[derive(Clone, Debug, Deserialize, PartialEq)]
struct Package {
    architecture: Architecture,
    min_os_version: String,
    download_url: String,
}
#[derive(Debug, PartialEq)]
pub enum Discovery {
    Newer(Release),
    Current(String),
    Ahead(String),
    NoApplicableRelease,
}
impl Discovery {
    pub fn message(&self) -> Message {
        match self {
            Self::Newer(r) => msg!(
                "updates.newer",
                "{name} ({version}) is available.",
                name = &r.name,
                version = &r.version
            ),
            Self::Current(v) => msg!(
                "updates.current",
                "You have the latest compatible version ({version}).",
                version = v
            ),
            Self::Ahead(v) => msg!(
                "updates.ahead",
                "Your version is newer than the published compatible version ({version}).",
                version = v
            ),
            Self::NoApplicableRelease => msg!(
                "updates.none",
                "No published release applies to this platform, architecture and OS version."
            ),
        }
    }
    pub fn page_url(&self) -> Option<&str> {
        match self {
            Self::Newer(r) => Some(&r.page_url),
            _ => None,
        }
    }
}
pub fn invalid_feed() -> Message {
    msg!(
        "updates.invalid",
        "The release feed is invalid or unsupported."
    )
}

/// Deliberately narrow official destinations; metadata cannot supply arbitrary URLs.
pub fn approved_page(value: &str, platform: Platform) -> bool {
    let Some(path) = official_path(value) else {
        return false;
    };
    if !path.starts_with("/typing/") {
        return false;
    }
    match platform {
        Platform::Windows => true,
        // The existing Windows-only #download section cannot be a Mac offer.
        Platform::Macos => path.starts_with("/typing/macos/") || path.starts_with("/typing/#macos"),
    }
}
fn official_path(value: &str) -> Option<&str> {
    let path = value.strip_prefix("https://xdetail.org")?;
    (value.len() <= 2048
        && path.starts_with('/')
        && !path.contains("..")
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/._-#".contains(&b)))
    .then_some(path)
}
fn valid_date(value: &str) -> bool {
    if value.len() != 10
        || value.as_bytes()[4] != b'-'
        || value.as_bytes()[7] != b'-'
        || !value.is_ascii()
    {
        return false;
    }
    let (Some(y), Some(m), Some(d)) = (
        number(&value[..4]),
        number(&value[5..7]),
        number(&value[8..]),
    ) else {
        return false;
    };
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) => 29,
        2 => 28,
        _ => 0,
    };
    y > 0 && d > 0 && d <= days
}
fn plain_name(value: &str) -> bool {
    !value.trim().is_empty()
        && value.len() <= 256
        && !value.chars().any(|c| {
            c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}

pub fn discover(
    bytes: &[u8],
    installed: &str,
    platform: Platform,
    architecture: Architecture,
    os: OsVersion,
) -> Result<Discovery, Message> {
    if bytes.len() > RESPONSE_LIMIT {
        return Err(invalid_feed());
    }
    let installed = Version::parse(installed).ok_or_else(|| {
        msg!(
            "updates.version_invalid",
            "This build's application version is unsupported for update checking."
        )
    })?;
    let feed: Feed = serde_json::from_slice(bytes).map_err(|_| invalid_feed())?;
    if feed.schema_version != 1 || feed.releases.len() > 128 {
        return Err(invalid_feed());
    }
    let mut identities = HashSet::new();
    let mut best: Option<(Version, Release)> = None;
    for release in feed.releases {
        let version = Version::parse(&release.version).ok_or_else(invalid_feed)?;
        if !identities.insert((release.platform, version))
            || !plain_name(&release.name)
            || !valid_date(&release.release_date)
            || !approved_page(&release.page_url, release.platform)
            || release.packages.is_empty()
            || release.packages.len() > 3
        {
            return Err(invalid_feed());
        }
        let mut architectures = HashSet::new();
        let mut compatible = false;
        for package in &release.packages {
            let minimum = OsVersion::parse(&package.min_os_version).ok_or_else(invalid_feed)?;
            let prefix = format!("/downloads/typing/{}/", release.version);
            let download = official_path(&package.download_url).ok_or_else(invalid_feed)?;
            let filename = download.strip_prefix(&prefix).ok_or_else(invalid_feed)?;
            if !architectures.insert(package.architecture)
                || filename.is_empty()
                || filename.contains(['/', '#'])
            {
                return Err(invalid_feed());
            }
            compatible |= release.platform == platform
                && package.architecture == architecture
                && minimum <= os;
        }
        if compatible && best.as_ref().is_none_or(|(v, _)| version > *v) {
            best = Some((version, release));
        }
    }
    Ok(match best {
        None => Discovery::NoApplicableRelease,
        Some((version, release)) => match version.cmp(&installed) {
            std::cmp::Ordering::Greater => Discovery::Newer(release),
            std::cmp::Ordering::Equal => Discovery::Current(release.version),
            std::cmp::Ordering::Less => Discovery::Ahead(release.version),
        },
    })
}

#[cfg(test)]
#[path = "updates_tests.rs"]
mod tests;
