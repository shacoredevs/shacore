//! A tiny JSON-file "database", used by every service.
//!
//! Each service keeps its own collections in its own `data/` folder. On the
//! very first start, `data/seed/<name>.json` (sample data) is copied to
//! `data/<name>.json`. All changes are written back to that file.
//!
//! It exists so the examples run with zero setup. For a real product, replace
//! it with PostgreSQL (`shacore-sqldb`); the `migrations/` folder of each
//! service holds the matching SQL. The routes would not need to change.

use shacore::api::error::ApiError;
use shacore::serde::{de::DeserializeOwned, Serialize};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Something that can be stored: it must say what its id is.
pub trait Record: Clone + Serialize + DeserializeOwned + Send + 'static {
    fn id(&self) -> u32;
}

/// The store failed to save. The detail is for the log only.
#[derive(Debug)]
pub struct StoreError(pub String);

impl From<StoreError> for ApiError {
    fn from(e: StoreError) -> Self {
        shacore::core::log::error!(detail = %e.0, "data store failed");
        ApiError::internal("could not save the data")
    }
}

/// One collection of records (for example all rooms). Cloning is cheap: all
/// clones share the same data.
#[derive(Clone)]
pub struct JsonStore<T: Record> {
    path: PathBuf,
    items: Arc<Mutex<Vec<T>>>,
}

impl<T: Record> JsonStore<T> {
    /// Open `<dir>/<name>.json`, creating it from `<dir>/seed/<name>.json` the
    /// first time.
    pub fn open(dir: &str, name: &str) -> shacore::Result<Self> {
        let dir = PathBuf::from(dir);
        let path = dir.join(format!("{name}.json"));
        if !path.exists() {
            let seed = dir.join("seed").join(format!("{name}.json"));
            if seed.exists() {
                std::fs::copy(&seed, &path)?;
            } else {
                std::fs::write(&path, "[]")?;
            }
        }
        let items: Vec<T> = shacore::serde_json::from_str(&std::fs::read_to_string(&path)?)?;
        Ok(Self {
            path,
            items: Arc::new(Mutex::new(items)),
        })
    }

    /// Every record.
    pub fn all(&self) -> Vec<T> {
        self.items.lock().unwrap().clone()
    }

    /// The record with this id, if any.
    pub fn get(&self, id: u32) -> Option<T> {
        self.items
            .lock()
            .unwrap()
            .iter()
            .find(|r| r.id() == id)
            .cloned()
    }

    /// All records matching a condition.
    pub fn find(&self, matches: impl Fn(&T) -> bool) -> Vec<T> {
        self.items
            .lock()
            .unwrap()
            .iter()
            .filter(|r| matches(r))
            .cloned()
            .collect()
    }

    /// The next unused id, for use inside [`transact`](Self::transact).
    pub fn next_id(items: &[T]) -> u32 {
        items.iter().map(|r| r.id()).max().unwrap_or(0) + 1
    }

    /// Run `change` with exclusive access to the data. If it returns `Ok`, the
    /// result is saved to disk; if it returns `Err`, nothing is saved. Because
    /// the lock is held for the whole call, "check then insert" is safe:
    /// two requests can never both pass the same check.
    pub fn transact<R, E>(&self, change: impl FnOnce(&mut Vec<T>) -> Result<R, E>) -> Result<R, E>
    where
        E: From<StoreError>,
    {
        let mut items = self.items.lock().unwrap();
        // Work on a copy: if `change` fails, or saving fails, the real data is
        // untouched, so memory and disk always agree.
        let mut working = items.clone();
        let out = change(&mut working)?;
        self.save(&working)?;
        *items = working;
        Ok(out)
    }

    /// Write to a temporary file, then rename it over the real one, so a crash
    /// never leaves a half-written file.
    fn save(&self, items: &[T]) -> Result<(), StoreError> {
        let tmp = self.path.with_extension("json.tmp");
        let json =
            shacore::serde_json::to_string_pretty(items).map_err(|e| StoreError(e.to_string()))?;
        std::fs::write(&tmp, json).map_err(|e| StoreError(e.to_string()))?;
        std::fs::rename(&tmp, &self.path).map_err(|e| StoreError(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[shacore::model(no_schema)]
    #[derive(Clone, Debug, PartialEq)]
    struct Item {
        id: u32,
        name: String,
    }
    impl Record for Item {
        fn id(&self) -> u32 {
            self.id
        }
    }

    fn open(tag: &str) -> JsonStore<Item> {
        let dir = std::env::temp_dir().join(format!("hotel-store-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        JsonStore::open(dir.to_str().unwrap(), "items").unwrap()
    }

    #[test]
    fn transact_saves_on_ok_and_discards_on_err() {
        let s = open("tx");
        let id = s
            .transact(|v| -> Result<u32, StoreError> {
                let id = JsonStore::next_id(v);
                v.push(Item {
                    id,
                    name: "a".into(),
                });
                Ok(id)
            })
            .unwrap();
        assert_eq!(s.get(id).unwrap().name, "a");

        let failed: Result<(), StoreError> = s.transact(|v| {
            v.push(Item {
                id: 99,
                name: "ghost".into(),
            });
            Err(StoreError("refused".into()))
        });
        assert!(failed.is_err());
        // A failed change leaves neither the file nor the memory touched.
        assert!(!std::fs::read_to_string(&s.path).unwrap().contains("ghost"));
        assert!(s.get(99).is_none());
    }

    #[test]
    fn data_is_reloaded_from_disk() {
        let s = open("reload");
        s.transact(|v| -> Result<(), StoreError> {
            v.push(Item {
                id: 1,
                name: "kept".into(),
            });
            Ok(())
        })
        .unwrap();
        let again: JsonStore<Item> =
            JsonStore::open(s.path.parent().unwrap().to_str().unwrap(), "items").unwrap();
        assert_eq!(
            again.all(),
            vec![Item {
                id: 1,
                name: "kept".into()
            }]
        );
    }
}
