//! Test doubles and factories for code that depends on this crate.
//!
//! Available with the `testing` cargo feature. [`FakeClient`] wires a real [`AlbertHeijn`]
//! client to a fake transport, clock, website fetcher and token store, so the whole request
//! pipeline (tokens, retries, error mapping, parsing) runs without the network.
//!
//! [`AlbertHeijn`]: crate::AlbertHeijn

mod factories;
mod fake_client;
mod fake_clock;
mod fake_fetcher;
mod fake_transport;
pub mod fixtures;

pub use factories::{
    ProductFactory, ProductPageFactory, TokenSetFactory, graphql_response, token_response,
};
pub use fake_client::{FakeClient, START_TIME};
pub use fake_clock::FakeClock;
pub use fake_fetcher::FakeFetcher;
pub use fake_transport::FakeTransport;
