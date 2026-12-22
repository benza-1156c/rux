//! Host-side component that loads and mounts page chunks.

use std::{
    borrow::Cow,
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};

use js_sys::{Function, Object, Promise, Reflect};
use leptos::{html::Div, prelude::*};
use leptos_router::hooks::{use_navigate, use_params_map, use_query_map};
use wasm_bindgen::{closure::Closure, JsCast, JsValue};
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::{window, HtmlElement};

use crate::Store;

/// Everything that has to stay alive while one page chunk is mounted.
struct MountedPage {
    unmount: Function,
    _navigate: Closure<dyn FnMut(String)>,
}

/// Per-route-host state. It lives in a thread-local registry so that the
/// `on_cleanup` closure only captures a `u32`: Leptos 0.8 requires cleanup
/// closures to be `Send + Sync`, while the mounted page is inherently local.
struct HostState {
    mounted: Option<MountedPage>,
    generation: u32,
}

type HostCell = Rc<RefCell<HostState>>;

thread_local! {
    static HOSTS: RefCell<HashMap<u32, HostCell>> = RefCell::new(HashMap::new());
    static NEXT_HOST: Cell<u32> = const { Cell::new(1) };
}

fn register_host() -> (u32, HostCell) {
    let id = NEXT_HOST.with(|next| {
        let id = next.get();
        next.set(id.wrapping_add(1));
        id
    });
    let state = Rc::new(RefCell::new(HostState {
        mounted: None,
        generation: 0,
    }));
    HOSTS.with(|hosts| hosts.borrow_mut().insert(id, state.clone()));
    (id, state)
}

fn cleanup_host(id: u32) {
    let state = HOSTS.with(|hosts| hosts.borrow_mut().remove(&id));
    if let Some(state) = state {
        let mut state = state.borrow_mut();
        state.generation = state.generation.wrapping_add(1);
        if let Some(previous) = state.mounted.take() {
            let _ = previous.unmount.call0(&JsValue::NULL);
        }
    }
}

/// Host element for one route: loads the route's WASM chunk, hands it the
/// shared store and page metadata, and unmounts it when the route changes.
#[component]
pub fn PageView(chunk: &'static str) -> impl IntoView {
    let host = NodeRef::<Div>::new();
    let store = expect_context::<Store>();
    let params = use_params_map();
    let query = use_query_map();
    let navigate = use_navigate();

    let (host_id, state) = register_host();
    on_cleanup(move || cleanup_host(host_id));

    Effect::new(move |_| {
        let Some(element) = host.get() else {
            return;
        };

        // Register dependencies: the effect reruns when params/query change.
        let params = params.get();
        let query = query.get();
        let path = window()
            .map(|window| {
                let location = window.location();
                let mut path = location.pathname().unwrap_or_default();
                if let Ok(search) = location.search() {
                    path.push_str(&search);
                }
                path
            })
            .unwrap_or_default();

        let current_generation = {
            let mut state = state.borrow_mut();
            state.generation = state.generation.wrapping_add(1);
            state.generation
        };

        // A page is already mounted here: unload it before loading the next.
        let previous = state.borrow_mut().mounted.take();
        if let Some(previous) = previous {
            let _ = previous.unmount.call0(&JsValue::NULL);
        }

        let navigate = navigate.clone();
        let navigate_closure = Closure::<dyn FnMut(String)>::new(move |to: String| {
            navigate(&to, Default::default());
        });
        let navigate_fn: Function = navigate_closure.as_ref().unchecked_ref::<Function>().clone();
        let navigate_slot = Rc::new(RefCell::new(Some(navigate_closure)));

        let ctx = Object::new();
        let _ = Reflect::set(&ctx, &JsValue::from_str("store"), &store.as_js());
        let _ = Reflect::set(&ctx, &JsValue::from_str("params"), &map_to_js(params));
        let _ = Reflect::set(&ctx, &JsValue::from_str("query"), &map_to_js(query));
        let _ = Reflect::set(&ctx, &JsValue::from_str("path"), &JsValue::from_str(&path));
        let _ = Reflect::set(&ctx, &JsValue::from_str("navigate"), &navigate_fn);

        let element: HtmlElement = element.unchecked_into();
        let state = state.clone();

        spawn_local(async move {
            let result = load_page(chunk, element.clone(), ctx.into()).await;

            // A newer navigation happened while this chunk was loading.
            if state.borrow().generation != current_generation {
                if let Ok(unmount) = result {
                    let _ = unmount.call0(&JsValue::NULL);
                }
                return;
            }

            match result {
                Ok(unmount) => {
                    state.borrow_mut().mounted = Some(MountedPage {
                        unmount,
                        _navigate: navigate_slot
                            .borrow_mut()
                            .take()
                            .expect("navigate closure is still owned by this load"),
                    });
                }
                Err(error) => {
                    web_sys::console::error_1(&error);
                    element.set_inner_html(
                        "<div class=\"error\"><h1>Page failed to load</h1>\
                         <p>Open the console for details.</p></div>",
                    );
                }
            }
        });
    });

    view! { <div class="page" node_ref=host></div> }
}

fn map_to_js(map: impl IntoIterator<Item = (Cow<'static, str>, String)>) -> JsValue {
    let object = Object::new();
    for (key, value) in map {
        let _ = Reflect::set(
            &object,
            &JsValue::from_str(&key),
            &JsValue::from_str(&value),
        );
    }
    object.into()
}

/// Loads a page chunk (ES module), initializes its WASM and mounts it.
///
/// Returns the page's `unmount` export.
async fn load_page(
    chunk_url: &str,
    element: HtmlElement,
    ctx: JsValue,
) -> Result<Function, JsValue> {
    let import = Function::new_with_args("url", "return import(url)");
    let promise = import.call1(&JsValue::NULL, &JsValue::from_str(chunk_url))?;
    let module = JsFuture::from(promise.unchecked_into::<Promise>()).await?;

    let init: Function =
        Reflect::get(&module, &JsValue::from_str("default"))?.unchecked_into::<Function>();
    let init_result = init.call0(&JsValue::NULL)?;
    if let Some(promise) = init_result.dyn_ref::<Promise>() {
        JsFuture::from(promise.clone()).await?;
    }

    let mount: Function =
        Reflect::get(&module, &JsValue::from_str("mount"))?.unchecked_into::<Function>();
    mount.call2(&JsValue::NULL, &element.into(), &ctx)?;

    let unmount: Function =
        Reflect::get(&module, &JsValue::from_str("unmount"))?.unchecked_into::<Function>();
    Ok(unmount)
}
