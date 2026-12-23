//! Rux server-side runtime.
//!
//! This crate mirrors the subset of `rux-core` that page code uses, but it
//! targets a native Leptos SSR build instead of the browser. The SSR server
//! aliases it as `rux_core`, so the exact same page files compile on both
//! sides.

mod context;
mod link;
mod seo;
mod state;
mod store;

pub use context::*;
pub use link::*;
pub use seo::*;
pub use state::*;
pub use store::*;

/// The pieces a page normally needs (server version).
pub mod prelude {
    pub use crate::{
        navigate, seo, use_page_path, use_param, use_query, use_seo_meta,
        use_seo_meta_reactive, use_shared_state, use_store, Link, SeoMeta, SharedState, Store,
    };
    pub use leptos::prelude::*;
}
