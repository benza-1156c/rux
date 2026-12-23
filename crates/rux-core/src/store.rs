//! The JS-backed shared store.
//!
//! The shell owns one store object. Every page chunk receives a handle to the
//! same object, so state written in one chunk is visible in all others.

use std::{
    any::Any,
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};

use js_sys::{Array, Function, Object, Reflect};
use serde::{de::DeserializeOwned, Serialize};
use wasm_bindgen::{closure::Closure, JsCast, JsValue};

/// A handle to the shared store that lives in the shell.
///
/// The store is a plain JS object with `get/set/has/subscribe/unsubscribe/keys`
/// methods. Both the shell WASM module and each page WASM module hold a handle
/// to the *same* object, which is what makes state shared across chunks.
#[derive(Clone)]
pub struct Store {
    js: JsValue,
}

impl Store {
    pub fn from_js(value: JsValue) -> Self {
        Self { js: value }
    }

    pub fn as_js(&self) -> JsValue {
        self.js.clone()
    }

    fn method(&self, name: &str) -> Function {
        Reflect::get(&self.js, &JsValue::from_str(name))
            .ok()
            .and_then(|function| function.dyn_into::<Function>().ok())
            .unwrap_or_else(|| panic!("rux store is missing method `{name}`"))
    }

    pub fn raw(&self, key: &str) -> JsValue {
        self.method("get")
            .call1(&JsValue::NULL, &JsValue::from_str(key))
            .unwrap_or(JsValue::UNDEFINED)
    }

    pub fn has(&self, key: &str) -> bool {
        self.method("has")
            .call1(&JsValue::NULL, &JsValue::from_str(key))
            .ok()
            .and_then(|value| value.as_bool())
            .unwrap_or(false)
    }

    pub fn get<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        let value = self.raw(key);
        if value.is_undefined() || value.is_null() {
            None
        } else {
            serde_wasm_bindgen::from_value(value).ok()
        }
    }

    pub fn set<T: Serialize>(&self, key: &str, value: &T) {
        if let Ok(value) = serde_wasm_bindgen::to_value(value) {
            let _ = self
                .method("set")
                .call2(&JsValue::NULL, &JsValue::from_str(key), &value);
        }
    }

    pub fn keys(&self) -> Vec<String> {
        self.method("keys")
            .call0(&JsValue::NULL)
            .ok()
            .and_then(|value| value.dyn_into::<Array>().ok())
            .map(|array| array.iter().filter_map(|value| value.as_string()).collect())
            .unwrap_or_default()
    }

    pub(crate) fn subscribe_raw(&self, key: &str, callback: &Function) -> u32 {
        self.method("subscribe")
            .call2(&JsValue::NULL, &JsValue::from_str(key), callback)
            .ok()
            .and_then(|value| value.as_f64())
            .unwrap_or(0.0) as u32
    }

    pub(crate) fn unsubscribe(&self, id: u32) {
        let _ = self
            .method("unsubscribe")
            .call1(&JsValue::NULL, &JsValue::from_f64(id as f64));
    }
}

/// Owns the Rust closures behind the JS store object.
///
/// The shell creates exactly one of these and keeps it alive for the lifetime
/// of the app. Page chunks only ever see [`Store`] handles.
#[derive(Clone)]
pub struct StoreRoot {
    store: Store,
    // Dropping a wasm-bindgen closure invalidates the JS function that wraps
    // it, so the closures must live as long as the store object.
    _keep: Rc<RefCell<Vec<Box<dyn Any>>>>,
}

impl Default for StoreRoot {
    fn default() -> Self {
        Self::new()
    }
}

impl StoreRoot {
    pub fn new() -> Self {
        let values: Rc<RefCell<HashMap<String, JsValue>>> =
            Rc::new(RefCell::new(initial_values()));
        let subscriptions: Rc<RefCell<HashMap<u32, (String, Function)>>> =
            Rc::new(RefCell::new(HashMap::new()));
        let next_id = Rc::new(Cell::new(1u32));
        let keep: Rc<RefCell<Vec<Box<dyn Any>>>> = Rc::new(RefCell::new(Vec::new()));
        let object = Object::new();

        // get(key) -> value
        {
            let values = values.clone();
            let closure = Closure::<dyn FnMut(JsValue) -> JsValue>::new(move |key: JsValue| {
                let key = key.as_string().unwrap_or_default();
                values
                    .borrow()
                    .get(&key)
                    .cloned()
                    .unwrap_or(JsValue::UNDEFINED)
            });
            install(&object, "get", closure.as_ref().unchecked_ref());
            keep.borrow_mut().push(Box::new(closure));
        }

        // has(key) -> bool
        {
            let values = values.clone();
            let closure = Closure::<dyn FnMut(JsValue) -> JsValue>::new(move |key: JsValue| {
                let key = key.as_string().unwrap_or_default();
                JsValue::from_bool(values.borrow().contains_key(&key))
            });
            install(&object, "has", closure.as_ref().unchecked_ref());
            keep.borrow_mut().push(Box::new(closure));
        }

        // set(key, value) -> ()
        {
            let values = values.clone();
            let subscriptions = subscriptions.clone();
            let closure =
                Closure::<dyn FnMut(JsValue, JsValue)>::new(move |key: JsValue, value: JsValue| {
                    let key = key.as_string().unwrap_or_default();
                    values.borrow_mut().insert(key.clone(), value.clone());

                    // Clone the callbacks and release the borrow before calling
                    // back into WASM: a callback may set state again.
                    let callbacks: Vec<Function> = subscriptions
                        .borrow()
                        .values()
                        .filter(|(subscribed, _)| subscribed == &key)
                        .map(|(_, callback)| callback.clone())
                        .collect();
                    for callback in callbacks {
                        let _ = callback.call1(&JsValue::NULL, &value);
                    }
                });
            install(&object, "set", closure.as_ref().unchecked_ref());
            keep.borrow_mut().push(Box::new(closure));
        }

        // subscribe(key, callback) -> id
        {
            let subscriptions = subscriptions.clone();
            let next_id = next_id.clone();
            let closure = Closure::<dyn FnMut(JsValue, Function) -> u32>::new(
                move |key: JsValue, callback: Function| {
                    let id = next_id.get();
                    next_id.set(id + 1);
                    subscriptions
                        .borrow_mut()
                        .insert(id, (key.as_string().unwrap_or_default(), callback));
                    id
                },
            );
            install(&object, "subscribe", closure.as_ref().unchecked_ref());
            keep.borrow_mut().push(Box::new(closure));
        }

        // unsubscribe(id) -> ()
        {
            let subscriptions = subscriptions.clone();
            let closure = Closure::<dyn FnMut(u32)>::new(move |id: u32| {
                subscriptions.borrow_mut().remove(&id);
            });
            install(&object, "unsubscribe", closure.as_ref().unchecked_ref());
            keep.borrow_mut().push(Box::new(closure));
        }

        // keys() -> string[]
        {
            let values = values.clone();
            let closure = Closure::<dyn FnMut() -> Array>::new(move || {
                values
                    .borrow()
                    .keys()
                    .map(|key| JsValue::from_str(key))
                    .collect()
            });
            install(&object, "keys", closure.as_ref().unchecked_ref());
            keep.borrow_mut().push(Box::new(closure));
        }

        Self {
            store: Store { js: object.into() },
            _keep: keep,
        }
    }

    pub fn handle(&self) -> Store {
        self.store.clone()
    }
}

fn install(object: &Object, name: &str, function: &Function) {
    Reflect::set(object, &JsValue::from_str(name), function.as_ref())
        .expect("failed to install rux store method");
}

/// Initial state serialized by the SSR server into `window.__RUX_STATE__`.
fn initial_values() -> HashMap<String, JsValue> {
    let Some(window) = web_sys::window() else {
        return HashMap::new();
    };
    let value = Reflect::get(&window, &JsValue::from_str("__RUX_STATE__"))
        .unwrap_or(JsValue::UNDEFINED);
    if value.is_undefined() || value.is_null() {
        return HashMap::new();
    }

    let Ok(values) = serde_wasm_bindgen::from_value::<
        HashMap<String, serde_json::Value>,
    >(value) else {
        return HashMap::new();
    };

    values
        .into_iter()
        .filter_map(|(key, value)| {
            serde_wasm_bindgen::to_value(&value)
                .ok()
                .map(|value| (key, value))
        })
        .collect()
}
