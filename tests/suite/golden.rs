//! The golden files in `golden/`: canonical JSON produced from the fixtures through the real
//! client. They must stay byte-identical across the PHP, Go and Rust ports. Run with
//! `UPDATE_GOLDEN=1` to rewrite them.

use albert_heijn::support::HttpResponse;
use albert_heijn::testing::FakeClient;
use albert_heijn::{
    SearchOptions,
    data::{BonusPromotionOptions, RecipeSearchOptions, StoreQuery},
    to_canonical_json,
};
use serde::Serialize;

use super::common::{anonymous, fixture};

fn check<T: Serialize + ?Sized>(name: &str, value: &T) {
    let actual = to_canonical_json(value).unwrap();
    let path = format!("{}/golden/{name}", env!("CARGO_MANIFEST_DIR"));
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::create_dir_all(format!("{}/golden", env!("CARGO_MANIFEST_DIR"))).unwrap();
        std::fs::write(&path, &actual).unwrap();
    }
    let expected = std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!("golden file {name} is missing ({e}); run with UPDATE_GOLDEN=1")
    });

    assert_eq!(actual, expected, "golden file {name} differs");
    assert!(actual.ends_with("}\n") || actual.ends_with("]\n"));
    assert!(!actual.contains("\\u") && !actual.contains("\\/"));
}

fn push(fake: &FakeClient, name: &str) {
    fake.push(HttpResponse::new(200, fixture(name)));
}

#[tokio::test]
async fn it_writes_the_product_page_golden() {
    let fake = anonymous();
    push(&fake, "search.json");

    let page = fake
        .client()
        .products()
        .search(&SearchOptions::new().with_query("melk").with_size(2))
        .await
        .unwrap();

    check("product-page.json", &page);
}

#[tokio::test]
async fn it_writes_the_product_category_page_golden() {
    let fake = anonymous();
    push(&fake, "category.json");

    let page = fake
        .client()
        .products()
        .search(&SearchOptions::new().with_size(2).with_taxonomy_id(6401))
        .await
        .unwrap();

    check("product-category-page.json", &page);
}

#[tokio::test]
async fn it_writes_the_product_detail_golden() {
    let fake = anonymous();
    push(&fake, "ah-2026-12/product-129400.json");

    let product = fake.client().products().get(129_400).await.unwrap();

    check("product-detail.json", &product);
}

#[tokio::test]
async fn it_writes_the_bonus_periods_golden() {
    let fake = anonymous();
    push(&fake, "bonus.json");

    let periods = fake.client().bonus().periods().await.unwrap();

    check("bonus-periods.json", &periods);
}

#[tokio::test]
async fn it_writes_the_recipe_golden() {
    let fake = FakeClient::new();
    fake.push_page(format!(
        "<html><title>AH Recept</title><script type=\"application/ld+json\">{}</script></html>",
        fixture("recipe.json")
    ));

    let page = fake
        .client()
        .website()
        .page(
            "https://www.ah.nl/allerhande/recept/R-R1197537/plaattaart-met-prei-spruitjes-en-spek",
        )
        .await
        .unwrap();

    check("recipe.json", &page.recipes[0]);
}

#[tokio::test]
async fn it_writes_the_page_result_golden() {
    let fake = FakeClient::new();
    fake.push_page(fixture("category.html"));

    let page = fake
        .client()
        .website()
        .page("/producten/6401/groente-aardappelen")
        .await
        .unwrap();

    check("page-result.json", &page);
}

#[tokio::test]
async fn it_writes_the_recipe_search_golden() {
    let fake = anonymous();
    push(&fake, "ah-2026-12/recipeSearchV2.json");

    let result = fake
        .client()
        .recipes()
        .search(&RecipeSearchOptions::new().with_query("pasta").with_size(2))
        .await
        .unwrap();

    check("recipe-search.json", &result);
}

#[tokio::test]
async fn it_writes_the_recipe_detail_golden() {
    let fake = anonymous();
    push(&fake, "ah-2026-12/recipe-1303275.json");

    let recipe = fake.client().recipes().get("1303275").await.unwrap();

    check("recipe-detail.json", &recipe);
}

#[tokio::test]
async fn it_writes_the_taxonomy_tree_golden() {
    let fake = anonymous();
    push(&fake, "ah-2026-12/productTaxonomyById-6401.json");

    let tree = fake.client().categories().tree(6401).await.unwrap();

    check("taxonomy-tree-6401.json", &tree);
}

#[tokio::test]
async fn it_writes_the_store_search_golden() {
    let fake = anonymous();
    push(&fake, "ah-2026-12/storesSearch-postalcode.json");

    let stores = fake
        .client()
        .stores()
        .search(&StoreQuery::new().with_postal_code("1012JS").with_limit(3))
        .await
        .unwrap();

    check("store-search.json", &stores);
}

#[tokio::test]
async fn it_writes_the_bonus_promotions_golden() {
    let fake = anonymous();
    push(&fake, "ah-2026-12/bonusPromotions.json");

    let promotions = fake
        .client()
        .bonus()
        .promotions(&BonusPromotionOptions::new())
        .await
        .unwrap();

    check("bonus-promotions.json", &promotions);
}

#[tokio::test]
async fn it_writes_the_search_suggestions_golden() {
    let fake = anonymous();
    push(&fake, "ah-2026-12/search-suggestions.json");

    let suggestions = fake.client().search().suggest("melk").await.unwrap();

    check("search-suggestions.json", &suggestions);
}

#[test]
fn it_keeps_number_literals_and_key_order() {
    let value: serde_json::Value =
        serde_json::from_str(r#"{"b":100.0,"a":1,"c":"é/<&> "}"#).unwrap();

    let text = to_canonical_json(&value).unwrap();

    assert_eq!(
        text,
        "{\n  \"b\": 100.0,\n  \"a\": 1,\n  \"c\": \"é/<&>\u{2028}\"\n}\n"
    );
}
