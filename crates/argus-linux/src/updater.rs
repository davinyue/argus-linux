//! Application update checking, mirror routing, SHA-256 verification, release notes, and notifications.
use serde::{Deserialize, Serialize};
use std::{
    cmp::Ordering,
    collections::HashMap,
    fs::{self, File},
    io::Read,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

pub const GITHUB_REPO_URL: &str = "https://github.com/davinyue/argus-linux";
pub const GITHUB_RELEASES_URL: &str = "https://github.com/davinyue/argus-linux/releases";
pub const GITHUB_API_RELEASES_URL: &str =
    "https://api.github.com/repos/davinyue/argus-linux/releases?per_page=15";
pub const AUTO_CHECK_INTERVAL_SECS: u64 = 24 * 3600;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateChannel {
    #[default]
    Stable,
    Beta,
}

impl UpdateChannel {
    pub const ALL: [Self; 2] = [Self::Stable, Self::Beta];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadRoute {
    #[default]
    Auto,
    Direct,
    ProxyFirst,
}

impl DownloadRoute {
    pub const ALL: [Self; 3] = [Self::Auto, Self::Direct, Self::ProxyFirst];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MirrorProxy {
    #[default]
    GhProxy,
    GhFast,
    GhProxyNet,
}

impl MirrorProxy {
    pub const ALL: [Self; 3] = [Self::GhProxy, Self::GhFast, Self::GhProxyNet];

    pub const fn host(self) -> &'static str {
        match self {
            Self::GhProxy => "gh-proxy.com",
            Self::GhFast => "ghfast.top",
            Self::GhProxyNet => "ghproxy.net",
        }
    }

    pub fn wrap_url(self, target_url: &str) -> String {
        format!("https://{}/{target_url}", self.host())
    }

    pub fn ordered_fallbacks(self) -> Vec<Self> {
        let mut out = vec![self];
        for p in Self::ALL {
            if p != self {
                out.push(p);
            }
        }
        out
    }
}

fn default_true() -> bool {
    true
}

fn deserialize_channel<'de, D>(deserializer: D) -> Result<UpdateChannel, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let v = serde_json::Value::deserialize(deserializer)?;
    Ok(match v.as_str() {
        Some("beta") | Some("prerelease") => UpdateChannel::Beta,
        _ => UpdateChannel::Stable,
    })
}

fn deserialize_route<'de, D>(deserializer: D) -> Result<DownloadRoute, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let v = serde_json::Value::deserialize(deserializer)?;
    Ok(match v.as_str() {
        Some("direct") => DownloadRoute::Direct,
        Some("proxy_first") => DownloadRoute::ProxyFirst,
        _ => DownloadRoute::Auto,
    })
}

fn deserialize_mirror<'de, D>(deserializer: D) -> Result<MirrorProxy, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let v = serde_json::Value::deserialize(deserializer)?;
    Ok(match v.as_str() {
        Some("gh_fast") | Some("ghfast.top") => MirrorProxy::GhFast,
        Some("gh_proxy_net") | Some("ghproxy.net") => MirrorProxy::GhProxyNet,
        _ => MirrorProxy::GhProxy,
    })
}

fn deserialize_opt_string<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let v = serde_json::Value::deserialize(deserializer)?;
    Ok(v.as_str().and_then(|s| {
        let trimmed = s.trim();
        if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
            None
        } else {
            Some(trimmed.to_owned())
        }
    }))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateSettings {
    #[serde(default = "default_true")]
    pub auto_check: bool,
    #[serde(default = "default_true")]
    pub notify_new_version: bool,
    #[serde(default = "default_true")]
    pub show_release_notes: bool,
    #[serde(default, deserialize_with = "deserialize_channel")]
    pub channel: UpdateChannel,
    #[serde(default, deserialize_with = "deserialize_route")]
    pub download_route: DownloadRoute,
    #[serde(default, deserialize_with = "deserialize_mirror")]
    pub mirror: MirrorProxy,
    #[serde(default)]
    pub star_reminder: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_checked_at: Option<u64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_opt_string"
    )]
    pub last_checked_source: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_opt_string"
    )]
    pub last_seen_version: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_opt_string"
    )]
    pub last_star_prompt_date: Option<String>,
}

impl Default for UpdateSettings {
    fn default() -> Self {
        Self {
            auto_check: true,
            notify_new_version: true,
            show_release_notes: true,
            channel: UpdateChannel::Stable,
            download_route: DownloadRoute::Auto,
            mirror: MirrorProxy::GhProxy,
            star_reminder: false,
            last_checked_at: None,
            last_checked_source: None,
            last_seen_version: None,
            last_star_prompt_date: None,
        }
    }
}

/// Parsed semantic version supporting tags like `linux-v0.0.3` and `v0.1.0-beta.2`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseVersion {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Option<String>,
}

impl ReleaseVersion {
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        let without_prefix = trimmed
            .strip_prefix("linux-v")
            .or_else(|| trimmed.strip_prefix("linux-"))
            .or_else(|| trimmed.strip_prefix('v'))
            .or_else(|| trimmed.strip_prefix('V'))
            .unwrap_or(trimmed);
        let (core, pre) = match without_prefix.split_once('-') {
            Some((c, p)) => (c, (!p.is_empty()).then(|| p.to_owned())),
            None => (without_prefix, None),
        };
        let mut parts = core.split('.');
        let major = parts.next()?.parse::<u64>().ok()?;
        let minor = parts.next()?.parse::<u64>().ok()?;
        let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
        if parts.next().is_some() {
            return None;
        }
        Some(Self {
            major,
            minor,
            patch,
            pre,
        })
    }

    pub fn display_str(&self) -> String {
        match &self.pre {
            Some(p) => format!("{}.{}.{}-{p}", self.major, self.minor, self.patch),
            None => format!("{}.{}.{}", self.major, self.minor, self.patch),
        }
    }
}

impl Ord for ReleaseVersion {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (&self.pre, &other.pre) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) => compare_prerelease(a, b),
            })
    }
}

impl PartialOrd for ReleaseVersion {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn compare_prerelease(a: &str, b: &str) -> Ordering {
    let mut ai = a.split('.');
    let mut bi = b.split('.');
    loop {
        match (ai.next(), bi.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) => {
                let ord = match (x.parse::<u64>(), y.parse::<u64>()) {
                    (Ok(nx), Ok(ny)) => nx.cmp(&ny),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    (Err(_), Err(_)) => x.cmp(y),
                };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseAsset {
    pub name: String,
    pub download_url: String,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub tag: String,
    pub version: String,
    pub published_date: String,
    pub html_url: String,
    pub body: String,
    pub prerelease: bool,
    pub asset: Option<ReleaseAsset>,
    pub checksums_url: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateCheckOutcome {
    UpToDate {
        checked_at: u64,
        source: String,
        current_release: Option<ReleaseInfo>,
    },
    Available {
        checked_at: u64,
        source: String,
        release: ReleaseInfo,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseNoteCard {
    pub title: String,
    pub body: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseNoteCommit {
    pub subject: String,
    pub hash: String,
    pub url: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseNotesDocument {
    pub version: String,
    pub date: String,
    pub summary: String,
    pub features: Vec<ReleaseNoteCard>,
    pub fixes: Vec<ReleaseNoteCard>,
    pub commits: Vec<ReleaseNoteCommit>,
    pub html_url: String,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default, deserialize_with = "deserialize_release_body")]
    body: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    published_at: String,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

fn deserialize_release_body<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Option::<String>::deserialize(deserializer)?.unwrap_or_default())
}

fn parse_version_release(json: &str, version: &str) -> Result<ReleaseInfo, String> {
    let release: GhRelease =
        serde_json::from_str(json).map_err(|e| format!("Invalid GitHub release: {e}"))?;
    let tag = format!("linux-v{version}");
    if release.draft || release.tag_name != tag {
        return Err("GitHub release does not match the requested version".into());
    }
    let (asset, checksums_url) = select_best_asset(&release.assets);
    let url_prefix = format!("{GITHUB_RELEASES_URL}/tag/");
    Ok(ReleaseInfo {
        tag: tag.clone(),
        version: version.to_owned(),
        published_date: release
            .published_at
            .split('T')
            .next()
            .unwrap_or("")
            .to_owned(),
        html_url: if release.html_url.starts_with(&url_prefix) {
            release.html_url
        } else {
            format!("{url_prefix}{tag}")
        },
        body: release.body,
        prerelease: release.prerelease,
        asset,
        checksums_url,
    })
}

fn release_compare_range(body: &str, tag: &str) -> Option<(String, String)> {
    // GitHub sometimes publishes only a Full Changelog link when there are no PRs.
    let mut lines = body.lines().map(str::trim).filter(|line| !line.is_empty());
    let line = lines.next()?;
    if lines.next().is_some() || !line.contains("Full Changelog") {
        return None;
    }
    let url = line.split_whitespace().last()?;
    let range = url.strip_prefix(&format!("{GITHUB_REPO_URL}/compare/"))?;
    let (base, head) = range.split_once("...")?;
    let valid_tag = |value: &str| {
        value.starts_with("linux-v")
            && value
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b".-_".contains(&c))
            && ReleaseVersion::parse(value).is_some()
    };
    (head == tag && valid_tag(base) && valid_tag(head)).then(|| (base.to_owned(), head.to_owned()))
}

#[derive(Deserialize)]
struct ComparedCommit {
    commit: ComparedCommitInfo,
}

#[derive(Deserialize)]
struct ComparedCommitInfo {
    message: String,
}

#[derive(Deserialize)]
struct ReleaseComparison {
    total_commits: usize,
    commits: Vec<ComparedCommit>,
}

fn format_compared_commits(commits: &[ComparedCommit]) -> String {
    let mut features = Vec::new();
    let mut fixes = Vec::new();
    let mut changes = Vec::new();
    for commit in commits {
        let Some(subject) = commit
            .commit
            .message
            .lines()
            .next()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let kind = subject.split(['(', ':', '!']).next().unwrap_or("");
        match kind {
            "feat" => features.push(subject),
            "fix" | "perf" => fixes.push(subject),
            _ => changes.push(subject),
        }
    }
    let mut sections = Vec::new();
    for (heading, entries) in [
        ("Features", features),
        ("Fixes", fixes),
        ("Changes", changes),
    ] {
        if !entries.is_empty() {
            let lines = entries
                .into_iter()
                .map(|s| format!("- {s}"))
                .collect::<Vec<_>>();
            sections.push(format!("## {heading}\n{}", lines.join("\n")));
        }
    }
    sections.join("\n\n")
}

fn enrich_link_only_release(release: &mut ReleaseInfo, route: DownloadRoute, mirror: MirrorProxy) {
    let Some((base, head)) = release_compare_range(&release.body, &release.tag) else {
        return;
    };
    let mut commits = Vec::new();
    // Keep the original release link if the comparison cannot be fetched in full.
    for page in 1..=10 {
        let url = format!(
            "https://api.github.com/repos/davinyue/argus-linux/compare/{base}...{head}?per_page=100&page={page}"
        );
        let comparison = candidate_download_urls(&url, route, mirror)
            .into_iter()
            .find_map(|(_, url)| {
                http_get_text(&url, 12)
                    .ok()
                    .and_then(|body| serde_json::from_str::<ReleaseComparison>(&body).ok())
            });
        let Some(comparison) = comparison else { return };
        let total = comparison.total_commits;
        if total > 1000 || comparison.commits.is_empty() {
            return;
        }
        commits.extend(comparison.commits);
        if commits.len() >= total {
            let notes = format_compared_commits(&commits);
            if !notes.is_empty() {
                release.body = notes;
            }
            return;
        }
    }
}

/// Fetch the installed version's release notes from GitHub using the configured route.
pub fn fetch_version_release(
    version: &str,
    route: DownloadRoute,
    mirror: MirrorProxy,
) -> Result<ReleaseInfo, String> {
    let version = ReleaseVersion::parse(version)
        .ok_or_else(|| "Invalid release version".to_owned())?
        .display_str();
    let url =
        format!("https://api.github.com/repos/davinyue/argus-linux/releases/tags/linux-v{version}");
    let mut last_error = String::from("Unable to reach GitHub Releases");
    for (source, url) in candidate_download_urls(&url, route, mirror) {
        match http_get_text(&url, 12).and_then(|body| parse_version_release(&body, &version)) {
            Ok(mut release) => {
                enrich_link_only_release(&mut release, route, mirror);
                return Ok(release);
            }
            Err(error) => {
                // A GitHub 404 means this version has no published release.
                if source == "GitHub" && error.contains("404") {
                    return Err(error);
                }
                last_error = error;
            }
        }
    }
    Err(last_error)
}

fn current_deb_arch() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "amd64"
    }
}

fn current_tar_arch() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x86_64"
    }
}

fn is_trusted_github_asset_url(url: &str) -> bool {
    url.starts_with("https://github.com/davinyue/argus-linux/")
        || url.starts_with("https://objects.githubusercontent.com/")
}

fn select_best_asset(assets: &[GhAsset]) -> (Option<ReleaseAsset>, Option<String>) {
    let checksums_url = assets
        .iter()
        .find(|a| {
            a.name.eq_ignore_ascii_case("SHA256SUMS")
                && is_trusted_github_asset_url(&a.browser_download_url)
        })
        .map(|a| a.browser_download_url.clone());

    let deb_arch = current_deb_arch();
    let tar_arch = current_tar_arch();
    let prefer_deb = Path::new("/usr/bin/dpkg").exists();

    let pick_deb = || {
        assets.iter().find(|a| {
            let lower = a.name.to_ascii_lowercase();
            lower.ends_with(".deb")
                && lower.contains(deb_arch)
                && is_trusted_github_asset_url(&a.browser_download_url)
        })
    };
    let pick_tar = || {
        assets.iter().find(|a| {
            let lower = a.name.to_ascii_lowercase();
            lower.ends_with(".tar.gz")
                && (lower.contains(tar_arch) || lower.contains(deb_arch))
                && is_trusted_github_asset_url(&a.browser_download_url)
        })
    };

    let chosen = if prefer_deb {
        pick_deb().or_else(pick_tar)
    } else {
        pick_tar().or_else(pick_deb)
    };
    let asset = chosen.map(|a| ReleaseAsset {
        name: a.name.clone(),
        download_url: a.browser_download_url.clone(),
        size: a.size,
    });
    (asset, checksums_url)
}

fn http_get_text(url: &str, timeout_secs: u64) -> Result<String, String> {
    if !url.starts_with("https://") {
        return Err("Only HTTPS URLs are allowed".into());
    }
    let timeout = timeout_secs.to_string();
    let curl = Command::new("curl")
        .args([
            "--proto",
            "=https",
            "--tlsv1.2",
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--max-time",
            &timeout,
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            concat!("User-Agent: argus-linux/", env!("CARGO_PKG_VERSION")),
            url,
        ])
        .stdin(Stdio::null())
        .output();
    match curl {
        Ok(out) if out.status.success() => {
            return String::from_utf8(out.stdout).map_err(|e| format!("Invalid UTF-8: {e}"));
        }
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            return Err(if err.is_empty() {
                format!("curl exited with {}", out.status)
            } else {
                err
            });
        }
        Err(_) => {}
    }

    let wget = Command::new("wget")
        .args([
            "--https-only",
            "--secure-protocol=TLSv1_2",
            "-qO-",
            "--timeout",
            &timeout,
            "--header=Accept: application/vnd.github+json",
            url,
        ])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Neither curl nor wget is available: {e}"))?;
    if wget.status.success() {
        String::from_utf8(wget.stdout).map_err(|e| format!("Invalid UTF-8: {e}"))
    } else {
        let err = String::from_utf8_lossy(&wget.stderr).trim().to_owned();
        Err(if err.is_empty() {
            format!("wget exited with {}", wget.status)
        } else {
            err
        })
    }
}

fn http_download_file(url: &str, dest: &Path, timeout_secs: u64) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err("Only HTTPS URLs are allowed".into());
    }
    let timeout = timeout_secs.to_string();
    let curl = Command::new("curl")
        .args([
            "--proto",
            "=https",
            "--tlsv1.2",
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--max-time",
            &timeout,
            "-H",
            concat!("User-Agent: argus-linux/", env!("CARGO_PKG_VERSION")),
            "-o",
        ])
        .arg(dest)
        .arg(url)
        .stdin(Stdio::null())
        .output();
    match curl {
        Ok(out) if out.status.success() => return Ok(()),
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            return Err(if err.is_empty() {
                format!("curl exited with {}", out.status)
            } else {
                err
            });
        }
        Err(_) => {}
    }

    let wget = Command::new("wget")
        .args([
            "--https-only",
            "--secure-protocol=TLSv1_2",
            "-q",
            "--timeout",
            &timeout,
            "-O",
        ])
        .arg(dest)
        .arg(url)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Neither curl nor wget is available: {e}"))?;
    if wget.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&wget.stderr).trim().to_owned();
        Err(if err.is_empty() {
            format!("wget exited with {}", wget.status)
        } else {
            err
        })
    }
}

/// Builds candidate `(source_label, effective_url)` list according to download route & mirror.
pub fn candidate_download_urls(
    raw_url: &str,
    route: DownloadRoute,
    mirror: MirrorProxy,
) -> Vec<(String, String)> {
    let mut out = Vec::new();
    match route {
        DownloadRoute::Direct => {
            out.push(("GitHub".into(), raw_url.to_owned()));
        }
        DownloadRoute::Auto => {
            out.push(("GitHub".into(), raw_url.to_owned()));
            for proxy in mirror.ordered_fallbacks() {
                out.push((proxy.host().to_owned(), proxy.wrap_url(raw_url)));
            }
        }
        DownloadRoute::ProxyFirst => {
            for proxy in mirror.ordered_fallbacks() {
                out.push((proxy.host().to_owned(), proxy.wrap_url(raw_url)));
            }
            out.push(("GitHub".into(), raw_url.to_owned()));
        }
    }
    out
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub fn today_local_date() -> String {
    crate::history::local_time(crate::history::now(), c"%Y-%m-%d")
}

pub fn format_check_time(unix_secs: u64) -> String {
    crate::history::format_earliest_time(unix_secs.saturating_mul(1000))
}

fn select_release_from_json(
    json_text: &str,
    current_version: &str,
    channel: UpdateChannel,
) -> Result<(Option<ReleaseInfo>, Option<ReleaseInfo>), String> {
    let releases: Vec<GhRelease> = serde_json::from_str(json_text)
        .map_err(|e| format!("Failed to parse releases JSON: {e}"))?;
    let current = ReleaseVersion::parse(current_version)
        .ok_or_else(|| format!("Invalid current version: {current_version}"))?;

    let mut best_newer: Option<(ReleaseVersion, ReleaseInfo)> = None;
    let mut current_match: Option<ReleaseInfo> = None;

    for rel in releases {
        if rel.draft {
            continue;
        }
        let Some(ver) = ReleaseVersion::parse(&rel.tag_name) else {
            continue;
        };
        let is_pre = rel.prerelease || ver.pre.is_some();
        let published_date = rel.published_at.split('T').next().unwrap_or("").to_owned();
        let (asset, checksums_url) = select_best_asset(&rel.assets);
        let html_url = if rel.html_url.starts_with(GITHUB_REPO_URL) {
            rel.html_url
        } else {
            format!("{GITHUB_RELEASES_URL}/tag/{}", rel.tag_name)
        };
        let info = ReleaseInfo {
            tag: rel.tag_name,
            version: ver.display_str(),
            published_date,
            html_url,
            body: rel.body,
            prerelease: is_pre,
            asset,
            checksums_url,
        };
        if ver == current && current_match.is_none() {
            current_match = Some(info.clone());
        }
        if channel == UpdateChannel::Stable && is_pre {
            continue;
        }
        if ver > current
            && best_newer
                .as_ref()
                .is_none_or(|(best_ver, _)| ver > *best_ver)
        {
            best_newer = Some((ver, info));
        }
    }
    Ok((best_newer.map(|(_, info)| info), current_match))
}

/// Checks GitHub Releases for updates matching the selected channel and route.
pub fn check_for_updates(
    current_version: &str,
    channel: UpdateChannel,
    route: DownloadRoute,
    mirror: MirrorProxy,
) -> Result<UpdateCheckOutcome, String> {
    let attempts = match route {
        DownloadRoute::Direct => vec![("GitHub".to_owned(), GITHUB_API_RELEASES_URL.to_owned())],
        DownloadRoute::Auto => {
            let mut list = vec![("GitHub".to_owned(), GITHUB_API_RELEASES_URL.to_owned())];
            for p in mirror.ordered_fallbacks() {
                list.push((p.host().to_owned(), p.wrap_url(GITHUB_API_RELEASES_URL)));
            }
            list
        }
        DownloadRoute::ProxyFirst => {
            let mut list: Vec<(String, String)> = mirror
                .ordered_fallbacks()
                .into_iter()
                .map(|p| (p.host().to_owned(), p.wrap_url(GITHUB_API_RELEASES_URL)))
                .collect();
            list.push(("GitHub".to_owned(), GITHUB_API_RELEASES_URL.to_owned()));
            list
        }
    };

    let mut last_err = String::from("Unable to reach GitHub Releases");
    for (source, url) in attempts {
        match http_get_text(&url, 12) {
            Ok(body) => {
                let (mut newer, current_release) =
                    select_release_from_json(&body, current_version, channel)?;
                if let Some(release) = &mut newer {
                    enrich_link_only_release(release, route, mirror);
                }
                let checked_at = now_unix_secs();
                return Ok(match newer {
                    Some(release) => UpdateCheckOutcome::Available {
                        checked_at,
                        source,
                        release,
                    },
                    None => UpdateCheckOutcome::UpToDate {
                        checked_at,
                        source,
                        current_release,
                    },
                });
            }
            Err(err) => {
                last_err = err;
            }
        }
    }
    Err(last_err)
}

pub fn updates_cache_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    Some(base.join("argus-linux").join("updates"))
}

/// Parses a `SHA256SUMS` file into `filename -> lowercase hex digest`.
pub fn parse_sha256sums(content: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(hash) = parts.next() else { continue };
        let Some(raw_name) = parts.next() else {
            continue;
        };
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let name = raw_name
            .trim_start_matches('*')
            .rsplit('/')
            .next()
            .unwrap_or(raw_name);
        if !name.is_empty() {
            map.insert(name.to_owned(), hash.to_ascii_lowercase());
        }
    }
    map
}

/// Pure-Rust SHA-256 implementation (FIPS 180-4) for verifying release downloads without external tools.
#[cfg(test)]
pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finalize()
}

pub fn sha256_file_hex(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|e| format!("Failed to read downloaded file: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("Failed to hash downloaded file: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    Ok(hex)
}

struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_bits: u64,
}

impl Sha256 {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            buf: [0; 64],
            buf_len: 0,
            total_bits: 0,
        }
    }

    fn compress(state: &mut [u32; 8], block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(Self::K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        let delta = [a, b, c, d, e, f, g, h];
        for i in 0..8 {
            state[i] = state[i].wrapping_add(delta[i]);
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_bits = self.total_bits.wrapping_add((data.len() as u64) * 8);
        if self.buf_len > 0 {
            let need = 64 - self.buf_len;
            let take = need.min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                Self::compress(&mut self.state, &block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            Self::compress(&mut self.state, &block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn finalize(mut self) -> [u8; 32] {
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            self.buf[self.buf_len..].fill(0);
            let block = self.buf;
            Self::compress(&mut self.state, &block);
            self.buf = [0; 64];
            self.buf_len = 0;
        }
        self.buf[self.buf_len..56].fill(0);
        self.buf[56..64].copy_from_slice(&self.total_bits.to_be_bytes());
        let block = self.buf;
        Self::compress(&mut self.state, &block);
        let mut out = [0u8; 32];
        for (i, word) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }
}

/// Downloads the release asset and verifies its SHA-256 digest against `SHA256SUMS` when available.
pub fn download_and_verify_release(
    release: &ReleaseInfo,
    route: DownloadRoute,
    mirror: MirrorProxy,
) -> Result<(PathBuf, bool), String> {
    let asset = release
        .asset
        .as_ref()
        .ok_or_else(|| "No compatible Linux package asset in this release".to_owned())?;
    let safe_name = Path::new(&asset.name)
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty() && !s.contains(".."))
        .ok_or_else(|| "Invalid asset filename".to_owned())?;
    let cache_dir = updates_cache_dir().ok_or_else(|| "No cache directory available".to_owned())?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&cache_dir)
        .map_err(|e| format!("Failed to create updates cache directory: {e}"))?;

    let dest = cache_dir.join(safe_name);
    let tmp = cache_dir.join(format!(".{safe_name}.{}.part", std::process::id()));

    let mut downloaded = false;
    let mut last_err = String::from("Download failed");
    for (_, url) in candidate_download_urls(&asset.download_url, route, mirror) {
        if let Err(err) = http_download_file(&url, &tmp, 120) {
            let _ = fs::remove_file(&tmp);
            last_err = err;
        } else {
            downloaded = true;
            break;
        }
    }
    if !downloaded {
        return Err(last_err);
    }

    let mut verified = false;
    if let Some(sums_url) = &release.checksums_url {
        // Prefer direct GitHub first for SHA256SUMS so a third-party mirror cannot forge both
        // the package and its checksum file when GitHub is reachable.
        let sums_route = match route {
            DownloadRoute::ProxyFirst => DownloadRoute::Auto,
            other => other,
        };
        let mut sums_text = None;
        for (_, url) in candidate_download_urls(sums_url, sums_route, mirror) {
            if let Ok(text) = http_get_text(&url, 15) {
                sums_text = Some(text);
                break;
            }
        }
        let sums = sums_text.ok_or_else(|| {
            let _ = fs::remove_file(&tmp);
            "Failed to download SHA256SUMS for verification".to_owned()
        })?;
        let map = parse_sha256sums(&sums);
        let expected = map.get(safe_name).ok_or_else(|| {
            let _ = fs::remove_file(&tmp);
            format!("SHA256SUMS does not contain an entry for {safe_name}")
        })?;
        let actual = sha256_file_hex(&tmp)?;
        if actual != *expected {
            let _ = fs::remove_file(&tmp);
            return Err("SHA-256 verification mismatch".into());
        }
        verified = true;
    }

    fs::rename(&tmp, &dest).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("Failed to finalize download: {e}")
    })?;
    Ok((dest, verified))
}

/// Sends a standard FreeDesktop desktop notification via `org.freedesktop.Notifications`.
pub fn send_desktop_notification(summary: &str, body: &str) {
    let summary = summary.to_owned();
    let body = body.to_owned();
    std::thread::spawn(move || {
        let _ = zbus::block_on(async move {
            let conn = crate::taskmgr_shortcut::connect_session_bus().await?;
            let hints: HashMap<&str, zbus::zvariant::Value<'_>> = HashMap::new();
            let actions: Vec<&str> = Vec::new();
            let _ = conn
                .call_method(
                    Some("org.freedesktop.Notifications"),
                    "/org/freedesktop/Notifications",
                    Some("org.freedesktop.Notifications"),
                    "Notify",
                    &(
                        "Argus",
                        0u32,
                        "dev.argus.taskmanager",
                        summary.as_str(),
                        body.as_str(),
                        actions,
                        hints,
                        6000i32,
                    ),
                )
                .await;
            Ok::<(), String>(())
        });
    });
}

/// Opens a URL in the user's default browser (`xdg-open`).
pub fn open_external_url(url: &str) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err("Only HTTPS URLs are allowed".into());
    }
    Command::new("xdg-open")
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Failed to open browser: {e}"))?;
    Ok(())
}

/// Parses GitHub release Markdown into structured summary, feature cards, and fix items.
pub fn parse_release_notes_markdown(
    version: &str,
    date: &str,
    markdown: &str,
    html_url: &str,
) -> ReleaseNotesDocument {
    enum Section {
        Summary,
        Features,
        Fixes,
        Changes,
        Commits,
    }
    let mut section = Section::Summary;
    let mut summary_lines = Vec::new();
    let mut features = Vec::new();
    let mut fixes = Vec::new();
    let mut commits = Vec::new();
    let mut in_comment = false;
    let mut in_managed_commits = false;

    for raw_line in markdown.lines() {
        match raw_line.trim() {
            "<!-- argus-commits:start -->" => {
                in_managed_commits = true;
                section = Section::Commits;
                continue;
            }
            "<!-- argus-commits:end -->" => {
                in_managed_commits = false;
                section = Section::Summary;
                continue;
            }
            _ => {}
        }
        let visible = strip_markdown_comments(raw_line, &mut in_comment);
        let line = visible.trim();
        if line.is_empty() {
            continue;
        }
        let plain_line = strip_basic_markdown(line);
        if plain_line
            .to_ascii_lowercase()
            .starts_with("full changelog:")
        {
            continue;
        }
        if let Some(heading) = line.strip_prefix("##") {
            let h = heading.trim_start_matches('#').trim().to_ascii_lowercase();
            if in_managed_commits {
                section = Section::Commits;
            } else if h.contains("fix")
                || h.contains("修复")
                || h.contains("bug")
                || h.contains("优化")
                || h.contains("improv")
                || h.contains("perf")
            {
                section = Section::Fixes;
            } else if h.contains("feat")
                || h.contains("新功能")
                || h.contains("added")
                || h.contains("highlight")
                || h.contains("new")
            {
                section = Section::Features;
            } else if h == "提交记录" || h == "变更记录" || h == "commits" || h == "commit history"
            {
                section = Section::Commits;
            } else if h == "changes" || h == "变更" {
                section = Section::Changes;
            } else {
                section = Section::Summary;
            }
            continue;
        }

        if let Some(item) = line
            .strip_prefix("- ")
            .or_else(|| line.strip_prefix("* "))
            .map(str::trim)
        {
            let card = split_markdown_item(item);
            match section {
                Section::Features => features.push(card),
                Section::Fixes => fixes.push(card),
                Section::Changes => summary_lines.push(format!("• {item}")),
                Section::Commits => commits.push(parse_release_commit(item)),
                Section::Summary => features.push(card),
            }
            continue;
        }

        let text = strip_basic_markdown(line);
        match section {
            Section::Summary => summary_lines.push(text),
            Section::Features => features.push(ReleaseNoteCard {
                title: String::new(),
                body: text,
            }),
            Section::Fixes => fixes.push(ReleaseNoteCard {
                title: String::new(),
                body: text,
            }),
            Section::Changes => summary_lines.push(text),
            Section::Commits => commits.push(parse_release_commit(line)),
        }
    }

    ReleaseNotesDocument {
        version: version.to_owned(),
        date: date.to_owned(),
        summary: summary_lines.join("\n"),
        features,
        fixes,
        commits,
        html_url: html_url.to_owned(),
    }
}

fn strip_markdown_comments(line: &str, in_comment: &mut bool) -> String {
    let mut rest = line;
    let mut visible = String::new();
    loop {
        if *in_comment {
            let Some(end) = rest.find("-->") else { break };
            rest = &rest[end + 3..];
            *in_comment = false;
        } else if let Some(start) = rest.find("<!--") {
            visible.push_str(&rest[..start]);
            rest = &rest[start + 4..];
            *in_comment = true;
        } else {
            visible.push_str(rest);
            break;
        }
    }
    visible
}

fn parse_release_commit(item: &str) -> ReleaseNoteCommit {
    let mut subject = item.trim();
    let mut hash = String::new();
    let mut url = None;
    if let Some(start) = subject.rfind(" ([")
        && let Some((label, tail)) = subject[start + 3..].split_once("](")
        && let Some(link) = tail.strip_suffix("))")
        && let Some(full_hash) = link.strip_prefix(&format!("{GITHUB_REPO_URL}/commit/"))
        && (7..=40).contains(&full_hash.len())
        && full_hash.bytes().all(|c| c.is_ascii_hexdigit())
        && full_hash.starts_with(label)
        && label.len() >= 7
    {
        subject = &subject[..start];
        hash = label.to_owned();
        url = Some(link.to_owned());
    }
    ReleaseNoteCommit {
        subject: strip_basic_markdown(subject),
        hash,
        url,
    }
}

fn strip_basic_markdown(s: &str) -> String {
    let mut text = s.replace("**", "").replace('`', "");
    let mut cursor = 0;
    while let Some(relative) = text[cursor..].find("](") {
        let close = cursor + relative;
        let Some(start) = text[..close].rfind('[') else {
            break;
        };
        let Some(end) = text[close + 2..].find(')') else {
            break;
        };
        let end = close + 2 + end;
        let label = text[start + 1..close].to_owned();
        text.replace_range(start..=end, &label);
        cursor = start + label.len();
    }
    text
}

fn split_markdown_item(item: &str) -> ReleaseNoteCard {
    if let Some(rest) = item.strip_prefix("**")
        && let Some((title, body)) = rest.split_once("**")
    {
        let cleaned_body = body.trim().trim_start_matches([':', '：', '-', '—']).trim();
        return ReleaseNoteCard {
            title: title.trim().to_owned(),
            body: strip_basic_markdown(cleaned_body),
        };
    }
    if let Some((title, body)) = item.split_once("：").or_else(|| item.split_once(": ")) {
        return ReleaseNoteCard {
            title: strip_basic_markdown(title.trim()),
            body: strip_basic_markdown(body.trim()),
        };
    }
    ReleaseNoteCard {
        title: String::new(),
        body: strip_basic_markdown(item),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_version_parses_and_orders_semver_tags() {
        let v1 = ReleaseVersion::parse("linux-v0.0.3").unwrap();
        let v2 = ReleaseVersion::parse("v0.0.4-beta.1").unwrap();
        let v3 = ReleaseVersion::parse("linux-v0.0.4-beta.2").unwrap();
        let v4 = ReleaseVersion::parse("linux-v0.0.4").unwrap();
        assert!(v1 < v2);
        assert!(v2 < v3);
        assert!(v3 < v4);
        assert_eq!(v1.display_str(), "0.0.3");
        assert_eq!(v2.display_str(), "0.0.4-beta.1");
        assert!(ReleaseVersion::parse("not-a-version").is_none());
    }

    #[test]
    fn version_release_uses_only_matching_published_github_content() {
        let json = r###"{"tag_name":"linux-v0.0.5","body":"## 修复\n- 修复拖动","published_at":"2026-12-30T10:00:00Z","html_url":"https://untrusted.example/release"}"###;
        let release = parse_version_release(json, "0.0.5").unwrap();
        assert_eq!(release.body, "## 修复\n- 修复拖动");
        assert_eq!(release.published_date, "2026-12-30");
        assert_eq!(
            release.html_url,
            format!("{GITHUB_RELEASES_URL}/tag/linux-v0.0.5")
        );
        assert!(parse_version_release(json, "0.0.4").is_err());
        assert!(
            parse_version_release(r#"{"tag_name":"linux-v0.0.5","draft":true}"#, "0.0.5").is_err()
        );
        assert!(
            parse_version_release(r#"{"tag_name":"linux-v0.0.5","body":null}"#, "0.0.5")
                .unwrap()
                .body
                .is_empty()
        );
    }

    #[test]
    fn link_only_release_can_use_github_comparison_commits() {
        let body =
            format!("**Full Changelog**: {GITHUB_REPO_URL}/compare/linux-v0.0.3...linux-v0.0.4");
        assert_eq!(
            release_compare_range(&body, "linux-v0.0.4"),
            Some(("linux-v0.0.3".into(), "linux-v0.0.4".into()))
        );
        assert!(release_compare_range(&body, "linux-v0.0.5").is_none());
        assert!(
            release_compare_range(&format!("{body}\nDetailed notes"), "linux-v0.0.4").is_none()
        );
        assert!(
            release_compare_range(
                "**Full Changelog**: https://untrusted.example/compare/linux-v0.0.3...linux-v0.0.4",
                "linux-v0.0.4"
            )
            .is_none()
        );

        let comparison: ReleaseComparison = serde_json::from_str(
            r#"{
            "total_commits":3,
            "commits":[
                {"commit":{"message":"feat(ui): add panel\nDetails"}},
                {"commit":{"message":"fix: correct position"}},
                {"commit":{"message":"docs: update guide"}}
            ]
        }"#,
        )
        .unwrap();
        let notes = format_compared_commits(&comparison.commits);
        let doc = parse_release_notes_markdown("0.0.4", "", &notes, GITHUB_RELEASES_URL);
        assert_eq!(doc.features.len(), 1);
        assert_eq!(doc.fixes.len(), 1);
        assert!(doc.summary.contains("docs: update guide"));
    }

    #[test]
    fn published_commit_list_hides_markdown_metadata_and_keeps_links() {
        let sha = "b654559728c09b290fb36116c458a98ce704dcd2";
        let markdown = format!(
            "**Full Changelog**: {GITHUB_REPO_URL}/compare/linux-v0.0.4...linux-v0.0.5\n\n\
             <!-- argus-commits:start -->\n## 提交记录\n\n\
             - ci(release): 汇总提交 ([b654559]({GITHUB_REPO_URL}/commit/{sha}))\n\
             <!-- argus-commits:end -->"
        );
        let doc = parse_release_notes_markdown("0.0.5", "", &markdown, GITHUB_RELEASES_URL);
        assert!(doc.summary.is_empty());
        assert!(doc.features.is_empty());
        assert!(doc.fixes.is_empty());
        assert_eq!(doc.commits.len(), 1);
        assert_eq!(doc.commits[0].subject, "ci(release): 汇总提交");
        assert_eq!(doc.commits[0].hash, "b654559");
        assert_eq!(
            doc.commits[0].url.as_deref(),
            Some(format!("{GITHUB_REPO_URL}/commit/{sha}").as_str())
        );
        let renamed = markdown.replace("## 提交记录", "## 变更记录");
        let renamed_doc = parse_release_notes_markdown("0.0.5", "", &renamed, GITHUB_RELEASES_URL);
        assert_eq!(renamed_doc.commits, doc.commits);
        assert!(renamed_doc.summary.is_empty());

        let untrusted =
            parse_release_commit("fix: example ([abcdef1](https://example.com/commit/abcdef1))");
        assert!(untrusted.url.is_none());
        assert!(!untrusted.subject.contains("https://"));
    }

    #[test]
    fn release_markdown_hides_multiline_comments_and_displays_link_labels() {
        let markdown =
            "<!-- hidden\nmetadata -->\n说明 [文档](https://example.com)\n\n## 修复\n- 修复问题";
        let doc = parse_release_notes_markdown("1.0.0", "", markdown, GITHUB_RELEASES_URL);
        assert_eq!(doc.summary, "说明 文档");
        assert_eq!(doc.fixes.len(), 1);
        assert!(doc.commits.is_empty());
    }

    #[test]
    fn select_release_respects_channel_and_picks_highest() {
        let payload = r#"[
            {"tag_name":"linux-v0.0.5-beta.1","prerelease":true,"draft":false,"published_at":"2026-12-27T10:00:00Z","html_url":"https://untrusted.example/phish","body":"beta notes","assets":[{"name":"argus-linux_0.0.5-beta.1_amd64.deb","browser_download_url":"https://untrusted.example/bad.deb","size":999}]},
            {"tag_name":"linux-v0.0.4","prerelease":false,"draft":false,"published_at":"2026-12-26T10:00:00Z","body":"stable notes","assets":[{"name":"argus-linux_0.0.4_amd64.deb","browser_download_url":"https://github.com/davinyue/argus-linux/releases/download/linux-v0.0.4/argus-linux_0.0.4_amd64.deb","size":1234},{"name":"SHA256SUMS","browser_download_url":"https://github.com/davinyue/argus-linux/releases/download/linux-v0.0.4/SHA256SUMS","size":100}]},
            {"tag_name":"linux-v0.0.3","prerelease":false,"draft":false,"published_at":"2026-12-25T10:00:00Z","body":"current","assets":[]}
        ]"#;

        let (stable_new, cur) =
            select_release_from_json(payload, "0.0.3", UpdateChannel::Stable).unwrap();
        assert_eq!(stable_new.as_ref().unwrap().version, "0.0.4");
        assert_eq!(
            stable_new.as_ref().unwrap().checksums_url.as_deref(),
            Some(
                "https://github.com/davinyue/argus-linux/releases/download/linux-v0.0.4/SHA256SUMS"
            )
        );
        assert_eq!(cur.as_ref().unwrap().version, "0.0.3");

        let (beta_new, _) =
            select_release_from_json(payload, "0.0.3", UpdateChannel::Beta).unwrap();
        let beta = beta_new.unwrap();
        assert_eq!(beta.version, "0.0.5-beta.1");
        // Untrusted asset URL and html_url from tampered mirrors are rejected/sanitized.
        assert!(beta.asset.is_none());
        assert!(beta.html_url.starts_with(GITHUB_RELEASES_URL));

        // Switching from beta 0.0.5-beta.1 back to stable waits until stable > 0.0.5-beta.1.
        let (wait_stable, _) =
            select_release_from_json(payload, "0.0.5-beta.1", UpdateChannel::Stable).unwrap();
        assert!(wait_stable.is_none());
    }

    #[test]
    fn sha256_matches_nist_vectors_and_parses_checksums() {
        let hex = |bytes: [u8; 32]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert_eq!(
            hex(sha256_bytes(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex(sha256_bytes(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            hex(sha256_bytes(
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
            )),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );

        let sums = parse_sha256sums(
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  *dist/argus.deb\ninvalid line\n",
        );
        assert_eq!(
            sums.get("argus.deb").map(String::as_str),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
    }

    #[test]
    fn candidate_urls_follow_route_order_and_markdown_parses() {
        let direct = candidate_download_urls(
            "https://github.com/a/b",
            DownloadRoute::Direct,
            MirrorProxy::GhProxy,
        );
        assert_eq!(direct.len(), 1);
        assert_eq!(direct[0].0, "GitHub");

        let auto = candidate_download_urls(
            "https://github.com/a/b",
            DownloadRoute::Auto,
            MirrorProxy::GhFast,
        );
        assert_eq!(auto[0].0, "GitHub");
        assert_eq!(auto[1].0, "ghfast.top");
        assert_eq!(auto[1].1, "https://ghfast.top/https://github.com/a/b");

        let proxy_first = candidate_download_urls(
            "https://github.com/a/b",
            DownloadRoute::ProxyFirst,
            MirrorProxy::GhProxyNet,
        );
        assert_eq!(proxy_first[0].0, "ghproxy.net");
        assert_eq!(proxy_first.last().unwrap().0, "GitHub");

        let md = "Intro line.\n\n## 新功能\n- **规则引擎**：支持自动调整优先级。\n\n## 修复\n- **内存优化**：降低后台占用。\n";
        let doc = parse_release_notes_markdown("0.0.4", "2026-12-27", md, GITHUB_RELEASES_URL);
        assert_eq!(doc.summary, "Intro line.");
        assert_eq!(doc.features.len(), 1);
        assert_eq!(doc.features[0].title, "规则引擎");
        assert_eq!(doc.fixes.len(), 1);
        assert_eq!(doc.fixes[0].title, "内存优化");
    }
}
