//! Mount ABI used by generated page entry points.

use std::cell::RefCell;

use js_sys::Reflect;
use leptos::{mount::mount_to, prelude::*};
use wasm_bindgen::JsValue;
use web_sys::HtmlElement;

use crate::{PageMeta, Store};

thread_local! {
    static CURRENT_PAGE: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
}

/// Mounts a page component into `element`, wiring up store and page contexts.
pub fn mount_page<F, N>(element: HtmlElement, ctx: JsValue, view: F)
where
    F: FnOnce() -> N + 'static,
    N: IntoView + 'static,
{
    console_error_panic_hook::set_once();

    let store = Store::from_js(
        Reflect::get(&ctx, &JsValue::from_str("store")).unwrap_or(JsValue::UNDEFINED),
    );
    let meta = PageMeta::from_js(&ctx);

    let handle = mount_to(element, move || {
        provide_context(store);
        provide_context(meta);
        view()
    });

    let previous = CURRENT_PAGE
        .with(|slot| slot.borrow_mut().replace(Box::new(move || drop(handle))));
    drop(previous);
}

/// Unmounts the page mounted by [`mount_page`] in this WASM instance.
pub fn unmount_page() {
    let current = CURRENT_PAGE.with(|slot| slot.borrow_mut().take());
    drop(current);
}
