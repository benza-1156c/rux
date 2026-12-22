//! Client-side link component.

use leptos::prelude::*;

use crate::navigate;

/// An `<a>` that routes on the client side.
#[component]
pub fn Link(
    /// Destination path.
    #[prop(into)]
    href: String,
    /// Optional CSS class.
    #[prop(default = "")]
    class: &'static str,
    children: Children,
) -> impl IntoView {
    let attribute = href.clone();
    let destination = href;
    view! {
        <a href=attribute class=class on:click=move |event| {
            event.prevent_default();
            navigate(&destination);
        }>{children()}</a>
    }
}
