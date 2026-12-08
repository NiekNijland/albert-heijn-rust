# Albert Heijn Rust

[![CI](https://img.shields.io/github/actions/workflow/status/NiekNijland/albert-heijn-rust/ci.yml?branch=main&label=ci&style=flat-square)](https://github.com/NiekNijland/albert-heijn-rust/actions/workflows/ci.yml)

Unofficial async Rust client for Albert Heijn's mobile API (`https://api.ah.nl`) and public website. Tokio for async, reqwest behind an injectable transport, pluggable token stores, an injectable clock.

This project is unofficial and is not affiliated with, endorsed by or sponsored by Albert Heijn or Ahold Delhaize. It talks to undocumented endpoints that can change or disappear without notice. Use it for personal projects and respect AH's terms and rate limits.

Requires Rust 1.89 or newer.

## Installation

The crate is not published on crates.io. Depend on it from GitHub:

```toml
[dependencies]
albert-heijn = { git = "https://github.com/NiekNijland/albert-heijn-rust", tag = "v0.1.0" }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

Enable the `testing` feature in your dev-dependencies for the fakes ([Testing](docs/testing.md)):

```toml
[dev-dependencies]
albert-heijn = { git = "https://github.com/NiekNijland/albert-heijn-rust", tag = "v0.1.0", features = ["testing"] }
```

## Quick start

```rust,no_run
use albert_heijn::{AlbertHeijn, SearchOptions};

#[tokio::main]
async fn main() -> Result<(), albert_heijn::Error> {
    let ah = AlbertHeijn::new()?;

    let page = ah
        .products()
        .search(&SearchOptions::new().with_query("melk").with_size(5))
        .await?;
    for product in &page.products {
        println!("{}: {:.2} EUR", product.title, product.price_cents.unwrap_or(0) as f64 / 100.0);
    }

    let avocado = ah.products().get(129_400).await?; // includes trade item data
    let periods = ah.bonus().periods().await?;
    println!("{} {}", avocado.title, periods.len());

    Ok(())
}
```

Public reads work anonymously. Account operations need a connected profile, see [Login flow](docs/login-flow.md):

```rust,no_run
# async fn run(ah: albert_heijn::AlbertHeijn) -> Result<(), albert_heijn::Error> {
let account = ah.for_profile("personal")?;

let basket = account.basket().get().await?;
account.basket().add_checked(129_400, 1).await?; // refuses to touch a basket that is linked to an order
account.favorites().create("Weekmenu").await?;
let receipts = account.account().receipts(0, 20).await?;
# Ok(())
# }
```

## What it can do

Read access plus basket and favourite-list writes. There is no checkout, payment, order placement, delivery booking, arbitrary GraphQL or arbitrary URL fetch, and unsupported operations are not guessed.

| Accessor | Methods |
|---|---|
| `products()` | `search(&SearchOptions)`, `get(id)` (typed `Product` with trade item), `many(ids)` (one request, max 20, unknown ids skipped), `iterate(options, max_pages, bonus_only)` (lazy `ProductIter`, `next().await`), `trade_item(id)`, `cross_sells(id)`, `alternatives(id, size)`, `other_sorts(id)`, `convert_id(hq_id)` |
| `categories()` | `top_level()`, `tree(id)` (whole subtree as AH's flat list), `by_name(slug)`, `path(product_ids)`, `products(id, &SearchOptions)` |
| `search()` | `suggest(query)` (product and recipe suggestions), `products(&SearchProductsOptions)` (facets: brand, bonus, Nutri-Score, diet; max 40 per page) |
| `recipes()` | `search(&RecipeSearchOptions)`, `get(id_or_url)`, `suggest(query)`, `related(id)`, `for_product(product_id)`, `ingredient_products(id, servings)` (recipe ingredients mapped to products, never buys anything) |
| `bonus()` | `periods()`, `section(category, date)`, `promotions(&BonusPromotionOptions)` (whole week, spotlight or one group with products), `categories()` |
| `stores()` | `search(&StoreQuery)` (postal code or coordinates), `get(id)`, `suggest_locations(text)` |
| `delivery()` | `address(postal_code, house_number, suffix)`, `slots(&DeliveryAddress)`: read-only, never books a slot |
| `basket()` | `get()`, `add()`, `set_quantity()`, `remove()`, `add_many()`, `add_checked()`, `set_quantity_checked()`, `Basket::assert_no_order_context()` |
| `favorites()` | `all()`, `get(id)`, `create(name)`, `add_product()`, `remove_items()` |
| `account()` | `profile()`, `receipts()`, `receipt(id)`, `active_order()` |
| `website()` | `page(path_or_url)`: best effort scraping, see below |
| `auth()` | `login_url()`, `login()`, `import_refresh_token()`, `logout()` |

Only `Product`, `ProductPage`, `SearchOptions`, `TokenSet` and the website `PageResult` are typed. Everything else is `serde_json::Value` with AH's original field names and units (money as `{amount}` in euros, as AH sends it). Option objects such as `RecipeSearchOptions` are validated before any request is sent.

## Safety notes

- Writes are never replayed. A failed or unconfirmed write returns an `Error` with `outcome_unknown() == true`; read the basket or list before trying again.
- `Basket::add_checked()` and `set_quantity_checked()` read the basket first and refuse with reason `order_protected` when it is linked to an order. This is a precheck, not an atomic guarantee: AH can attach an order between the read and the write. While one checked call runs for a client and profile, another one fails at once with `token_busy`.
- Tokens, codes and response bodies never appear in error messages or in `Debug` and `Serialize` output of a `TokenSet`. Tokens are stored in plain text by the file store: protect the directory or wrap the store in an encrypting decorator ([example](docs/installation-and-setup.md#encrypting-tokens)).
- Rotating refresh tokens must have exactly one owner process. See [Resilience](docs/resilience.md).
- The website scraper (`website()`) runs `curl-impersonate` and is best effort: AH currently answers 403 to most page requests. Recipes, categories, stores and everything else use the mobile API.
- Live tests are opt-in (`AH_LIVE_TESTS=1`), read public data only and never send mutations.

## Errors

Every failure is an `Error` with a `reason()` (`Reason`, non exhaustive), a safe `message()`, an optional `status()`, an optional `retry_after()` in seconds and `outcome_unknown()`:

```rust,no_run
# async fn run(ah: albert_heijn::AlbertHeijn) {
use albert_heijn::Reason;

match ah.for_profile("personal").unwrap().basket().add_checked(129_400, 1).await {
    Ok(basket) => println!("{basket}"),
    Err(error) => match error.reason() {
        Reason::OrderProtected => println!("Basket belongs to an order"),
        Reason::RateLimited => println!("Retry in {:?} seconds", error.retry_after()),
        reason => println!("{reason}: {}{}", error.message(), if error.outcome_unknown() { " (outcome unknown)" } else { "" }),
    },
}
# }
```

## Testing your code

The `testing` feature provides `FakeClient`, a real client wired to a scripted transport, website fetcher, in-memory token store and a clock that records sleeps:

```rust
use albert_heijn::SearchOptions;
use albert_heijn::testing::{FakeClient, ProductFactory, ProductPageFactory};

# #[tokio::main(flavor = "current_thread")]
# async fn main() -> Result<(), albert_heijn::Error> {
let fake = FakeClient::new();
fake.push_anonymous_token();
fake.transport().push_json(&ProductPageFactory::response_json(
    &[ProductFactory::card_json(129_400, "AH Avocado", 1.99, false)],
    0,
    1,
));

let page = fake.client().products().search(&SearchOptions::new()).await?;
assert_eq!(page.products[0].price_cents, Some(199));
# Ok(())
# }
```

See [Testing](docs/testing.md).

## Documentation

[Introduction](docs/introduction.md), [Installation and setup](docs/installation-and-setup.md), [Usage](docs/usage.md), [Login flow](docs/login-flow.md), [Resilience](docs/resilience.md), [Testing](docs/testing.md), [Changelog](docs/changelog.md).

## Development

```bash
scripts/check.sh            # fmt, clippy, nextest, doctests, rustdoc, deny, machete, typos
FULL=1 scripts/check.sh     # also the 85% line coverage floor (needs cargo-llvm-cov)
UPDATE_GOLDEN=1 cargo test --all-features --test suite golden   # regenerate golden/ for an intended change
AH_LIVE_TESTS=1 cargo test --all-features --test live -- --ignored --test-threads=1
```

## Changelog

Please see [CHANGELOG](CHANGELOG.md) for more information on what has changed recently.

## Security

Please see [SECURITY](SECURITY.md) for how to report vulnerabilities.

## License

The MIT License (MIT). Please see [License File](LICENSE.md) for more information.
