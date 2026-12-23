#[component]
pub fn Page() -> impl IntoView {
    seo! {
        title: "Shared state · Rux",
        description: "One reactive store shared by the shell and every WASM page chunk.",
    }

    let counter = use_shared_state::<u32>("counter", || 0);
    let name = use_shared_state::<String>("name", || "Rux user".to_string());

    let counter_display = counter.clone();
    let counter_inc = counter.clone();
    let counter_dec = counter.clone();
    let counter_reset = counter.clone();

    let name_value = name.clone();
    let name_input = name.clone();
    let name_display = name.clone();

    view! {
        <section class="prose">
            <p class="kicker">"Cross-chunk state"</p>
            <h1>"One store, many WASM modules."</h1>
            <p>
                "This page is its own WASM chunk. The values below live in the
                shell's store, so they survive navigation and are visible to every
                other page - and to the header."
            </p>

            <div class="panel">
                <div class="stat">
                    <span>"counter"</span>
                    <strong>{move || counter_display.get()}</strong>
                </div>
                <div class="row">
                    <button on:click=move |_| counter_inc.update(|value| *value += 1)>"+1"</button>
                    <button on:click=move |_| counter_dec.update(|value| *value = value.saturating_sub(1))>"-1"</button>
                    <button on:click=move |_| counter_reset.set(0)>"reset"</button>
                </div>
            </div>

            <div class="panel">
                <label for="name">"name"</label>
                <input
                    id="name"
                    prop:value=move || name_value.get()
                    on:input=move |event| name_input.set(event_target_value(&event))
                />
                <p>"Hello, " <strong>{move || name_display.get()}</strong> "!"</p>
            </div>

            <p class="muted">
                "Navigate to another page and come back: the counter badge in the
                header and these fields keep their values."
            </p>
        </section>
    }
}
