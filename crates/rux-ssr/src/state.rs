//! Reactive shared state (server version - no subscriptions).

use leptos::prelude::*;
use serde::{de::DeserializeOwned, Serialize};

use crate::Store;

pub struct SharedState<T> {
    read: ReadSignal<T>,
    write: WriteSignal<T>,
    store: Store,
    key: &'static str,
}

impl<T: Clone> Clone for SharedState<T> {
    fn clone(&self) -> Self {
        Self {
            read: self.read.clone(),
            write: self.write.clone(),
            store: self.store.clone(),
            key: self.key,
        }
    }
}

impl<T: Clone + Send + Sync + 'static> SharedState<T> {
    pub fn read(&self) -> ReadSignal<T> {
        self.read.clone()
    }

    pub fn get(&self) -> T {
        self.read.get()
    }

    pub fn get_untracked(&self) -> T {
        self.read.get_untracked()
    }
}

impl<T: Clone + Serialize + Send + Sync + 'static> SharedState<T> {
    pub fn set(&self, value: T) {
        self.write.set(value.clone());
        self.store.set(self.key, &value);
    }

    pub fn update(&self, update: impl FnOnce(&mut T)) {
        let mut value = self.get();
        update(&mut value);
        self.set(value);
    }
}

/// Server-side `useState`: initializes the value in the render store and
/// returns local signals. There is nothing to subscribe to during one pass.
pub fn use_shared_state<T>(key: &'static str, init: impl FnOnce() -> T) -> SharedState<T>
where
    T: Clone + Serialize + DeserializeOwned + Send + Sync + 'static,
{
    let store = expect_context::<Store>();

    if !store.has(key) {
        store.set(key, &init());
    }

    let initial: T = store
        .get(key)
        .expect("shared state was just initialized but could not be read");
    let (read, write) = signal(initial);

    SharedState {
        read,
        write,
        store,
        key,
    }
}

pub fn use_store() -> Store {
    expect_context::<Store>()
}
