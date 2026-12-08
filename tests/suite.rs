//! Offline test suite: every module drives the crate through the fake transport, clock and
//! website fetcher.
#![cfg(test)]
#![cfg(feature = "testing")]

#[path = "suite/account.rs"]
mod account;
#[path = "suite/auth.rs"]
mod auth;
#[path = "suite/basket.rs"]
mod basket;
#[path = "suite/catalogue.rs"]
mod catalogue;
#[path = "suite/common.rs"]
mod common;
#[path = "suite/curl.rs"]
mod curl;
#[path = "suite/fakes.rs"]
mod fakes;
#[path = "suite/golden.rs"]
mod golden;
#[path = "suite/phase2.rs"]
mod phase2;
#[path = "suite/product_mapping.rs"]
mod product_mapping;
#[path = "suite/resilience.rs"]
mod resilience;
#[path = "suite/store.rs"]
mod store;
#[path = "suite/website.rs"]
mod website;
