//! sing-geosite list names for geosite rules.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use anyhow::{Context, bail};
use serde::Deserialize;

use crate::platform::exec::run_checked;

const RULE_SET_BASE: &str = "https://raw.githubusercontent.com/SagerNet/sing-geosite/rule-set";
const INDEX_URL: &str = "https://api.github.com/repos/SagerNet/sing-geosite/git/trees/rule-set";
const INDEX_FILE: &str = "geosite-index.txt";
const INDEX_MAX_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const CURL_FLAGS: [&str; 7] = [
    "-fsSL",
    "--connect-timeout",
    "10",
    "--max-time",
    "30",
    "-H",
    "User-Agent: patchbay",
];

/// A safe sing-geosite list name: lowercase letters, digits, `.`, `_`, `@`,
/// `!` and `-`, starting with a letter or digit.
pub fn is_valid_tag(tag: &str) -> bool {
    tag.len() <= 64
        && tag
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_alphanumeric())
        && tag.bytes().all(|byte| {
            byte.is_ascii_lowercase()
                || byte.is_ascii_digit()
                || matches!(byte, b'.' | b'_' | b'@' | b'!' | b'-')
        })
}

pub fn normalize_tag(input: &str) -> Option<String> {
    let tag = input.trim().to_lowercase();
    is_valid_tag(&tag).then_some(tag)
}

pub fn rule_set_tag(tag: &str) -> String {
    format!("geosite-{tag}")
}

pub fn rule_set_url(tag: &str) -> String {
    format!("{RULE_SET_BASE}/{}.srs", rule_set_tag(tag))
}

/// Whether `tag` is one of the loaded index names. The index is sorted.
pub fn is_known(names: &[String], tag: &str) -> bool {
    names
        .binary_search_by(|name| name.as_str().cmp(tag))
        .is_ok()
}

/// The fields a sing-geosite rule set can match on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleSetKind {
    Domain,
    DomainSuffix,
    DomainKeyword,
    DomainRegex,
    IpCidr,
}

impl RuleSetKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Domain => "exact",
            Self::DomainSuffix => "suffix",
            Self::DomainKeyword => "keyword",
            Self::DomainRegex => "regex",
            Self::IpCidr => "IP",
        }
    }
}

/// One value in a decompiled sing-geosite rule set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleSetValue {
    pub kind: RuleSetKind,
    pub value: String,
}

/// Downloads a geosite rule set and decompiles it into its source values.
pub fn decompile_rule_set(tag: &str, singbox: &Path) -> anyhow::Result<Vec<RuleSetValue>> {
    if !is_valid_tag(tag) {
        bail!("invalid sing-geosite list name");
    }
    let url = rule_set_url(tag);
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let stem = format!("patchbay-{}-{stamp}-{tag}", std::process::id());
    let source = std::env::temp_dir().join(format!("{stem}.srs"));
    let decompiled = std::env::temp_dir().join(format!("{stem}.json"));
    let _cleanup = TempFiles(vec![source.clone(), decompiled.clone()]);

    let source_arg = source.display().to_string();
    let decompiled_arg = decompiled.display().to_string();
    curl(&["-o", &source_arg, &url]).with_context(|| format!("downloading {url}"))?;

    let binary = singbox.display().to_string();
    run_checked(
        &binary,
        &["rule-set", "decompile", &source_arg, "-o", &decompiled_arg],
    )
    .with_context(|| format!("decompiling {url}"))?;

    let text = fs::read_to_string(&decompiled)
        .with_context(|| format!("reading {}", decompiled.display()))?;
    parse_rule_set(&text)
}

fn curl(args: &[&str]) -> anyhow::Result<String> {
    let args = CURL_FLAGS
        .iter()
        .copied()
        .chain(args.iter().copied())
        .collect::<Vec<_>>();
    run_checked("curl", &args)
}

#[derive(Deserialize)]
struct RuleSet {
    #[serde(default)]
    rules: Vec<RuleSetRule>,
}

#[derive(Deserialize)]
struct RuleSetRule {
    #[serde(default)]
    domain: Vec<String>,
    #[serde(default)]
    domain_suffix: Vec<String>,
    #[serde(default)]
    domain_keyword: Vec<String>,
    #[serde(default)]
    domain_regex: Vec<String>,
    #[serde(default)]
    ip_cidr: Vec<String>,
}

fn parse_rule_set(json: &str) -> anyhow::Result<Vec<RuleSetValue>> {
    let root: RuleSet = serde_json::from_str(json).context("parsing the decompiled list")?;
    let mut values = Vec::new();
    for rule in root.rules {
        values.extend(rule.domain.into_iter().map(|value| RuleSetValue {
            kind: RuleSetKind::Domain,
            value,
        }));
        values.extend(rule.domain_suffix.into_iter().map(|value| RuleSetValue {
            kind: RuleSetKind::DomainSuffix,
            value,
        }));
        values.extend(rule.domain_keyword.into_iter().map(|value| RuleSetValue {
            kind: RuleSetKind::DomainKeyword,
            value,
        }));
        values.extend(rule.domain_regex.into_iter().map(|value| RuleSetValue {
            kind: RuleSetKind::DomainRegex,
            value,
        }));
        values.extend(rule.ip_cidr.into_iter().map(|value| RuleSetValue {
            kind: RuleSetKind::IpCidr,
            value,
        }));
    }
    if values.is_empty() {
        bail!("the list has no values");
    }
    Ok(values)
}

struct TempFiles(Vec<PathBuf>);

impl Drop for TempFiles {
    fn drop(&mut self) {
        for path in &self.0 {
            let _ = fs::remove_file(path);
        }
    }
}

#[derive(Deserialize)]
struct Index {
    tree: Vec<IndexEntry>,
    #[serde(default)]
    truncated: bool,
}

#[derive(Deserialize)]
struct IndexEntry {
    path: String,
}

/// Parses the GitHub tree response into sorted list names.
pub fn parse_index(json: &str) -> anyhow::Result<Vec<String>> {
    let index: Index = serde_json::from_str(json).context("parsing the sing-geosite index")?;
    if index.truncated {
        bail!("the sing-geosite index is truncated");
    }
    let names = index.tree.into_iter().filter_map(|entry| {
        entry
            .path
            .strip_prefix("geosite-")
            .and_then(|path| path.strip_suffix(".srs"))
            .map(str::to_string)
    });
    normalize_names(names).context("the sing-geosite index is empty")
}

fn normalize_names(names: impl IntoIterator<Item = String>) -> Option<Vec<String>> {
    let mut names: Vec<String> = names
        .into_iter()
        .filter(|name| is_valid_tag(name))
        .collect();
    names.sort_unstable();
    names.dedup();
    (!names.is_empty()).then_some(names)
}

fn index_file(cache_dir: &Path) -> PathBuf {
    cache_dir.join(INDEX_FILE)
}

pub fn read_cached_index(cache_dir: &Path) -> Option<Vec<String>> {
    let text = fs::read_to_string(index_file(cache_dir)).ok()?;
    normalize_names(text.lines().map(str::trim).map(str::to_string))
}

pub fn index_is_stale(cache_dir: &Path) -> bool {
    let Ok(modified) = fs::metadata(index_file(cache_dir)).and_then(|meta| meta.modified()) else {
        return true;
    };
    SystemTime::now()
        .duration_since(modified)
        .is_ok_and(|age| age > INDEX_MAX_AGE)
}

fn write_cached_index(cache_dir: &Path, names: &[String]) -> anyhow::Result<()> {
    fs::create_dir_all(cache_dir)?;
    let path = index_file(cache_dir);
    let temp = cache_dir.join(format!("{INDEX_FILE}.tmp"));
    let mut text = names.join("\n");
    text.push('\n');
    fs::write(&temp, text)?;
    if let Err(error) = fs::rename(&temp, &path) {
        let _ = fs::remove_file(&temp);
        return Err(error.into());
    }
    Ok(())
}

/// Fetches the index and replaces the cache; on any failure the previous
/// cache is returned instead.
pub fn refresh_index(cache_dir: &Path) -> Option<Vec<String>> {
    refresh_index_with(cache_dir, fetch_index)
}

fn refresh_index_with(
    cache_dir: &Path,
    fetch: impl FnOnce() -> anyhow::Result<String>,
) -> Option<Vec<String>> {
    match fetch().and_then(|json| parse_index(&json)) {
        Ok(names) => {
            if let Err(error) = write_cached_index(cache_dir, &names) {
                eprintln!("patchbay: caching the sing-geosite index: {error:#}");
            }
            Some(names)
        }
        Err(error) => {
            eprintln!("patchbay: refreshing the sing-geosite index: {error:#}");
            read_cached_index(cache_dir)
        }
    }
}

fn fetch_index() -> anyhow::Result<String> {
    curl(&["-H", "Accept: application/vnd.github+json", INDEX_URL])
}

#[cfg(test)]
mod tests {
    use super::*;

    const INDEX: &str = r#"{
        "truncated": false,
        "tree": [
            {"path": "geosite-reddit.srs"},
            {"path": "geosite-google-play@cn.srs"},
            {"path": "geosite-google@!cn.srs"},
            {"path": "README.md"},
            {"path": "geosite-bad name.srs"},
            {"path": "other/geosite-nested.srs"}
        ]
    }"#;

    #[test]
    fn parses_geosite_names() {
        let names = parse_index(INDEX).unwrap();
        assert_eq!(names, ["google-play@cn", "google@!cn", "reddit"]);
        assert!(is_known(&names, "google@!cn"));
        assert!(!is_known(&names, "google"));
    }

    #[test]
    fn rejects_a_truncated_index() {
        let json = r#"{"truncated": true, "tree": [{"path": "geosite-reddit.srs"}]}"#;
        assert!(parse_index(json).is_err());
    }

    #[test]
    fn parses_decompiled_rule_set_values() {
        let json = r#"{
            "version": 1,
            "rules": [
                {"domain_suffix": ["reddit.com", "redd.it"]},
                {"domain": ["exact.example"]},
                {"domain_keyword": ["keyword"]},
                {"domain_regex": ["^regex\\."]},
                {"ip_cidr": ["192.0.2.0/24"]}
            ]
        }"#;
        let values = parse_rule_set(json).unwrap();
        assert_eq!(
            values,
            [
                RuleSetValue {
                    kind: RuleSetKind::DomainSuffix,
                    value: "reddit.com".into(),
                },
                RuleSetValue {
                    kind: RuleSetKind::DomainSuffix,
                    value: "redd.it".into(),
                },
                RuleSetValue {
                    kind: RuleSetKind::Domain,
                    value: "exact.example".into(),
                },
                RuleSetValue {
                    kind: RuleSetKind::DomainKeyword,
                    value: "keyword".into(),
                },
                RuleSetValue {
                    kind: RuleSetKind::DomainRegex,
                    value: "^regex\\.".into(),
                },
                RuleSetValue {
                    kind: RuleSetKind::IpCidr,
                    value: "192.0.2.0/24".into(),
                },
            ]
        );
    }

    #[test]
    fn failed_refresh_keeps_the_cache_and_success_replaces_it() {
        let dir = tempfile::tempdir().unwrap();
        write_cached_index(dir.path(), &["old@!cn".to_string()]).unwrap();

        let kept = refresh_index_with(dir.path(), || anyhow::bail!("offline")).unwrap();
        assert_eq!(kept, ["old@!cn"]);
        assert_eq!(read_cached_index(dir.path()).unwrap(), kept);

        let names = refresh_index_with(dir.path(), || Ok(INDEX.to_string())).unwrap();
        assert_eq!(names, ["google-play@cn", "google@!cn", "reddit"]);
        assert_eq!(read_cached_index(dir.path()).unwrap(), names);
    }
}
