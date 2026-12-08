---
title: Introduction
weight: 1
---

Unofficial async Rust client for Albert Heijn's mobile API (`https://api.ah.nl`) and public website. It is not affiliated with Albert Heijn.

- Reads the product catalogue (search, details with trade item data, batch lookup, lazy pagination, cross-sells, alternatives), categories, recipes, Bonus periods, sections and promotions, stores and read-only delivery slots, and, for a connected account, the basket, favourite lists, receipts, member profile and active order.
- Writes only to the basket and to favourite lists. There is no checkout, payment, order placement, delivery booking, arbitrary GraphQL or arbitrary URL fetch.
- Connects accounts without a password: the one-time code of AH's app login flow is exchanged for rotating refresh tokens, per named profile ([Login flow](login-flow.md)).
- Retries reads in a bounded way, never replays writes, and reports whether the outcome of a failed write is unknown ([Resilience](resilience.md)).
- Pluggable HTTP transport, website fetcher, token store and clock, so tests never need the network ([Testing](testing.md)).
- Order protection: `Basket::add_checked()` and `set_quantity_checked()` refuse to change a basket that is linked to an order.

```rust,no_run
use albert_heijn::{AlbertHeijn, SearchOptions};

# async fn run() -> Result<(), albert_heijn::Error> {
let ah = AlbertHeijn::new()?;
let page = ah.products().search(&SearchOptions::new().with_query("melk").with_size(3)).await?;

println!("{}", page.products[0].title);
# Ok(())
# }
```

This is the Rust member of a family of packages that share one behaviour: field names, error reasons, validation bounds and the `golden/` files are identical; idioms differ.

## Idioms and deviations from the shared specification

| Specification | Rust |
|---|---|
| `Transport`, `TokenStore`, `WebsiteFetcher`, `Locker`, clock | Object safe traits `Transport`, `TokenStore`, `WebsiteFetcher`, `Locker` and `Clock` returning `BoxFuture`, so they can be used as `Arc<dyn ...>` |
| Error `reason` string | `Error::reason()` is the non exhaustive `Reason` enum; `Reason::as_str()` and `Display` give the snake_case string |
| `invalid_argument` | `Error` with `Reason::InvalidArgument`, returned before any I/O, never a panic |
| Options validated in constructors | Builder style `with_*` setters stay infallible; `validate()` runs before any I/O in the accessor that receives the options and can be called by hand |
| `iterate` | `Products::iterate` returns a `ProductIter`; call `next().await` until it returns `None`. An error is yielded once and ends the iteration |
| Mutex per profile | A per-profile `tokio` mutex with a 5 second wait, then `token_busy` |
| Cart lock contention | Reason `token_busy` with the message "Another cart operation is running. Read the basket before retrying." The lock is `try_lock`, so it fails at once instead of waiting |
| "Not connected" message | "This AH profile is not connected. Log in or import a refresh token first." |
| `TokenSet::usable()` | `usable(now)` takes the current unix time |
| Generic JSON values | `serde_json::Value` with the `preserve_order` feature, so AH's key order is kept; floats keep their `.0` |
| Cookie jar | The `WebsiteFetcher` receives the path of a private cookie jar shared by all hops and retries of one `page()` call; it is removed afterwards |
| Redirect budget | `page()` performs at most 4 fetches; a fourth redirect response ends with reason `redirect` |
| `Product` from `product(id:)` | `price_cents`/`previous_price_cents` from `priceV2.now`/`was`; `is_bonus` is "a discount is present" and `bonus_description` its description; `nutri_score` from the `NUTRISCORE_<letter>` icon; `category` is the first `taxonomyPath` name; `available_online` is `online.status == "AVAILABLE"`; `description` is `summary` trimmed; fields without a source are `None` |
| GraphQL lookups | `data: null` (with or without AH's redacted resolver error) for `product`, `recipe` and `storesInformation` is `not_found`; HTTP 400 validation errors are `graphql` |

## Not supported on purpose

Checkout, payment, order placement, delivery slot booking, order history mutation, password login, importing browser cookies, and any endpoint that is not listed in [Usage](usage.md). Operations that do not work anonymously (pickup locations, bargain items, product autosuggest) are not implemented.
