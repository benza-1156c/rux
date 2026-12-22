//! Reactive bridge between the shared store and Leptos signals.

use std::{cell::RefCell, collections::HashMap};

use leptos::prelude::*;
use serde::{de::DeserializeOwned, Serialize};
use wasm_bindgen::{closure::Closure, JsCast, JsValue};

use crate::Store;

/// A reactive handle to one value in the shared store.
///
/// Reads are local Leptos signals; writes go through the store so every other
/// mounted chunk (including the shell) sees the new value.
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

thread_local! {
    // Keeps subscription callbacks (and their store handles) alive until the
    // owning Leptos scope is cleaned up. `on_cleanup` requires a Send + Sync
    // closure, so it only captures the numeric id and the actual work happens
    // here on the owning thread.
    static SUBSCRIPTIONS: RefCell<HashMap<u32, (Store, Closure<dyn FnMut(JsValue)>)>> =
        RefCell::new(HashMap::new());
}

/// Nuxt-style `useState`: a shared, reactive value keyed by name.
///
/// The first caller initializes the value; every later caller (in this chunk
/// or any other chunk) gets the same value.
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

    let callback = Closure::<dyn FnMut(JsValue)>::new(move |value: JsValue| {
        if let Ok(value) = serde_wasm_bindgen::from_value::<T>(value) {
            write.set(value);
        }
    });

    let id = store.subscribe_raw(key, callback.as_ref().unchecked_ref());
    SUBSCRIPTIONS.with(|subscriptions| {
        subscriptions
            .borrow_mut()
            .insert(id, (store.clone(), callback));
    });

    on_cleanup(move || cleanup_subscription(id));

    SharedState {
        read,
        write,
        store,
        key,
    }
}

fn cleanup_subscription(id: u32) {
    SUBSCRIPTIONS.with(|subscriptions| {
        let entry = subscriptions.borrow_mut().remove(&id);
        if let Some((store, callback)) = entry {
            store.unsubscribe(id);
            drop(callback);
        }
    });
}

/// The store provided to the current app/chunk.
pub fn use_store() -> Store {
    expect_context::<Store>()
}
