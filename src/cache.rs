//! A tiny on-disk cache. Repeat questions answer instantly and cost nothing.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const DEFAULT_TTL_SECS: u64 = 60 * 60 * 24 * 30; // 30 days

/// FNV-1a. Two passes with different offsets give us a 128-bit key without
/// pulling in a hashing crate.
fn fnv1a(bytes: &[u8], offset: u64) -> u64 {
    let mut hash = offset;
    for b in bytes {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

pub fn key(parts: &[&str]) -> String {
    let joined = parts.join("\u{1}");
    let bytes = joined.as_bytes();
    format!(
        "{:016x}{:016x}",
        fnv1a(bytes, 0xcbf2_9ce4_8422_2325),
        fnv1a(bytes, 0x9e37_79b9_7f4a_7c15)
    )
}

pub fn dir() -> Option<PathBuf> {
    if let Ok(custom) = std::env::var("VIM_HINT_CACHE_DIR") {
        if !custom.trim().is_empty() {
            return Some(PathBuf::from(custom));
        }
    }
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    Some(base.join("vim_hint"))
}

fn ttl() -> u64 {
    std::env::var("VIM_HINT_CACHE_TTL")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(DEFAULT_TTL_SECS)
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn get(key: &str) -> Option<String> {
    let path = dir()?.join(format!("{key}.txt"));
    let raw = std::fs::read_to_string(path).ok()?;
    let (stamp, body) = raw.split_once('\n')?;
    let stamp: u64 = stamp.trim().parse().ok()?;
    let ttl = ttl();
    if ttl > 0 && now().saturating_sub(stamp) > ttl {
        return None;
    }
    Some(body.to_string())
}

pub fn put(key: &str, value: &str) {
    if let Some(d) = dir() {
        if std::fs::create_dir_all(&d).is_ok() {
            let _ = std::fs::write(
                d.join(format!("{key}.txt")),
                format!("{}\n{}", now(), value),
            );
        }
    }
}

/// Returns how many entries were removed.
pub fn clear() -> usize {
    let Some(d) = dir() else { return 0 };
    let Ok(entries) = std::fs::read_dir(&d) else {
        return 0;
    };
    let mut n = 0;
    for e in entries.flatten() {
        if e.path().extension().map(|x| x == "txt").unwrap_or(false)
            && std::fs::remove_file(e.path()).is_ok()
        {
            n += 1;
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_is_stable_and_distinct() {
        assert_eq!(key(&["a", "b"]), key(&["a", "b"]));
        assert_ne!(key(&["a", "b"]), key(&["a", "c"]));
        assert_eq!(key(&["a", "b"]).len(), 32);
    }

    #[test]
    fn separator_prevents_field_smearing() {
        // ["ab","c"] and ["a","bc"] must not collide.
        assert_ne!(key(&["ab", "c"]), key(&["a", "bc"]));
    }
}
