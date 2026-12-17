//! Naming rules shared by the whole shacore ecosystem.
//!
//! A **service name** is used as a DNS label (service discovery, the
//! `SHACORE_SERVICE_<NAME>_URL` variable, Kubernetes object names) and as a
//! directory name, so it follows the strictest of those rules: the DNS
//! label of RFC 1123, restricted to lowercase. One implementation lives
//! here so the CLI, the scaffolder and the runtime clients can never
//! disagree about what a valid name is.

/// Longest allowed service name, in bytes (the DNS label limit).
pub const MAX_SERVICE_NAME_LEN: usize = 63;

/// Whether `name` is a valid service name: lowercase ASCII letters, digits
/// and hyphens; starts with a letter; no trailing hyphen; no two hyphens in
/// a row; at most [`MAX_SERVICE_NAME_LEN`] bytes.
///
/// `const`, so it can be evaluated at compile time (a `static` client with
/// a bad name fails to compile).
pub const fn is_valid_service_name(name: &str) -> bool {
    let b = name.as_bytes();
    if b.is_empty() || b.len() > MAX_SERVICE_NAME_LEN || !b[0].is_ascii_lowercase() {
        return false;
    }
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let ok = c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-';
        if !ok {
            return false;
        }
        if c == b'-' && (i + 1 == b.len() || b[i + 1] == b'-') {
            return false;
        }
        i += 1;
    }
    true
}

/// A valid spelling close to `name`, if there is one: lowercases, turns `_`
/// and spaces into `-`, collapses repeated hyphens and trims them from the
/// ends. `None` when `name` is already valid or nothing sensible results.
pub fn suggest_service_name(name: &str) -> Option<String> {
    if is_valid_service_name(name) {
        return None;
    }
    let mut out = String::new();
    for c in name.chars() {
        let c = match c {
            '_' | ' ' => '-',
            c => c.to_ascii_lowercase(),
        };
        if !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
            return None;
        }
        if c == '-' && out.ends_with('-') {
            continue;
        }
        out.push(c);
    }
    let out = out.trim_matches('-').to_string();
    is_valid_service_name(&out).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_and_invalid_names() {
        for ok in ["billing", "user-events", "a", "a1", "x-1-y"] {
            assert!(is_valid_service_name(ok), "{ok}");
        }
        for bad in [
            "",
            "Billing",
            "1abc",
            "-a",
            "a-",
            "a--b",
            "user_events",
            "a.b",
            "bill ing",
            "ünï",
            &"a".repeat(64),
        ] {
            assert!(!is_valid_service_name(bad), "{bad}");
        }
        assert!(is_valid_service_name(&"a".repeat(63)));
    }

    #[test]
    fn suggestions() {
        assert_eq!(
            suggest_service_name("user_events").as_deref(),
            Some("user-events")
        );
        assert_eq!(suggest_service_name("Billing").as_deref(), Some("billing"));
        assert_eq!(suggest_service_name("a__b").as_deref(), Some("a-b"));
        assert_eq!(suggest_service_name("billing"), None);
        assert_eq!(suggest_service_name("9lives"), None);
        assert_eq!(suggest_service_name("a.b"), None);
    }
}
