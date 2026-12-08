//! Unofficial async client for the Albert Heijn mobile API (`https://api.ah.nl`) and public
//! website (`https://www.ah.nl`).
//!
//! This crate is not affiliated with Albert Heijn. It reads catalogue data, bonus offers,
//! account data, and it changes the basket and favourite lists. There is no checkout,
//! payment, order placement or delivery booking, no arbitrary GraphQL and no arbitrary URL
//! fetch.
//!
//! ```no_run
//! use albert_heijn::{AlbertHeijn, SearchOptions};
//!
//! # async fn run() -> Result<(), albert_heijn::Error> {
//! let ah = AlbertHeijn::new()?;
//! let page = ah
//!     .products()
//!     .search(&SearchOptions::new().with_query("melk").with_size(3))
//!     .await?;
//!
//! for product in &page.products {
//!     println!("{}: {:?} cents", product.title, product.price_cents);
//! }
//! # Ok(())
//! # }
//! ```
//!
//! Enable the `testing` feature for `testing::FakeClient`, fakes and factories.

mod api;
pub mod auth;
mod client;
mod config;
pub mod data;
mod error;
mod json;
mod queries;
pub mod resources;
pub mod support;
#[cfg(feature = "testing")]
pub mod testing;
pub mod website;

pub use client::{AlbertHeijn, AlbertHeijnBuilder};
pub use config::Config;
pub use data::{PageResult, Product, ProductPage, SearchOptions, SortOrder, TokenSet};
pub use error::{Error, Reason, Result};
pub use json::to_canonical_json;
