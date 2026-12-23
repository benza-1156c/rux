#[component]
pub fn Layout(children: Children) -> impl IntoView {
    view! {
        <div class="layout">
            <div class="muted">"default layout"</div>
            {children()}
        </div>
    }
}
