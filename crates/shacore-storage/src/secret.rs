//! A string that refuses to be printed.

use std::fmt;

/// A credential value (secret key, token, key JSON).
///
/// `Debug` prints `[redacted]` and there is deliberately no `Display`, so
/// putting a config struct in a log line or an error message cannot leak the
/// value. Read it with [`Secret::expose`] at the one place it is actually
/// needed (handing it to the cloud SDK).
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    /// Wrap a value.
    pub fn new(value: impl Into<String>) -> Self {
        Secret(value.into())
    }

    /// The raw value. Never log the result.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// `true` if the value is empty or whitespace.
    #[must_use]
    pub fn is_blank(&self) -> bool {
        self.0.trim().is_empty()
    }

    /// `true` if the value looks like a template placeholder
    /// (`REPLACE_ME`, `changeme`, `<secret>`, ...) rather than a credential.
    #[must_use]
    pub fn looks_like_placeholder(&self) -> bool {
        let v = self.0.trim().to_ascii_lowercase();
        const KNOWN: [&str; 8] = [
            "replace_me",
            "replace-me",
            "changeme",
            "change-me",
            "change_me",
            "placeholder",
            "your-secret-here",
            "todo",
        ];
        KNOWN.contains(&v.as_str())
            || v.contains("replace_me")
            || (v.starts_with('<') && v.ends_with('>'))
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret([redacted])")
    }
}

impl From<String> for Secret {
    fn from(s: String) -> Self {
        Secret(s)
    }
}

impl From<&str> for Secret {
    fn from(s: &str) -> Self {
        Secret(s.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_never_shows_the_value() {
        let s = Secret::new("super-secret-value");
        assert!(!format!("{s:?}").contains("super-secret"));
        assert!(!format!("{:#?}", Some(&s)).contains("super-secret"));
        assert_eq!(s.expose(), "super-secret-value");
    }

    #[test]
    fn placeholders_are_detected_real_looking_values_are_not() {
        for p in [
            "REPLACE_ME",
            " changeme ",
            "<your-key>",
            "xx-REPLACE_ME-xx",
            "TODO",
        ] {
            assert!(Secret::new(p).looks_like_placeholder(), "{p}");
        }
        for ok in [
            "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY",
            "abc123",
            "dummy-secret-for-tests",
        ] {
            assert!(!Secret::new(ok).looks_like_placeholder(), "{ok}");
        }
        assert!(Secret::new("  ").is_blank());
    }
}
