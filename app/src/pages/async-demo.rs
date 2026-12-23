use std::{
    future::poll_fn,
    task::Poll,
};

#[component]
pub fn Page() -> impl IntoView {
    seo! {
        title: "Streaming SSR · Rux",
        description: "Async resources and Suspense rendered on the server.",
    }

    let value = Resource::new(
        || (),
        |_| async move {
            // Suspend once so SSR can stream the fallback first.
            let mut yielded = false;
            poll_fn(move |cx| {
                if yielded {
                    Poll::Ready("resolved by async SSR".to_string())
                } else {
                    yielded = true;
                    cx.waker().wake_by_ref();
                    Poll::Pending
                }
            })
            .await
        },
    );

    view! {
        <section class="prose">
            <p class="kicker">"Async + Suspense"</p>
            <h1>"Streaming SSR"</h1>
            <Suspense fallback=|| view! { <p class="muted">"loading..."</p> }>
                {move || value.get().map(|value| view! { <p>{value}</p> })}
            </Suspense>
        </section>
    }
}
