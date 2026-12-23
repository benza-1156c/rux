//! Plain anchor link for server rendering.

use leptos::prelude::*;

#[component]
pub fn Link(
    #[prop(into)]
    href: String,
    #[prop(default = "")]
    class: &'static str,
    children: Children,
) -> impl IntoView {
    view! { <a href=href class=class>{children()}</a> }
}
