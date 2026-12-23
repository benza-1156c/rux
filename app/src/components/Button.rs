#[component]
pub fn Button(label: &'static str) -> impl IntoView {
    view! { <button class="button">{label}</button> }
}
