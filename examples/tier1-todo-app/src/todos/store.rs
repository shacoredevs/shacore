//! Where todos are kept: a JSON file on disk.
//!
//! This is the "database" of the example. It is deliberately small so you
//! can read all of it. A real service would use PostgreSQL (the
//! `migrations/` folder shows the table) behind the same kind of interface:
//! the routes would not change, only this file.

use super::model::{ListFilter, Todo, UpdateTodo};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Handle to the todo data. Cloning it is cheap: all clones share the same
/// list. (`Arc` = shared ownership, `Mutex` = one writer at a time.)
#[derive(Clone)]
pub struct TodoStore {
    path: PathBuf,
    todos: Arc<Mutex<Vec<Todo>>>,
}

/// What can go wrong in the store. Keeping it separate from HTTP errors
/// means the store knows nothing about web requests.
#[derive(Debug)]
pub enum StoreError {
    NotFound,
    Io(String),
}

impl TodoStore {
    /// Open `<data_dir>/todos.json`. The first time (file missing), copy the
    /// sample data from `<data_dir>/seed/todos.json`.
    pub fn open(data_dir: &str) -> shacore::Result<Self> {
        let dir = PathBuf::from(data_dir);
        let path = dir.join("todos.json");
        if !path.exists() {
            let seed = dir.join("seed").join("todos.json");
            if seed.exists() {
                std::fs::copy(&seed, &path)?;
            } else {
                std::fs::write(&path, "[]")?;
            }
        }
        let todos: Vec<Todo> = shacore::serde_json::from_str(&std::fs::read_to_string(&path)?)?;
        Ok(Self {
            path,
            todos: Arc::new(Mutex::new(todos)),
        })
    }

    /// An empty store in a temporary folder, for tests.
    #[cfg(test)]
    fn temp(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("todo-app-test-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("todos.json");
        std::fs::write(&path, "[]").unwrap();
        Self {
            path,
            todos: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Save the whole list. We write to a temporary file first and then rename
    /// it, so a crash in the middle never leaves a half-written data file.
    fn save(&self, todos: &[Todo]) -> Result<(), StoreError> {
        let tmp = self.path.with_extension("json.tmp");
        let json = shacore::serde_json::to_string_pretty(todos)
            .map_err(|e| StoreError::Io(e.to_string()))?;
        std::fs::write(&tmp, json).map_err(|e| StoreError::Io(e.to_string()))?;
        std::fs::rename(&tmp, &self.path).map_err(|e| StoreError::Io(e.to_string()))
    }

    pub fn list(&self, filter: &ListFilter) -> Vec<Todo> {
        let todos = self.todos.lock().unwrap();
        todos
            .iter()
            .filter(|t| filter.done.map_or(true, |d| t.done == d))
            .cloned()
            .collect()
    }

    pub fn get(&self, id: u32) -> Result<Todo, StoreError> {
        let todos = self.todos.lock().unwrap();
        todos
            .iter()
            .find(|t| t.id == id)
            .cloned()
            .ok_or(StoreError::NotFound)
    }

    pub fn create(&self, title: String) -> Result<Todo, StoreError> {
        let mut todos = self.todos.lock().unwrap();
        let id = todos.iter().map(|t| t.id).max().unwrap_or(0) + 1;
        let created_at_unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let todo = Todo {
            id,
            title,
            done: false,
            created_at_unix,
        };
        todos.push(todo.clone());
        self.save(&todos)?;
        Ok(todo)
    }

    pub fn update(
        &self,
        id: u32,
        change: UpdateTodo,
        new_title: Option<String>,
    ) -> Result<Todo, StoreError> {
        let mut todos = self.todos.lock().unwrap();
        let todo = todos
            .iter_mut()
            .find(|t| t.id == id)
            .ok_or(StoreError::NotFound)?;
        if let Some(title) = new_title {
            todo.title = title;
        }
        if let Some(done) = change.done {
            todo.done = done;
        }
        let updated = todo.clone();
        self.save(&todos)?;
        Ok(updated)
    }

    pub fn delete(&self, id: u32) -> Result<(), StoreError> {
        let mut todos = self.todos.lock().unwrap();
        let before = todos.len();
        todos.retain(|t| t.id != id);
        if todos.len() == before {
            return Err(StoreError::NotFound);
        }
        self.save(&todos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // `#[shacore::test]` is `#[test]` for `async fn`s. These tests are not
    // async, so the ordinary `#[test]` is the right tool here.
    #[test]
    fn create_update_filter_delete_roundtrip() {
        let s = TodoStore::temp("roundtrip");
        let a = s.create("write docs".into()).unwrap();
        let b = s.create("ship it".into()).unwrap();
        assert_eq!((a.id, b.id), (1, 2));

        s.update(
            a.id,
            UpdateTodo {
                title: None,
                done: Some(true),
            },
            None,
        )
        .unwrap();
        assert_eq!(s.list(&ListFilter { done: Some(true) }).len(), 1);
        assert_eq!(s.list(&ListFilter { done: None }).len(), 2);

        s.delete(b.id).unwrap();
        assert!(matches!(s.get(b.id), Err(StoreError::NotFound)));
        assert!(matches!(s.delete(b.id), Err(StoreError::NotFound)));
    }

    #[test]
    fn data_survives_a_restart() {
        let s = TodoStore::temp("restart");
        s.create("remember me".into()).unwrap();
        let reread: Vec<Todo> =
            shacore::serde_json::from_str(&std::fs::read_to_string(&s.path).unwrap()).unwrap();
        assert_eq!(reread[0].title, "remember me");
    }
}
