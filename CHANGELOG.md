# Changelog

All notable changes to `albert-heijn` will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## Unreleased

## 0.1.0 - Unreleased

### Added

- Unofficial async client for Albert Heijn's mobile API (`https://api.ah.nl`): product search, product details with trade item data (GraphQL `product(id:)`), batch lookup in one request, lazy pagination (`ProductIter`), cross-sells, alternatives, other sizes and id conversion.
- Categories (`top_level`, `tree`, `by_name`, `path`, `products`), search suggestions and faceted product search, recipes (search, detail by id or URL, suggestions, related, recipes for a product, ingredients mapped to products), Bonus periods, sections, promotions and categories, store search and lookup, read-only delivery address check and slots.
- Basket (get, add, set quantity, remove, add many), favourite lists, receipts, member profile and active order for connected profiles.
- Order protection: `Basket::add_checked()`, `Basket::set_quantity_checked()` and the pure `Basket::assert_no_order_context()` refuse to change a basket that is linked to an order (reason `order_protected`).
- Best-effort website scraping through `curl-impersonate` (`WebsiteClient`, `PageParser`).
- Authentication without passwords: login URL, one-time code exchange, refresh-token import, rotating refresh tokens, per-profile clients via `for_profile()`.
- Token stores: in-memory and file (`0700`/`0600`, atomic writes), plus an optional `Locker` hook for shared stores.
- Resilience: bounded read retries, `Retry-After` handling (seconds and HTTP dates), writes are never replayed, one token refresh per rejected read, injectable clock.
- A single `Error` type with a `Reason`, optional HTTP status, `retry_after` and `outcome_unknown`.
- Pluggable `Transport`, `WebsiteFetcher`, `TokenStore` and `Clock`.
- `testing` feature with `FakeClient`, fakes and factories.
- Canonical JSON serialisation (`to_canonical_json`) and `golden/` files shared with the PHP and Go packages.
