//! The API-based accessors: recipes, categories, bonus promotions, stores, delivery, search and
//! the extra product operations.

use albert_heijn::Reason;
use albert_heijn::SearchOptions;
use albert_heijn::data::{
    BonusPromotionOptions, DeliveryAddress, RecipeSearchOptions, RecipeSort, SearchProductsOptions,
    SearchSort, SortDirection, StoreQuery,
};
use albert_heijn::support::HttpResponse;
use albert_heijn::testing::FakeClient;
use serde_json::{Value, json};

use super::common::{anonymous, assert_reason, fixture, graphql};

fn answer(name: &str) -> FakeClient {
    let fake = anonymous();
    fake.push(HttpResponse::new(
        200,
        fixture(&format!("ah-2026-12/{name}.json")),
    ));

    fake
}

fn null_root(root: &str) -> FakeClient {
    let fake = anonymous();
    fake.push(graphql(&json!({ root: null })));

    fake
}

fn redacted() -> FakeClient {
    let fake = anonymous();
    fake.push(HttpResponse::new(
        200,
        fixture("ah-2026-12/product-missing-error.json"),
    ));

    fake
}

fn body(fake: &FakeClient) -> Value {
    fake.graphql_bodies().remove(0)
}

fn query(fake: &FakeClient) -> String {
    body(fake)["query"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn it_searches_recipes_with_filters_and_sort() {
    let fake = answer("recipeSearchV2");
    let options = RecipeSearchOptions::new()
        .with_query("pasta")
        .with_filter("menugang", ["voorgerecht"])
        .with_sort(RecipeSort::Newest, SortDirection::Descending)
        .with_start(2)
        .with_size(4);

    let result = fake.client().recipes().search(&options).await.unwrap();

    assert!(result["page"]["total"].as_u64().unwrap() > 0);
    assert!(result["result"][0]["id"].is_u64());
    assert_eq!(
        body(&fake)["variables"],
        json!({"text": "pasta", "start": 2, "size": 4,
            "filters": [{"group": "menugang", "values": ["voorgerecht"]}],
            "sortBy": "NEWEST", "sortOrder": "DESC"})
    );
    assert!(query(&fake).contains("recipeSearchV2(searchText: $text, start: $start, size: $size"));
    assert_eq!(
        fake.requests()[0].header("Authorization"),
        Some("Bearer anonymous-access")
    );
}

#[tokio::test]
async fn it_validates_recipe_search_options_before_any_request() {
    let fake = anonymous();
    let recipes = fake.client().recipes();
    let invalid = [
        RecipeSearchOptions::new().with_query("  "),
        RecipeSearchOptions::new().with_query("x".repeat(201)),
        RecipeSearchOptions::new().with_size(0),
        RecipeSearchOptions::new().with_size(101),
        RecipeSearchOptions::new().with_filter("", ["a"]),
        RecipeSearchOptions::new().with_filter("g", Vec::<String>::new()),
        RecipeSearchOptions::new().with_filter("g", [""]),
    ];

    for options in invalid {
        assert_reason(
            &recipes.search(&options).await.unwrap_err(),
            Reason::InvalidArgument,
        );
    }
    assert_eq!(fake.transport().request_count(), 0);
    assert_eq!(RecipeSearchOptions::new().start(), 0);
    assert_eq!(RecipeSearchOptions::new().size(), 10);
}

#[tokio::test]
async fn it_gets_a_recipe_by_id_or_url() {
    for argument in [
        "1303275",
        "/allerhande/recept/R-R1303275/pasta",
        "https://www.ah.nl/allerhande/recept/R-R1303275/pasta?x=1#top",
        "https://www.ah.nl/allerhande/recept/R-R1303275",
    ] {
        let fake = answer("recipe-1303275");

        let recipe = fake.client().recipes().get(argument).await.unwrap();

        assert_eq!(recipe["id"], 1_303_275, "{argument}");
        assert_eq!(body(&fake)["variables"], json!({"id": 1_303_275}));
    }
    let fake = answer("recipe-1303275");
    let recipe = fake.client().recipes().get("1303275").await.unwrap();
    assert!(recipe["ingredients"][0]["text"].is_string());
    assert!(recipe["preparation"]["steps"].is_array());
}

#[tokio::test]
async fn it_rejects_invalid_recipe_references_and_reports_unknown_recipes() {
    let fake = anonymous();
    for bad in [
        "",
        "0",
        "abc",
        "https://evil.example/allerhande/recept/R-R1",
        "/allerhande/recept/R-R12x",
        "/producten/1",
        "-5",
    ] {
        assert_reason(
            &fake.client().recipes().get(bad).await.unwrap_err(),
            Reason::InvalidArgument,
        );
    }
    assert_eq!(fake.transport().request_count(), 0);
    assert_reason(
        &null_root("recipe")
            .client()
            .recipes()
            .get("5")
            .await
            .unwrap_err(),
        Reason::NotFound,
    );
    assert_reason(
        &redacted().client().recipes().get("5").await.unwrap_err(),
        Reason::NotFound,
    );
}

#[tokio::test]
async fn it_reads_recipe_suggestions_related_and_product_recipes() {
    let fake = answer("recipeAutoSuggestions");
    let suggestions = fake.client().recipes().suggest("past").await.unwrap();
    assert_eq!(suggestions[0], "Pastadeeg maken");

    let fake = answer("recipesRelatedToRecipe");
    let related = fake.client().recipes().related(1_303_275).await.unwrap();
    assert_eq!(related[0]["id"], 1_201_352);
    assert_eq!(body(&fake)["variables"], json!({"recipeId": 1_303_275}));

    let fake = answer("recipeSuggestionsForProductId");
    let recipes = fake.client().recipes().for_product(1525).await.unwrap();
    assert_eq!(recipes.len(), 5);
}

#[tokio::test]
async fn it_maps_recipe_ingredients_to_products() {
    let fake = answer("recipeProductSuggestionsV2");

    let items = fake
        .client()
        .recipes()
        .ingredient_products(1_303_275, Some(8))
        .await
        .unwrap();

    assert!(items.iter().any(|i| i["productSuggestion"].is_null()));
    assert!(
        items
            .iter()
            .any(|i| i["productSuggestion"]["product"]["id"].is_u64())
    );
    assert_eq!(
        body(&fake)["variables"],
        json!({"o": {"recipeId": 1_303_275, "numberOfServings": 8}})
    );
    let fake = answer("recipeProductSuggestionsV2");
    fake.client()
        .recipes()
        .ingredient_products(5, None)
        .await
        .unwrap();
    assert_eq!(body(&fake)["variables"], json!({"o": {"recipeId": 5}}));
}

#[tokio::test]
async fn it_validates_recipe_operation_arguments() {
    let fake = anonymous();
    let recipes = fake.client().recipes();

    assert_reason(
        &recipes.suggest(" ").await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &recipes.suggest(&"x".repeat(201)).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &recipes.related(0).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &recipes.for_product(0).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &recipes.ingredient_products(0, None).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &recipes.ingredient_products(1, Some(0)).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &recipes.ingredient_products(1, Some(101)).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_eq!(fake.transport().request_count(), 0);
    let fake = anonymous();
    fake.push(graphql(&json!({"recipeAutoSuggestions": [1]})));
    assert_reason(
        &fake.client().recipes().suggest("x").await.unwrap_err(),
        Reason::InvalidResponse,
    );
}

#[tokio::test]
async fn it_reads_top_level_categories_and_the_tree() {
    let fake = answer("productTopLevelTaxonomies");
    let top = fake.client().categories().top_level().await.unwrap();
    assert_eq!(top.len(), 30);
    assert_eq!(
        query(&fake),
        "query TopLevelTaxonomies {\n  productTopLevelTaxonomies { id name slug }\n}"
    );

    let fake = answer("productTaxonomyById-6401");
    let tree = fake.client().categories().tree(6401).await.unwrap();
    assert_eq!(tree.len(), 156);
    assert_eq!(tree[0]["id"], 6401);
    assert!(tree[0]["children"][0].is_u64());

    let fake = answer("productTaxonomyByName-kaas");
    let kaas = fake.client().categories().by_name("kaas").await.unwrap();
    assert_eq!(kaas[0]["slug"], "kaas");
    assert_eq!(body(&fake)["variables"], json!({"slug": "kaas"}));

    let fake = answer("productTaxonomyPath");
    let path = fake
        .client()
        .categories()
        .path(&[129_400, 1525])
        .await
        .unwrap();
    assert_eq!(path[0]["id"], 6401);
    assert_eq!(
        body(&fake)["variables"],
        json!({"productIds": [129_400, 1525]})
    );
}

#[tokio::test]
async fn it_reports_unknown_categories_and_validates_arguments() {
    assert_reason(
        &null_root("productTaxonomyById")
            .client()
            .categories()
            .tree(1)
            .await
            .unwrap_err(),
        Reason::NotFound,
    );
    let empty = anonymous();
    empty.push(graphql(&json!({"productTaxonomyByName": []})));
    assert_reason(
        &empty.client().categories().by_name("x").await.unwrap_err(),
        Reason::NotFound,
    );
    let fake = anonymous();
    let categories = fake.client().categories();
    assert_reason(
        &categories.tree(0).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &categories.by_name(" ").await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &categories.path(&[]).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &categories.path(&[0]).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &categories.path(&[1; 21]).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &categories
            .products(0, &SearchOptions::new())
            .await
            .unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &categories
            .products(5, &SearchOptions::new().with_size(0))
            .await
            .unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_eq!(fake.transport().request_count(), 0);
}

#[tokio::test]
async fn it_lists_the_products_of_a_category_with_an_empty_query() {
    let fake = anonymous();
    fake.push(HttpResponse::new(200, fixture("category.json")));

    let page = fake
        .client()
        .categories()
        .products(6401, &SearchOptions::new().with_size(2))
        .await
        .unwrap();

    assert_ne!(page.products.len(), 0);
    let request = &fake.requests()[0];
    assert_eq!(request.query("taxonomyId").as_deref(), Some("6401"));
    assert_eq!(request.query("query").as_deref(), Some(""));
}

#[tokio::test]
async fn it_reads_bonus_promotions_and_categories() {
    let fake = answer("bonusPromotions");
    let promotions = fake
        .client()
        .bonus()
        .promotions(&BonusPromotionOptions::new())
        .await
        .unwrap();
    assert_eq!(promotions.len(), 15);
    assert_eq!(body(&fake)["variables"], json!({"i": {}}));
    assert!(query(&fake).starts_with("query BonusPromos"));

    let fake = answer("bonusPromotions-spotlight");
    fake.client()
        .bonus()
        .promotions(&BonusPromotionOptions::new().with_spotlight())
        .await
        .unwrap();
    assert_eq!(body(&fake)["variables"], json!({"i": {"spotlight": true}}));

    let fake = answer("bonusPromotions-group-821736");
    let group = fake
        .client()
        .bonus()
        .promotions(
            &BonusPromotionOptions::new()
                .with_group("821736")
                .with_period("2026-12-07", "2026-12-13")
                .with_promotion_type("NATIONAL"),
        )
        .await
        .unwrap();
    assert!(group[0]["products"].as_array().unwrap().len() > 1);
    assert!(query(&fake).starts_with("query BonusGroup"));
    assert_eq!(
        body(&fake)["variables"],
        json!({"i": {"id": "821736", "periodStart": "2026-12-07", "periodEnd": "2026-12-13", "promotionType": "NATIONAL"}})
    );

    let fake = answer("bonusCategories");
    let categories = fake.client().bonus().categories().await.unwrap();
    assert_eq!(categories[0]["id"], "groente-aardappelen");
}

#[tokio::test]
async fn it_validates_bonus_promotion_options() {
    let fake = anonymous();
    let bonus = fake.client().bonus();
    for options in [
        BonusPromotionOptions::new().with_group(" "),
        BonusPromotionOptions::new().with_period("2026-02-30", "2026-03-01"),
        BonusPromotionOptions::new().with_period("2026-12-13", "2026-12-07"),
        BonusPromotionOptions::new().with_promotion_type("national"),
        BonusPromotionOptions::new().with_promotion_type(""),
    ] {
        assert_reason(
            &bonus.promotions(&options).await.unwrap_err(),
            Reason::InvalidArgument,
        );
    }
    assert_eq!(fake.transport().request_count(), 0);
}

#[tokio::test]
async fn it_searches_stores_by_postal_code_and_location() {
    let fake = answer("storesSearch-postalcode");
    let stores = fake
        .client()
        .stores()
        .search(&StoreQuery::new().with_postal_code("1012 js").with_limit(3))
        .await
        .unwrap();
    assert!(stores["result"][0]["id"].is_u64());
    assert!(stores["pageInfo"]["total"].is_u64());
    assert_eq!(
        body(&fake)["variables"],
        json!({"f": {"postalCode": "1012JS"}, "l": 3, "s": 0})
    );

    let fake = answer("storesSearch-location");
    fake.client()
        .stores()
        .search(
            &StoreQuery::new()
                .with_location(52.0919, 5.1229)
                .with_limit(2)
                .with_start(2),
        )
        .await
        .unwrap();
    assert_eq!(
        body(&fake)["variables"],
        json!({"f": {"location": {"latitude": 52.0919, "longitude": 5.1229}}, "l": 2, "s": 2})
    );
}

#[tokio::test]
async fn it_reads_one_store_and_location_suggestions() {
    let fake = answer("storesInformation-5606");
    let store = fake.client().stores().get(5606).await.unwrap();
    assert_eq!(store["id"], 5606);

    let fake = answer("storesGeoLocationSuggestions");
    let places = fake
        .client()
        .stores()
        .suggest_locations("Utrecht")
        .await
        .unwrap();
    assert!(places[0]["geoLocation"]["latitude"].is_f64());

    assert_reason(
        &null_root("storesInformation")
            .client()
            .stores()
            .get(1)
            .await
            .unwrap_err(),
        Reason::NotFound,
    );
}

#[tokio::test]
async fn it_validates_store_arguments() {
    let fake = anonymous();
    let stores = fake.client().stores();
    for query in [
        StoreQuery::new(),
        StoreQuery::new()
            .with_postal_code("1012JS")
            .with_location(1.0, 1.0),
        StoreQuery::new().with_postal_code("0123AB"),
        StoreQuery::new().with_postal_code("1012J"),
        StoreQuery::new().with_postal_code("1012  JS"),
        StoreQuery::new().with_postal_code("10 12JS"),
        StoreQuery::new().with_postal_code("1012JS").with_limit(0),
        StoreQuery::new().with_postal_code("1012JS").with_limit(51),
        StoreQuery::new().with_location(91.0, 0.0),
        StoreQuery::new().with_location(0.0, 181.0),
        StoreQuery::new().with_location(f64::NAN, 0.0),
    ] {
        assert_reason(
            &stores.search(&query).await.unwrap_err(),
            Reason::InvalidArgument,
        );
    }
    assert_reason(&stores.get(0).await.unwrap_err(), Reason::InvalidArgument);
    assert_reason(
        &stores.suggest_locations(" ").await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_eq!(fake.transport().request_count(), 0);
}

#[tokio::test]
async fn it_checks_an_address_and_reads_delivery_slots_read_only() {
    let fake = answer("addressSearch");
    let found = fake
        .client()
        .delivery()
        .address("1506ma", 11, None)
        .await
        .unwrap();
    assert_eq!(found["isDeliveryAvailable"], true);
    assert_eq!(
        body(&fake)["variables"],
        json!({"a": {"postalCode": "1506MA", "houseNumber": 11, "countryCode": "NLD"}})
    );

    let fake = answer("orderDeliverySlots");
    let address = DeliveryAddress::new("1506 MA", 11, "ZAANDAM", "Provincialeweg")
        .with_house_number_extra("A");
    let days = fake.client().delivery().slots(&address).await.unwrap();
    assert!(days[0]["slots"].as_array().is_some());
    assert!(query(&fake).starts_with("query Slots"));
    assert!(!query(&fake).contains("mutation"));
    assert_eq!(
        body(&fake)["variables"],
        json!({"a": {"postalCode": "1506MA", "houseNumber": 11, "houseNumberExtra": "A", "city": "ZAANDAM", "street": "Provincialeweg", "countryCode": "NLD"}})
    );
}

#[tokio::test]
async fn it_validates_delivery_arguments() {
    let fake = anonymous();
    let delivery = fake.client().delivery();

    assert_reason(
        &delivery.address("1506", 11, None).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &delivery.address("1506MA", 0, None).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &delivery.address("1506MA", 1, Some(" ")).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    for address in [
        DeliveryAddress::new("bad", 1, "c", "s"),
        DeliveryAddress::new("1506MA", 0, "c", "s"),
        DeliveryAddress::new("1506MA", 1, " ", "s"),
        DeliveryAddress::new("1506MA", 1, "c", ""),
        DeliveryAddress::new("1506MA", 1, "c", "s").with_house_number_extra(""),
    ] {
        assert_reason(
            &delivery.slots(&address).await.unwrap_err(),
            Reason::InvalidArgument,
        );
    }
    assert_eq!(fake.transport().request_count(), 0);
}

#[tokio::test]
async fn it_suggests_search_terms() {
    let fake = answer("search-suggestions");

    let sections = fake.client().search().suggest("melk").await.unwrap();

    assert_eq!(sections[0]["label"], "Producten");
    assert_eq!(body(&fake)["variables"], json!({"query": "melk"}));
    assert_reason(
        &anonymous()
            .client()
            .search()
            .suggest(" ")
            .await
            .unwrap_err(),
        Reason::InvalidArgument,
    );
}

#[tokio::test]
async fn it_searches_products_with_facets() {
    let fake = answer("searchProducts-bonus");
    let options = SearchProductsOptions::new("kaas")
        .with_brand("old-amsterdam")
        .with_bonus_only()
        .with_nutri_scores(["a", "b", "c"])
        .with_diets(["vegetarisch"])
        .with_sort(SearchSort::PriceLowHigh)
        .with_page(1)
        .with_size(5);

    let result = fake.client().search().products(&options).await.unwrap();

    assert!(result["totalFound"].is_u64());
    assert!(result["products"][0]["priceV2"]["now"]["amount"].is_number());
    assert_eq!(
        body(&fake)["variables"],
        json!({"input": {"query": "kaas", "sortType": "PRICE_LOW_HIGH", "searchInput": {
        "page": {"number": 1, "size": 5},
        "facets": [
            {"label": "product.brand.name", "values": {"values": ["old-amsterdam"]}},
            {"label": "bonus", "values": {"values": [true]}},
            {"label": "product.properties.nutri-score", "values": {"values": ["a", "b", "c"]}},
            {"label": "product.properties.dieet", "values": {"values": ["vegetarisch"]}},
        ]}}})
    );
    let fake = answer("searchProducts-brand");
    fake.client()
        .search()
        .products(&SearchProductsOptions::new("kaas"))
        .await
        .unwrap();
    assert_eq!(
        body(&fake)["variables"],
        json!({"input": {"query": "kaas", "sortType": "RELEVANCE", "searchInput": {"page": {"number": 0, "size": 30}}}})
    );
}

#[tokio::test]
async fn it_validates_product_search_options() {
    let fake = anonymous();
    let search = fake.client().search();
    for options in [
        SearchProductsOptions::new(" "),
        SearchProductsOptions::new("x".repeat(201)),
        SearchProductsOptions::new("k").with_size(0),
        SearchProductsOptions::new("k").with_size(41),
        SearchProductsOptions::new("k").with_nutri_scores(["f"]),
        SearchProductsOptions::new("k").with_brand("Not A Slug"),
        SearchProductsOptions::new("k").with_diets(["A"]),
        SearchProductsOptions::new("k").with_nutri_scores(["a", "b", "c", "d", "e", "a"]),
    ] {
        assert_reason(
            &search.products(&options).await.unwrap_err(),
            Reason::InvalidArgument,
        );
    }
    assert_eq!(fake.transport().request_count(), 0);
}

#[tokio::test]
async fn it_reads_trade_items_cross_sells_alternatives_other_sorts_and_converts_ids() {
    let fake = answer("product-129400");
    let trade_item = fake
        .client()
        .products()
        .trade_item(129_400)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(trade_item["gtin"], "08710400388142");

    let fake = answer("product-582865");
    assert_eq!(
        fake.client().products().trade_item(582_865).await.unwrap(),
        None
    );

    let fake = answer("productCrossSellsV2");
    let sells = fake.client().products().cross_sells(129_400).await.unwrap();
    assert!(sells["products"][0]["id"].is_u64());
    assert_eq!(
        body(&fake)["variables"],
        json!({"productId": 129_400, "limit": 20, "offset": 0})
    );

    let fake = answer("productAlternatives");
    let alternatives = fake
        .client()
        .products()
        .alternatives(1525, 5)
        .await
        .unwrap();
    assert!(alternatives["products"].is_array());
    assert_eq!(
        body(&fake)["variables"],
        json!({"productId": 1525, "size": 5})
    );

    let fake = answer("productOtherSorts");
    let sorts = fake.client().products().other_sorts(1525).await.unwrap();
    assert_eq!(sorts[0]["id"], 594_895);

    let fake = anonymous();
    fake.push(graphql(&json!({"productConvertId": 129_400})));
    assert_eq!(
        fake.client().products().convert_id(571_118).await.unwrap(),
        129_400
    );
    assert_reason(
        &null_root("productConvertId")
            .client()
            .products()
            .convert_id(1)
            .await
            .unwrap_err(),
        Reason::NotFound,
    );
}

#[tokio::test]
async fn it_reports_unknown_products_for_trade_items_and_validates_ids() {
    assert_reason(
        &redacted()
            .client()
            .products()
            .trade_item(1)
            .await
            .unwrap_err(),
        Reason::NotFound,
    );
    let fake = anonymous();
    let products = fake.client().products();

    assert_reason(
        &products.trade_item(0).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &products.cross_sells(0).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &products.alternatives(0, 5).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &products.alternatives(1, 0).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &products.alternatives(1, 41).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &products.other_sorts(0).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &products.convert_id(0).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_eq!(fake.transport().request_count(), 0);
}

#[tokio::test]
async fn it_reports_graphql_failures_and_validation_errors_as_graphql() {
    let fake = anonymous();
    fake.push(HttpResponse::json(
        200,
        &json!({"data": null, "errors": [{"message": "Subgraph errors redacted"}]}),
    ));
    assert_reason(
        &fake.client().categories().top_level().await.unwrap_err(),
        Reason::Graphql,
    );

    let fake = anonymous();
    fake.push(HttpResponse::json(
        400,
        &json!({"errors": [{"message": "Unknown argument"}]}),
    ));
    let error = fake.client().search().suggest("x").await.unwrap_err();
    assert_reason(&error, Reason::Graphql);
    assert_eq!(error.status(), Some(400));
    assert_eq!(
        fake.transport().request_count(),
        1,
        "a validation error is not retried"
    );
}
