//! Shared store for the server render.
//!
//! Values are plain JSON; there is no browser and no subscription machinery
//! during a single SSR pass.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use serde::{de::DeserializeOwned, Serialize};

#[derive(Clone, Default)]
pub struct Store {
    values: Arc<Mutex<HashMap<String, serde_json::Value>>>,
}

impl Store {
    pub fn has(&self, key: &str) -> bool {
        self.values.lock().unwrap().contains_key(key)
    }

    pub fn get<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        let value = self.values.lock().unwrap().get(key)?.clone();
        serde_json::from_value(value).ok()
    }

    pub fn set<T: Serialize>(&self, key: &str, value: &T) {
        if let Ok(value) = serde_json::to_value(value) {
            self.values.lock().unwrap().insert(key.to_string(), value);
        }
    }

    pub fn keys(&self) -> Vec<String> {
        self.values.lock().unwrap().keys().cloned().collect()
    }

    /// JSON snapshot, e.g. to send initial state to the browser later.
    pub fn snapshot(&self) -> serde_json::Map<String, serde_json::Value> {
        self.values.lock().unwrap().clone().into_iter().collect()
    }
}

/// Owns the store for one render.
#[derive(Clone, Default)]
pub struct StoreRoot {
    store: Store,
}

impl StoreRoot {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn handle(&self) -> Store {
        self.store.clone()
    }
}
