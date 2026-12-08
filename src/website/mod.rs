//! The public website: fetcher, parser and the page client.
//!
//! Website access is best-effort. AH protects `www.ah.nl` against automated clients and may
//! answer with a challenge or `403` at any time.

mod client;
mod fetcher;
mod parser;

pub use client::WebsiteClient;
pub use fetcher::{
    CurlImpersonateFetcher, FetchError, FetchRequest, FetchResponse, WebsiteFetcher,
};
pub use parser::PageParser;
