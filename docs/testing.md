---
title: Testing
weight: 6
---

## In your application

Enable the `testing` feature. `testing::FakeClient` builds a real `AlbertHeijn` wired to scripted collaborators, so your code runs through the real validation, token handling and resilience layers without network, processes or sleeping:

```rust
use albert_heijn::SearchOptions;
use albert_heijn::testing::{FakeClient, ProductFactory, ProductPageFactory};

# #[tokio::main(flavor = "current_thread")]
# async fn main() -> Result<(), albert_heijn::Error> {
let fake = FakeClient::new();
fake.push_anonymous_token(); // the first request obtains an anonymous token
fake.transport().push_json(&ProductPageFactory::response_json(
    &[ProductFactory::card_json(129_400, "AH Avocado", 1.99, true)],
    0,
    3,
));

let ah = fake.client();
let page = ah.products().search(&SearchOptions::new()).await?;

assert_eq!(fake.paths(), ["/mobile-auth/v1/auth/token/anonymous", "/mobile-services/product/search/v2"]);
assert_eq!(page.products[0].price_cents, Some(199));
assert_eq!(fake.clock().sleeps().len(), 0); // nothing is slept, sleeps are recorded
# Ok(())
# }
```

- `fake.connect_member("personal")` stores a usable member token and returns a client bound to that profile.
- `fake.transport()` queues responses (`push`, `push_json`, `push_status`, `push_error`, `push_responder`) and records every request. An exhausted queue answers with a connection failure, so an unexpected request fails loudly instead of reaching the network.
- `fake.fetcher()` queues website replies (`push_html`, `push_status`, `push_redirect`, `push_transient_failure`) and records the URLs and cookie jars.
- `fake.clock()` records the sleeps and can `advance` or `set_now`.
- `testing::fixtures` embeds the captured responses (`search_json()`, `product_graphql_json()`, `capture("recipe-1303275.json")`, ...).
- Factories: `ProductFactory`, `ProductPageFactory`, `TokenSetFactory`, `token_response`, `graphql_response`.

`FakeTransport`, `FakeFetcher` and `FakeClock` also work on their own: pass them to `AlbertHeijn::builder()`.

## This crate's tests

```bash
scripts/check.sh                 # fmt, clippy, nextest, doctests, rustdoc, deny, machete, typos
FULL=1 scripts/check.sh          # plus cargo llvm-cov with the 85% floor
cargo nextest run --all-features # the offline suite only
```

The suite covers authentication and token stores, the transport and its resilience rules (exact sleep sequences, writes never replayed, long `Retry-After` returned not slept, one token refresh, malformed responses, secrets absent from errors and debug output), catalogue and every API accessor, basket (including order protection), favourites, account, the website client and parser, the curl fetcher (against a fake shell script), configuration, the fakes, property tests of the parsers and the golden files.

### Fixtures

`tests/fixtures/` holds sanitised public captures: `search.json`, `category.json`, `bonus.json`, `recipe.json`, `category.html` and, in `ah-2026-12/`, the GraphQL and REST responses captured on 2026-12-07 (product detail, recipes, taxonomy, bonus promotions, stores, delivery, search).

### Golden files

`golden/` contains canonical JSON produced from the fixtures through the real client: `product-page.json`, `product-category-page.json`, `product-detail.json`, `bonus-periods.json`, `recipe.json`, `page-result.json`, `recipe-search.json`, `recipe-detail.json`, `taxonomy-tree-6401.json`, `store-search.json`, `bonus-promotions.json` and `search-suggestions.json`. Keys are in output order, 2-space indent, UTF-8 with unescaped slashes and unicode, floats keep their zero fraction, trailing newline. The `golden` tests assert that the implementation reproduces them byte for byte. The PHP and Go packages produce the same files; regenerate with `UPDATE_GOLDEN=1 cargo test --all-features --test suite golden` only for an intended change.

### Live tests

Live tests are opt-in and never run by default:

```bash
AH_LIVE_TESTS=1 cargo test --all-features --test live -- --ignored --test-threads=1
```

They read public data only (search, product details, categories, recipes, stores, delivery slots, best-effort website scraping) and validate every GraphQL document of the crate, mutations included, with the root field skipped (`@skip(if: true)`), so nothing is executed or changed. No credentials are read from the repository or the environment. Note that AH validates variable types only for executed fields, so a document can pass the skip check and still fail when run: the read-only calls in `live_phase_two_reads_one_call_per_accessor` cover that.
