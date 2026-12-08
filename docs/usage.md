---
title: Usage
weight: 3
---

All fallible methods return `albert_heijn::Result<T>` ([Resilience](resilience.md) lists the reasons). Invalid input is rejected with `Reason::InvalidArgument` before any request is sent. The examples assume `use albert_heijn::{AlbertHeijn, SearchOptions};` and a client `ah`.

## Profiles

`AlbertHeijn::new()` is bound to the `anonymous` profile, which can only read public data. `for_profile(name)` returns a new client bound to another profile and never changes the original:

```rust,no_run
# fn run() -> Result<(), albert_heijn::Error> {
let ah = albert_heijn::AlbertHeijn::new()?;
let personal = ah.for_profile("personal")?; // names match ^[a-zA-Z0-9_-]{1,64}$
# Ok(())
# }
```

Account operations on `anonymous` fail with reason `authentication`. Everything in this page except the basket, favourites and account sections works anonymously.

## Products

```rust,no_run
# use albert_heijn::{AlbertHeijn, SearchOptions, SortOrder};
# async fn run(ah: AlbertHeijn) -> Result<(), albert_heijn::Error> {
let page = ah
    .products()
    .search(&SearchOptions::new().with_query("melk").with_size(30).with_sort(SortOrder::Relevance))
    .await?;
page.products;        // Vec<Product>
page.has_next_page(); // pages are zero-based: number + 1 < total_pages
page.filters;         // raw filter definitions
page.categories;      // raw taxonomy nodes

let product = ah.products().get(129_400).await?; // GraphQL; reason not_found when AH has no such product
product.price_cents;                              // Option<u64>, None when AH sends no price
product.trade_item;                               // raw trade item data (ingredients, allergens, nutrition, ...)
product.url();                                    // https://www.ah.nl/producten/product/wi129400

ah.products().many(&[129_400, 4160]).await?;      // at most 20 distinct ids, one request, input order, unknown ids skipped

let mut products = ah.products().iterate(SearchOptions::new().with_query("melk"), 5, true)?;
while let Some(product) = products.next().await {
    println!("{}", product?.title); // lazy; stops at the last page or the first empty page; each product once
}
# Ok(())
# }
```

Sorts: `Relevance`, `PriceHighLow`, `PriceLowHigh`, `Taxonomy`, `NutriScore`. Bounds: query up to 200 characters, page 0 or more, size 1-100, taxonomy id 1 or more, `max_pages` 1-100.

More product operations: `trade_item(id)` (the raw trade item, `None` for virtual bundles), `cross_sells(id)`, `alternatives(id, size)` (size 1-40), `other_sorts(id)` (other pack sizes) and `convert_id(hq_id)` (the `hqId` to the webshop id).

`Product` and `ProductPage` serialise with `serde` to camelCase keys in declaration order; `Product` adds `url` and `currency: "EUR"`, `ProductPage` adds `hasNextPage`.

## Faceted search and suggestions

```rust,no_run
# use albert_heijn::AlbertHeijn;
# async fn run(ah: AlbertHeijn) -> Result<(), albert_heijn::Error> {
use albert_heijn::data::{SearchProductsOptions, SearchSort};

let suggestions = ah.search().suggest("melk").await?; // sections with suggestions for products and recipes
let found = ah
    .search()
    .products(
        &SearchProductsOptions::new("kaas")
            .with_bonus_only()
            .with_nutri_scores(["a", "b"])
            .with_brand("old-amsterdam") // the slug of the brand
            .with_sort(SearchSort::PriceLowHigh)
            .with_size(20), // 1-40
    )
    .await?;
found["totalFound"];
# Ok(())
# }
```

## Categories

```rust,no_run
# use albert_heijn::{AlbertHeijn, SearchOptions};
# async fn run(ah: AlbertHeijn) -> Result<(), albert_heijn::Error> {
let top = ah.categories().top_level().await?;          // [{id, name, slug}]
let tree = ah.categories().tree(6401).await?;           // the node first, then every descendant (flat list)
let cheese = ah.categories().by_name("kaas").await?;    // same shape, by slug
let crumbs = ah.categories().path(&[129_400]).await?;   // breadcrumb of a product, main category first
let listing = ah.categories().products(6401, &SearchOptions::new().with_size(30)).await?; // ProductPage
# Ok(())
# }
```

`parents` and `children` of a node are lists of ids, and a child id can be missing from the list.

## Recipes

```rust,no_run
# use albert_heijn::AlbertHeijn;
# async fn run(ah: AlbertHeijn) -> Result<(), albert_heijn::Error> {
use albert_heijn::data::{RecipeSearchOptions, RecipeSort, SortDirection};

let found = ah
    .recipes()
    .search(
        &RecipeSearchOptions::new()
            .with_query("pasta")
            .with_filter("menugang", ["voorgerecht"])
            .with_sort(RecipeSort::Newest, SortDirection::Descending)
            .with_start(0)
            .with_size(20), // 1-100
    )
    .await?;
let recipe = ah.recipes().get("1303275").await?; // an id, a path or https://www.ah.nl/allerhande/recept/R-R1303275/...
let items = ah.recipes().ingredient_products(1_303_275, Some(4)).await?; // ingredients mapped to products
ah.recipes().suggest("past").await?;       // Vec<String>
ah.recipes().related(1_303_275).await?;    // [{id, title}]
ah.recipes().for_product(1525).await?;     // recipes that use a product
# Ok(())
# }
```

Text fields such as an ingredient's `text` can contain HTML entities, which are returned as AH sent them. `ingredient_products` never changes the basket.

## Bonus

```rust,no_run
# use albert_heijn::AlbertHeijn;
# async fn run(ah: AlbertHeijn) -> Result<(), albert_heijn::Error> {
use albert_heijn::data::BonusPromotionOptions;

let periods = ah.bonus().periods().await?;                              // raw periods with their section names
let section = ah.bonus().section("Groente", Some("2026-09-14")).await?; // date defaults to today in Europe/Amsterdam
let week = ah.bonus().promotions(&BonusPromotionOptions::new()).await?; // the whole current week, all types
let spotlight = ah.bonus().promotions(&BonusPromotionOptions::new().with_spotlight()).await?;
let group = ah.bonus().promotions(&BonusPromotionOptions::new().with_group("821736")).await?; // with products
let categories = ah.bonus().categories().await?;
# Ok(())
# }
```

Promotions mix types (`NATIONAL`, `ETOS`, `GALL`, ...); filter with `with_promotion_type("NATIONAL")` for the AH page. `productIds` lists the webshop ids of a promotion. Money is `{amount}` in euros.

## Stores and delivery

```rust,no_run
# use albert_heijn::AlbertHeijn;
# async fn run(ah: AlbertHeijn) -> Result<(), albert_heijn::Error> {
use albert_heijn::data::{DeliveryAddress, StoreQuery};

let near = ah.stores().search(&StoreQuery::new().with_postal_code("1012JS").with_limit(3)).await?; // nearest first
let at = ah.stores().search(&StoreQuery::new().with_location(52.09, 5.12)).await?;
let store = ah.stores().get(5606).await?;
let places = ah.stores().suggest_locations("Utrecht").await?;

let address = ah.delivery().address("1506MA", 11, None).await?; // completes the address, tells if delivery is available
let days = ah
    .delivery()
    .slots(&DeliveryAddress::new("1506MA", 11, "ZAANDAM", "Provincialeweg"))
    .await?; // read-only, never books a slot
# Ok(())
# }
```

The distance of a store is in metres and the ranking covers all stores, not a radius. Slot timestamps are UTC; the `*Formatted` fields are local time. Addresses are personal data: the crate never logs or stores them.

## Basket

```rust,no_run
# use albert_heijn::AlbertHeijn;
# async fn run(personal: AlbertHeijn) -> Result<(), albert_heijn::Error> {
use albert_heijn::resources::BasketItem;

let basket = personal.basket();
basket.get().await?;
basket.add(129_400, 1).await?;          // increment; quantity 1-99
basket.set_quantity(129_400, 2).await?; // absolute; 0 removes
basket.remove(129_400).await?;
basket.add_many(&[BasketItem::new(129_400, 1), BasketItem::new(4160, 2)]).await?; // 1-50 unique ids
# Ok(())
# }
```

Each change returns the new basket as raw JSON. A change that AH does not confirm fails with `mutation_rejected`; read the basket before trying again.

### Order protection

```rust,no_run
# use albert_heijn::AlbertHeijn;
# async fn run(personal: AlbertHeijn) -> Result<(), albert_heijn::Error> {
use albert_heijn::resources::Basket;

personal.basket().add_checked(129_400, 1).await?;
personal.basket().set_quantity_checked(129_400, 2).await?;
Basket::assert_no_order_context(&personal.basket().get().await?)?; // the pure check
# Ok(())
# }
```

The checked methods read the basket, require `summary.orderId` and `summary.state` to be present and null and `itemsInOrder` to be null or empty (an absent `itemsInOrder` is `invalid_response`), and otherwise fail with reason `order_protected` before any write is sent. While one checked call runs for a client and profile, another fails at once with `token_busy`. This is a precheck, not an atomic guarantee.

## Favourite lists

```rust,no_run
# use albert_heijn::AlbertHeijn;
# async fn run(personal: AlbertHeijn) -> Result<(), albert_heijn::Error> {
let favorites = personal.favorites();

favorites.all().await?;
let list = favorites.create("Weekmenu").await?;                       // name 1-100 characters
let id = list["id"].as_str().unwrap_or_default();
favorites.add_product(id, 129_400, 2).await?;                         // quantity 1-99
let items = favorites.get(id).await?["items"].clone();
favorites.remove_items(id, &["ITEM-1"]).await?;                        // list ITEM ids, not product ids; 1-50
# Ok(())
# }
```

Ids match `^[a-zA-Z0-9-]{1,100}$` and are upper-cased before sending.

## Account

```rust,no_run
# use albert_heijn::AlbertHeijn;
# async fn run(personal: AlbertHeijn) -> Result<(), albert_heijn::Error> {
personal.account().profile().await?;
personal.account().receipts(0, 20).await?; // limit 1-100
personal.account().receipt("receipt-id").await?;
personal.account().active_order().await?;
# Ok(())
# }
```

Amounts are passed through exactly as AH sends them.

## Website pages (best effort)

```rust,no_run
# use albert_heijn::AlbertHeijn;
# async fn run(ah: AlbertHeijn) -> Result<(), albert_heijn::Error> {
let page = ah.website().page("/producten/6401/groente-aardappelen").await?;
page.title; page.categories; page.product_ids; page.recipes; page.links;
# Ok(())
# }
```

Relative paths resolve against `https://www.ah.nl`. Every URL, including each redirect target, must be `https`, host `www.ah.nl`, without userinfo or port, and its path must be `/` or under `/producten`, `/zoeken`, `/allerhande`, `/bonus` or `/winkels`. At most 4 pages are fetched per call, then reason `redirect`. Status 429 is `rate_limited`, any other status other than 200 is `access_denied` (with `status` and `retry_after`), and the content type must contain `text/html`.

`PageParser` reads HTML and JSON as data and never executes scripts: JSON-LD, React Flight chunks (`self.__next_f.push(...)`) and anchors. A title that is empty or contains "access denied", "just a moment", "captcha" or "robot" is an `access_denied` challenge.

AH currently blocks most of these requests with HTTP 403, so treat this feature as best effort. Recipes, categories and stores do not depend on it.
