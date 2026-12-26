//! Stardew Valley / SMAPI SemVer sürüm ayrıştırma ve karşılaştırma.

use regex::Regex;
use std::cmp::Ordering;
use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedVersion {
    pub core: Vec<u64>,
    pub prerelease: Vec<String>,
}

impl ParsedVersion {
    fn padded_core(&self, len: usize) -> Vec<u64> {
        let mut out = self.core.clone();
        while out.len() < len {
            out.push(0);
        }
        out
    }
}

pub fn parse_version(raw: &str) -> Option<ParsedVersion> {
    static EXACT: OnceLock<Regex> = OnceLock::new();
    static EMBED: OnceLock<Regex> = OnceLock::new();

    let cleaned = raw.trim();
    if cleaned.is_empty() {
        return None;
    }

    let exact_re = EXACT.get_or_init(|| {
        Regex::new(r"^[vV]?(\d+(?:\.\d+)*)(?:-([0-9A-Za-z.-]+))?(?:\+[0-9A-Za-z.-]+)?$").unwrap()
    });
    let embed_re = EMBED.get_or_init(|| {
        Regex::new(r"[vV]?(\d+(?:\.\d+)+)(?:-([0-9A-Za-z.-]+))?").unwrap()
    });

    let caps = exact_re.captures(cleaned).or_else(|| embed_re.captures(cleaned))?;
    let core: Vec<u64> = caps
        .get(1)?
        .as_str()
        .split('.')
        .filter_map(|p| p.parse::<u64>().ok())
        .collect();
    if core.is_empty() {
        return None;
    }

    let prerelease = caps
        .get(2)
        .map(|m| m.as_str().split('.').map(|s| s.to_string()).collect())
        .unwrap_or_default();

    Some(ParsedVersion { core, prerelease })
}

fn cmp_prerelease(a: &[String], b: &[String]) -> Ordering {
    match (a.is_empty(), b.is_empty()) {
        (true, true) => return Ordering::Equal,
        (true, false) => return Ordering::Greater,
        (false, true) => return Ordering::Less,
        (false, false) => {}
    }

    for (pa, pb) in a.iter().zip(b.iter()) {
        if pa == pb {
            continue;
        }
        match (pa.parse::<u64>(), pb.parse::<u64>()) {
            (Ok(na), Ok(nb)) => return na.cmp(&nb),
            (Ok(_), Err(_)) => return Ordering::Less,
            (Err(_), Ok(_)) => return Ordering::Greater,
            (Err(_), Err(_)) => return pa.to_lowercase().cmp(&pb.to_lowercase()),
        }
    }

    a.len().cmp(&b.len())
}

pub fn compare_versions(v1: &str, v2: &str) -> Ordering {
    if let (Some(p1), Some(p2)) = (parse_version(v1), parse_version(v2)) {
        let len = p1.core.len().max(p2.core.len()).max(3);
        let c1 = p1.padded_core(len);
        let c2 = p2.padded_core(len);
        if c1 != c2 {
            return c1.cmp(&c2);
        }
        return cmp_prerelease(&p1.prerelease, &p2.prerelease);
    }

    let s1 = v1.trim().to_lowercase();
    let s2 = v2.trim().to_lowercase();
    s1.trim_start_matches('v').cmp(s2.trim_start_matches('v'))
}

pub fn is_newer_version(remote: &str, local: &str) -> bool {
    if remote.trim().is_empty() {
        return false;
    }
    if local.trim().is_empty() {
        return true;
    }
    compare_versions(remote, local) == Ordering::Greater
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_ordering() {
        assert!(is_newer_version("1.2.4", "1.2.3"));
        assert!(is_newer_version("2.0", "1.9.9"));
        assert!(is_newer_version("1.2.3", "1.2.3-beta.1"));
        assert!(is_newer_version("1.2.3-beta.10", "1.2.3-beta.2"));
        assert!(!is_newer_version("1.2.3", "1.2.3"));
        assert!(!is_newer_version("1.2.2", "1.2.3"));
        assert_eq!(compare_versions("v1.5.0", "1.5"), Ordering::Equal);
    }
}
