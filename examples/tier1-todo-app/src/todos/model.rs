//! The shapes of the data this capability sends and receives.
//!
//! `#[shacore::model]` is one attribute that makes a struct
//!   * readable from JSON  (a request body can become this struct),
//!   * writable as JSON    (this struct can become a response body),
//!   * describable         (it appears in the generated API documentation
//!                          and in the generated TypeScript client).
//! `#[derive(Clone, Debug)]` is ordinary Rust and is written as usual.

/// One todo item, as stored and as returned by the API.
#[shacore::model]
#[derive(Clone, Debug)]
pub struct Todo {
    pub id: u32,
    pub title: String,
    pub done: bool,
    /// When it was created, in seconds since 1970-01-01 (UTC).
    pub created_at_unix: u64,
}

/// Body of `POST /todos`.
#[shacore::model]
#[derive(Debug)]
pub struct NewTodo {
    pub title: String,
}

/// Body of `PATCH /todos/:id`. Every field is optional: send only what changes.
#[shacore::model]
#[derive(Debug)]
pub struct UpdateTodo {
    pub title: Option<String>,
    pub done: Option<bool>,
}

/// Query string of `GET /todos`, e.g. `/todos?done=false`.
#[shacore::model]
#[derive(Debug)]
pub struct ListFilter {
    /// Only return todos whose `done` equals this value.
    pub done: Option<bool>,
}

/// Longest title we accept. A named constant beats a magic number.
pub const MAX_TITLE_CHARS: usize = 200;

/// Check and clean a title. Returns the trimmed title, or a message that is
/// safe to show to the caller. Validating input on the server is mandatory:
/// never trust what a client sends.
pub fn clean_title(raw: &str) -> Result<String, String> {
    let title = raw.trim();
    if title.is_empty() {
        return Err("title must not be empty".into());
    }
    if title.chars().count() > MAX_TITLE_CHARS {
        return Err(format!(
            "title must be at most {MAX_TITLE_CHARS} characters"
        ));
    }
    Ok(title.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_are_trimmed_and_limited() {
        assert_eq!(clean_title("  buy milk ").unwrap(), "buy milk");
        assert!(clean_title("   ").is_err());
        assert!(clean_title(&"x".repeat(MAX_TITLE_CHARS + 1)).is_err());
        assert!(clean_title(&"x".repeat(MAX_TITLE_CHARS)).is_ok());
    }
}
