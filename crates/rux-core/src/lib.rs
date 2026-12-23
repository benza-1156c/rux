//! Rux core runtime.
//!
//! This crate is compiled into **both** the shell application and every page
//! chunk. It contains:
//!
//! * the JS-backed shared store ABI (`Store`, `StoreRoot`, `use_shared_state`),
//! * the page mount ABI (`mount_page`, `unmount_page`),
//! * page context helpers (`use_param`, `use_query`, `navigate`, `Link`).
//!
//! With the `host` feature it also provides [`PageView`], the component that
//! dynamically imports a page chunk, mounts it and unmounts it on navigation.
//! Page chunks are built without that feature, so they do not pull in the
//! router.

mod context;
mod link;
mod state;
mod store;

#[cfg(feature = "csr")]
mod mount;

mod seo_meta;

#[cfg(all(feature = "csr", feature = "host"))]
mod page_view;

#[cfg(all(feature = "csr", feature = "host"))]
mod preload;

pub use context::*;
pub use link::*;
#[cfg(feature = "csr")]
pub use mount::*;
pub use seo_meta::*;
pub use state::*;
pub use store::*;

#[cfg(all(feature = "csr", feature = "host"))]
pub use page_view::PageView;

#[cfg(all(feature = "csr", feature = "host"))]
pub use preload::install_preload;

/// The pieces a page normally needs.
pub mod prelude {
    pub use crate::{
        navigate, seo, use_page_path, use_param, use_query, use_seo_meta,
        use_seo_meta_reactive, use_shared_state, use_store, Link, SeoMeta, SharedState, Store,
    };
    pub use leptos::prelude::*;
}
