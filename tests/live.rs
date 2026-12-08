//! Opt-in live checks. They only read public AH data; GraphQL mutations are validated with their
//! root field skipped, so nothing is ever executed or changed.
//!
//! Run with `AH_LIVE_TESTS=1 cargo test --all-features --test live -- --ignored --test-threads=1`.
#![cfg(test)]
#![cfg(feature = "testing")]

use std::collections::BTreeMap;

use albert_heijn::auth::Profile;
use albert_heijn::data::{
    BonusPromotionOptions, DeliveryAddress, RecipeSearchOptions, RecipeSort, SearchProductsOptions,
    SearchSort, SortDirection, StoreQuery,
};
use albert_heijn::resources::BasketItem;
use albert_heijn::support::{HttpRequest, Method, ReqwestTransport, Transport};
use albert_heijn::testing::FakeClient;
use albert_heijn::{AlbertHeijn, Config, Reason, SearchOptions};
use serde_json::{Value, json};

fn enabled() -> bool {
    let on = std::env::var("AH_LIVE_TESTS").is_ok_and(|v| v == "1");
    if !on {
        eprintln!("Opt in with AH_LIVE_TESTS=1. Live tests only read public AH data.");
    }

    on
}

#[tokio::test]
#[ignore = "talks to the real AH API; opt in with AH_LIVE_TESTS=1"]
async fn live_catalogue_product_and_bonus() {
    if !enabled() {
        return;
    }
    let ah = AlbertHeijn::new().unwrap();

    let page = slow(
        ah.products()
            .search(&SearchOptions::new().with_query("melk").with_size(3)),
    )
    .await
    .unwrap();
    assert!(page.total_elements > 0);
    assert_ne!(page.products.len(), 0);

    let product = ah.products().get(129_400).await.unwrap();
    assert_eq!(product.id, 129_400);
    assert!(product.title.contains("Avocado"));
    assert!(product.trade_item.is_some());

    let many = ah
        .products()
        .many(&[129_400, 1525, 2_000_000_000])
        .await
        .unwrap();
    assert_eq!(
        many.iter().map(|p| p.id).collect::<Vec<_>>(),
        vec![129_400, 1525]
    );

    assert_ne!(ah.bonus().periods().await.unwrap().len(), 0);
    let category = ah
        .categories()
        .products(6401, &SearchOptions::new().with_size(3))
        .await
        .unwrap();
    assert!(category.total_elements > 0);
}

#[tokio::test]
#[ignore = "talks to the real AH API; opt in with AH_LIVE_TESTS=1"]
async fn live_unknown_product_is_not_found() {
    if !enabled() {
        return;
    }

    let error = AlbertHeijn::new()
        .unwrap()
        .products()
        .get(2_000_000_000)
        .await
        .unwrap_err();

    assert_eq!(error.reason(), Reason::NotFound);
}

/// Waits the minimum spacing between two live requests, then returns the result of the call.
async fn slow<F: Future>(call: F) -> F::Output {
    let result = call.await;
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;

    result
}

#[tokio::test]
#[ignore = "talks to the real AH API; opt in with AH_LIVE_TESTS=1"]
async fn live_recipes() {
    if !enabled() {
        return;
    }
    let recipes = AlbertHeijn::new().unwrap().recipes();

    let found = slow(recipes.search(&RecipeSearchOptions::new().with_query("pasta").with_size(2)))
        .await
        .unwrap();
    let id = found["result"][0]["id"].as_u64().unwrap();
    assert!(slow(recipes.get(&id.to_string())).await.unwrap()["title"].is_string());
    assert_ne!(slow(recipes.suggest("past")).await.unwrap().len(), 0);
    assert_ne!(slow(recipes.related(1_303_275)).await.unwrap().len(), 0);
    assert_ne!(slow(recipes.for_product(1525)).await.unwrap().len(), 0);
    assert_ne!(
        slow(recipes.ingredient_products(1_303_275, Some(4)))
            .await
            .unwrap()
            .len(),
        0
    );
    let filtered = RecipeSearchOptions::new()
        .with_filter("menugang", ["voorgerecht"])
        .with_sort(RecipeSort::Newest, SortDirection::Descending)
        .with_size(2);
    let result = slow(recipes.search(&filtered)).await.unwrap();
    assert_eq!(result["result"].as_array().unwrap().len(), 2);
}

#[tokio::test]
#[ignore = "talks to the real AH API; opt in with AH_LIVE_TESTS=1"]
async fn live_categories_and_bonus() {
    if !enabled() {
        return;
    }
    let ah = AlbertHeijn::new().unwrap();

    assert_ne!(slow(ah.categories().top_level()).await.unwrap().len(), 0);
    assert_eq!(
        slow(ah.categories().tree(6401)).await.unwrap()[0]["id"],
        6401
    );
    assert_eq!(
        slow(ah.categories().by_name("kaas")).await.unwrap()[0]["slug"],
        "kaas"
    );
    assert_ne!(
        slow(ah.categories().path(&[129_400])).await.unwrap().len(),
        0
    );
    let spotlight = BonusPromotionOptions::new().with_spotlight();
    assert_ne!(
        slow(ah.bonus().promotions(&spotlight)).await.unwrap().len(),
        0
    );
    let week = BonusPromotionOptions::new().with_promotion_type("NATIONAL");
    assert_ne!(slow(ah.bonus().promotions(&week)).await.unwrap().len(), 0);
    let group = BonusPromotionOptions::new().with_group("821736");
    let group = slow(ah.bonus().promotions(&group)).await.unwrap();
    assert!(group.len() <= 1);
    assert_ne!(slow(ah.bonus().categories()).await.unwrap().len(), 0);
}

#[tokio::test]
#[ignore = "talks to the real AH API; opt in with AH_LIVE_TESTS=1"]
async fn live_stores_and_delivery() {
    if !enabled() {
        return;
    }
    let ah = AlbertHeijn::new().unwrap();

    let query = StoreQuery::new().with_postal_code("1012JS").with_limit(2);
    let stores = slow(ah.stores().search(&query)).await.unwrap();
    let store = stores["result"][0]["id"].as_u64().unwrap();
    assert_eq!(slow(ah.stores().get(store)).await.unwrap()["id"], store);
    let by_location = StoreQuery::new()
        .with_location(52.0919, 5.1229)
        .with_limit(2);
    let nearby = slow(ah.stores().search(&by_location)).await.unwrap();
    assert_eq!(nearby["result"].as_array().unwrap().len(), 2);
    let places = slow(ah.stores().suggest_locations("Utrecht"))
        .await
        .unwrap();
    assert_ne!(places.len(), 0);

    let address = slow(ah.delivery().address("1506MA", 11, None))
        .await
        .unwrap();
    assert_eq!(address["isValid"], true);
    let delivery = DeliveryAddress::new("1506MA", 11, "ZAANDAM", "Provincialeweg");
    let days = slow(ah.delivery().slots(&delivery)).await.unwrap();
    assert_ne!(days.len(), 0);
}

#[tokio::test]
#[ignore = "talks to the real AH API; opt in with AH_LIVE_TESTS=1"]
async fn live_search_and_product_extras() {
    if !enabled() {
        return;
    }
    let ah = AlbertHeijn::new().unwrap();

    assert_ne!(slow(ah.search().suggest("melk")).await.unwrap().len(), 0);
    let plain = SearchProductsOptions::new("kaas").with_size(3);
    let found = slow(ah.search().products(&plain)).await.unwrap();
    assert!(found["totalFound"].as_u64().unwrap() > 0);
    let facets = SearchProductsOptions::new("kaas")
        .with_bonus_only()
        .with_nutri_scores(["a", "b", "c"])
        .with_brand("old-amsterdam")
        .with_sort(SearchSort::PriceLowHigh)
        .with_size(3);
    assert!(slow(ah.search().products(&facets)).await.is_ok());

    let products = ah.products();
    assert_eq!(slow(products.convert_id(571_118)).await.unwrap(), 129_400);
    assert!(slow(products.trade_item(129_400)).await.unwrap().is_some());
    assert_ne!(slow(products.other_sorts(1525)).await.unwrap().len(), 0);
    let sells = slow(products.cross_sells(129_400)).await.unwrap();
    assert!(sells["products"].is_array());
    let alternatives = slow(products.alternatives(1525, 3)).await.unwrap();
    assert!(alternatives["products"].is_array());
}

#[tokio::test]
#[ignore = "talks to the real AH website; opt in with AH_LIVE_TESTS=1"]
async fn live_website_scraping_is_best_effort() {
    if !enabled() {
        return;
    }

    match AlbertHeijn::new()
        .unwrap()
        .website()
        .page("/producten/6401/groente-aardappelen")
        .await
    {
        Ok(page) => assert_ne!(page.product_ids.len(), 0),
        Err(error) => assert!(
            matches!(
                error.reason(),
                Reason::AccessDenied | Reason::RateLimited | Reason::Transport
            ),
            "the website may block automated clients: {error:?}"
        ),
    }
}

/// Calls every GraphQL operation of the crate against a fake transport and returns the distinct
/// documents with their variables.
async fn captured_documents() -> Vec<(String, Value)> {
    let fake = FakeClient::new();
    let ah = fake.connect_member("contract-validation").unwrap();
    drop(ah.basket().add(129_400, 1).await);
    drop(ah.basket().set_quantity(129_400, 2).await);
    drop(ah.basket().remove(129_400).await);
    drop(ah.basket().add_many(&[BasketItem::new(129_400, 1)]).await);
    drop(ah.basket().get().await);
    drop(ah.favorites().create("Contract validation").await);
    drop(ah.favorites().add_product("UNUSED", 129_400, 1).await);
    drop(ah.favorites().remove_items("UNUSED", &["UNUSED"]).await);
    drop(ah.favorites().get("UNUSED").await);
    drop(ah.favorites().all().await);
    drop(ah.account().profile().await);
    drop(ah.account().receipts(0, 1).await);
    drop(ah.account().receipt("UNUSED").await);
    drop(ah.products().get(129_400).await);
    drop(ah.products().cross_sells(129_400).await);
    drop(ah.products().alternatives(1525, 3).await);
    drop(ah.products().other_sorts(1525).await);
    drop(ah.products().convert_id(571_118).await);
    drop(
        ah.recipes()
            .search(&RecipeSearchOptions::new().with_query("pasta"))
            .await,
    );
    drop(ah.recipes().get("1303275").await);
    drop(ah.recipes().suggest("past").await);
    drop(ah.recipes().related(1_303_275).await);
    drop(ah.recipes().for_product(1525).await);
    drop(ah.recipes().ingredient_products(1_303_275, Some(4)).await);
    drop(ah.categories().top_level().await);
    drop(ah.categories().tree(6401).await);
    drop(ah.categories().by_name("kaas").await);
    drop(ah.categories().path(&[129_400]).await);
    drop(ah.bonus().promotions(&BonusPromotionOptions::new()).await);
    drop(
        ah.bonus()
            .promotions(&BonusPromotionOptions::new().with_group("821736"))
            .await,
    );
    drop(ah.bonus().categories().await);
    drop(
        ah.stores()
            .search(&StoreQuery::new().with_postal_code("1012JS"))
            .await,
    );
    drop(ah.stores().get(5606).await);
    drop(ah.stores().suggest_locations("Utrecht").await);
    drop(ah.delivery().address("1506MA", 11, None).await);
    drop(
        ah.delivery()
            .slots(&DeliveryAddress::new(
                "1506MA",
                11,
                "ZAANDAM",
                "Provincialeweg",
            ))
            .await,
    );
    drop(ah.search().suggest("melk").await);
    drop(
        ah.search()
            .products(&SearchProductsOptions::new("kaas"))
            .await,
    );

    let mut documents = BTreeMap::new();
    for body in fake.graphql_bodies() {
        let query = body["query"].as_str().unwrap().to_owned();
        documents
            .entry(query)
            .or_insert_with(|| body["variables"].clone());
    }

    documents.into_iter().collect()
}

/// Inserts `@skip(if: true)` after the root field (and its arguments) of the operation.
fn skip_root(query: &str) -> Option<String> {
    let open = query.find('{')?;
    let rest = query.get(open + 1..)?;
    let field_start = rest.find(|c: char| !c.is_whitespace())?;
    let after_name = field_start
        + rest
            .get(field_start..)?
            .find(|c: char| !c.is_alphanumeric() && c != '_')?;
    let mut end = after_name;
    let tail = rest.get(after_name..)?;
    let trimmed = tail.trim_start();
    if trimmed.starts_with('(') {
        let close = tail.find(')')?;
        end = after_name + close + 1;
    }
    let selection = rest
        .get(end..)?
        .trim_start()
        .starts_with('{')
        .then_some(end)?;
    let position = open + 1 + selection;

    Some(format!(
        "{} @skip(if: true){}",
        query.get(..position)?,
        query.get(position..)?
    ))
}

#[tokio::test]
#[ignore = "talks to the real AH API; opt in with AH_LIVE_TESTS=1"]
async fn live_actual_sdk_graphql_documents_validate_with_execution_explicitly_skipped() {
    if !enabled() {
        return;
    }
    let documents = captured_documents().await;
    assert!(documents.len() >= 30, "{} documents", documents.len());
    let ah = AlbertHeijn::new().unwrap();
    let token = ah.auth().token(&Profile::anonymous(), false).await.unwrap();
    let config = Config::new();
    let transport = ReqwestTransport::new(&config).unwrap();

    for (query, variables) in documents {
        let Some(skipped) = skip_root(&query) else {
            eprintln!("not validated (root field without selection): {query}");
            continue;
        };
        let request = HttpRequest {
            method: Method::Post,
            url: format!("{}/graphql", config.base_url()),
            headers: vec![
                ("Content-Type".to_owned(), "application/json".to_owned()),
                ("Accept".to_owned(), "application/json".to_owned()),
                ("User-Agent".to_owned(), config.user_agent().to_owned()),
                ("x-application".to_owned(), "AHWEBSHOP".to_owned()),
                (
                    "Authorization".to_owned(),
                    format!("Bearer {}", token.access_token()),
                ),
            ],
            body: Some(json!({"query": skipped, "variables": variables}).to_string()),
        };

        let response = transport.send(request).await.unwrap();
        let body: Value = serde_json::from_str(&response.body).unwrap();

        assert!(body.get("errors").is_none(), "{query}\n{body}");
        assert_eq!(body["data"], json!({}), "{query}");
        tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    }
}

#[test]
fn skip_root_marks_the_root_field() {
    assert_eq!(
        skip_root("mutation M($a: Int!) { doIt(items: $a) { status } }").unwrap(),
        "mutation M($a: Int!) { doIt(items: $a) @skip(if: true) { status } }"
    );
    assert_eq!(
        skip_root("{ top { id } }").unwrap(),
        "{ top @skip(if: true) { id } }"
    );
    assert_eq!(skip_root("{ scalar }"), None);
}
