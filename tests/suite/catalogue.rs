//! Product search, detail, bulk fetch, pagination and the bonus resource.

use albert_heijn::support::HttpResponse;
use albert_heijn::testing::{FakeClient, ProductFactory, ProductPageFactory, START_TIME};
use albert_heijn::{Reason, SearchOptions, SortOrder};
use serde_json::{Value, json};

use super::common::{anonymous, assert_reason, graphql, json_fixture};

fn page_response(cards: &[Value], number: u64, total_pages: u64) -> Value {
    ProductPageFactory::response_json(cards, number, total_pages)
}

#[tokio::test]
async fn it_returns_product_cards_and_upstream_pagination() {
    let fake = FakeClient::new();
    fake.push_anonymous_token();
    fake.transport().push_json(&json_fixture("search.json"));

    let page = fake
        .client()
        .products()
        .search(&SearchOptions::new().with_query("melk").with_size(2))
        .await
        .unwrap();

    assert_eq!(page.number, 0);
    assert_eq!(page.total_pages, 455);
    assert_eq!(page.total_elements, 910);
    assert_eq!(page.products[0].id, 582_865);
    assert_eq!(page.products[0].price_cents, Some(510));
    assert!(page.has_next_page());
    assert!(
        page.products[0]
            .image_url
            .as_deref()
            .unwrap()
            .starts_with("https://static.ah.nl/")
    );
    assert_ne!(page.filters.len(), 0);
    assert_ne!(page.categories.len(), 0);
    let request = &fake.requests()[1];
    assert_eq!(request.path(), "/mobile-services/product/search/v2");
    assert_eq!(request.query("query").as_deref(), Some("melk"));
    assert_eq!(
        request.header("Authorization"),
        Some("Bearer anonymous-access")
    );
}

#[tokio::test]
async fn it_sends_all_search_parameters_in_order() {
    let fake = anonymous();
    fake.transport().push_json(&page_response(&[], 2, 3));
    let options = SearchOptions::new()
        .with_query("kaas")
        .with_page(2)
        .with_size(10)
        .with_taxonomy_id(6401)
        .with_sort(SortOrder::NutriScore)
        .with_brand("AH");

    let page = fake.client().products().search(&options).await.unwrap();

    assert!(!page.has_next_page());
    let pairs = fake.requests()[0].query_pairs();
    let expected = [
        ("query", "kaas"),
        ("page", "2"),
        ("size", "10"),
        ("sortOn", "NUTRISCORE"),
        ("taxonomyId", "6401"),
        ("brand", "AH"),
    ];
    assert_eq!(
        pairs,
        expected
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect::<Vec<_>>()
    );
}

#[tokio::test]
async fn it_validates_search_options_before_sending_anything() {
    let fake = anonymous();
    let invalid = [
        SearchOptions::new().with_query("x".repeat(201)),
        SearchOptions::new().with_size(0),
        SearchOptions::new().with_size(101),
        SearchOptions::new().with_taxonomy_id(0),
    ];
    for options in invalid {
        let error = fake.client().products().search(&options).await.unwrap_err();
        assert_reason(&error, Reason::InvalidArgument);
    }
    assert!(
        SearchOptions::new()
            .with_query("é".repeat(200))
            .validate()
            .is_ok()
    );
    assert_eq!(fake.transport().request_count(), 0);
}

#[test]
fn it_parses_and_prints_sort_orders() {
    for (text, sort) in [
        ("RELEVANCE", SortOrder::Relevance),
        ("PRICEHIGHLOW", SortOrder::PriceHighLow),
        ("PRICELOWHIGH", SortOrder::PriceLowHigh),
        ("TAXONOMY", SortOrder::Taxonomy),
        ("NUTRISCORE", SortOrder::NutriScore),
    ] {
        assert_eq!(text.parse::<SortOrder>().unwrap(), sort);
        assert_eq!(sort.to_string(), text);
    }
    assert_reason(
        &"price".parse::<SortOrder>().unwrap_err(),
        Reason::InvalidArgument,
    );
    let options = SearchOptions::new().with_brand("AH").with_taxonomy_id(5);
    assert_eq!(options.brand(), Some("AH"));
    assert_eq!(options.taxonomy_id(), Some(5));
    assert_eq!(options.page(), 0);
    assert_eq!(options.size(), 30);
    assert_eq!(options.query(), "");
    assert_eq!(options.sort(), SortOrder::Relevance);
}

#[tokio::test]
async fn it_returns_product_details_with_trade_item_through_graphql() {
    let fake = FakeClient::new();
    fake.push_anonymous_token();
    fake.push(HttpResponse::new(
        200,
        super::common::fixture("ah-2026-12/product-129400.json"),
    ));

    let product = fake.client().products().get(129_400).await.unwrap();

    assert_eq!(product.title, "AH Avocado eetrijp");
    assert_eq!(
        product.trade_item.as_ref().unwrap()["gtin"],
        "08710400388142"
    );
    assert_eq!(
        product.url(),
        "https://www.ah.nl/producten/product/wi129400"
    );
    let body = &fake.graphql_bodies()[0];
    assert!(body["query"].as_str().unwrap().starts_with(
        "query ProductDetail($productId: Int!) {\n  product(id: $productId) {\n    id hqId title"
    ));
    assert_eq!(body["variables"], json!({"productId": 129_400}));
    assert_eq!(fake.transport().request_count(), 2);
}

#[tokio::test]
async fn it_reports_an_unknown_product_as_not_found() {
    let fake = anonymous();
    fake.push(graphql(&json!({"product": null})));

    let error = fake.client().products().get(1).await.unwrap_err();

    assert_reason(&error, Reason::NotFound);
    assert!(!error.outcome_unknown());
}

#[tokio::test]
async fn it_rejects_a_missing_or_malformed_product() {
    for data in [
        json!({}),
        json!({"product": "x"}),
        json!({"product": {"id": 0, "title": "t"}}),
    ] {
        let fake = anonymous();
        fake.push(graphql(&data));

        let error = fake.client().products().get(1).await.unwrap_err();

        assert_reason(&error, Reason::InvalidResponse);
    }
}

#[tokio::test]
async fn it_rejects_a_zero_product_id_before_any_request() {
    let fake = anonymous();

    let error = fake.client().products().get(0).await.unwrap_err();

    assert_reason(&error, Reason::InvalidArgument);
    assert_eq!(fake.transport().request_count(), 0);
}

fn card(id: u64) -> Value {
    ProductFactory::card_json(id, &format!("Product {id}"), 1.5, false)
}

#[tokio::test]
async fn it_fetches_many_products_in_one_request_in_input_order_without_repeats() {
    let fake = anonymous();
    fake.transport()
        .push_json(&json!([card(5), card(3), card(9)]));

    let products = fake
        .client()
        .products()
        .many(&[5, 3, 5, 9, 3])
        .await
        .unwrap();

    let ids: Vec<u64> = products.iter().map(|p| p.id).collect();
    assert_eq!(ids, vec![5, 3, 9]);
    let request = &fake.requests()[0];
    assert_eq!(
        request.path(),
        "/mobile-services/product/search/v2/products"
    );
    let pairs: Vec<(String, String)> = [
        ("ids", "5"),
        ("ids", "3"),
        ("ids", "9"),
        ("sortOn", "INPUT_PRODUCT_IDS"),
    ]
    .iter()
    .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
    .collect();
    assert_eq!(request.query_pairs(), pairs);
    assert_eq!(fake.transport().request_count(), 1);
}

#[tokio::test]
async fn it_skips_unknown_ids_in_many() {
    let fake = anonymous();
    fake.transport().push_json(&json!([card(5)]));

    let products = fake.client().products().many(&[5, 404]).await.unwrap();

    assert_eq!(products.len(), 1);
}

#[tokio::test]
async fn it_validates_many_before_any_request() {
    let fake = anonymous();
    let too_many: Vec<u64> = (1..=21).collect();

    assert_reason(
        &fake.client().products().many(&too_many).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &fake.client().products().many(&[1, 0]).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_eq!(fake.transport().request_count(), 0);
    assert_eq!(fake.client().products().many(&[]).await.unwrap().len(), 0);
    assert_eq!(fake.transport().request_count(), 0);
}

#[tokio::test]
async fn it_rejects_a_malformed_many_response() {
    let fake = anonymous();
    fake.transport().push_json(&json!({"products": []}));

    let error = fake.client().products().many(&[1]).await.unwrap_err();

    assert_reason(&error, Reason::InvalidResponse);
}

#[tokio::test]
async fn it_reports_the_redacted_resolver_error_of_an_unknown_product_as_not_found() {
    let fake = anonymous();
    fake.push(HttpResponse::new(
        200,
        super::common::fixture("ah-2026-12/product-missing-error.json"),
    ));

    let error = fake.client().products().get(1).await.unwrap_err();

    assert_reason(&error, Reason::NotFound);
}

async fn collect(mut iter: albert_heijn::resources::ProductIter) -> Vec<Result<u64, Reason>> {
    let mut out = Vec::new();
    while let Some(item) = iter.next().await {
        out.push(item.map(|p| p.id).map_err(|e| e.reason()));
    }

    out
}

#[tokio::test]
async fn it_deduplicates_sponsored_products_and_filters_bonus_within_the_scan() {
    let fake = FakeClient::new();
    fake.push_anonymous_token();
    let first = ProductFactory::card_json(1, "Melk", 1.99, true);
    let second = ProductFactory::card_json(2, "Brood", 1.49, false);
    let third = ProductFactory::card_json(3, "Eieren", 2.59, true);
    fake.transport()
        .push_json(&page_response(&[first.clone(), second], 0, 2));
    fake.transport()
        .push_json(&page_response(&[first, third], 1, 2));

    let iter = fake
        .client()
        .products()
        .iterate(SearchOptions::new().with_size(2), 5, true)
        .unwrap();

    assert_eq!(collect(iter).await, vec![Ok(1), Ok(3)]);
    let requests = fake.requests();
    assert_eq!(requests.len(), 3);
    assert_eq!(requests[2].query("page").as_deref(), Some("1"));
}

#[tokio::test]
async fn it_stops_at_max_pages_the_last_page_and_empty_pages() {
    let fake = anonymous();
    let card = |id| ProductFactory::card_json(id, "P", 1.0, false);
    fake.transport().push_json(&page_response(&[card(1)], 0, 9));
    fake.transport().push_json(&page_response(&[card(2)], 1, 9));
    let iter = fake
        .client()
        .products()
        .iterate(SearchOptions::new(), 2, false)
        .unwrap();
    assert_eq!(collect(iter).await, vec![Ok(1), Ok(2)]);
    assert_eq!(fake.transport().request_count(), 2);

    let fake = anonymous();
    fake.transport().push_json(&page_response(&[card(1)], 0, 1));
    let iter = fake
        .client()
        .products()
        .iterate(SearchOptions::new(), 5, false)
        .unwrap();
    assert_eq!(collect(iter).await, vec![Ok(1)]);
    assert_eq!(fake.transport().request_count(), 1);

    let fake = anonymous();
    fake.transport().push_json(&page_response(&[], 0, 9));
    let iter = fake
        .client()
        .products()
        .iterate(SearchOptions::new(), 5, false)
        .unwrap();
    assert_eq!(collect(iter).await.len(), 0);
    assert_eq!(fake.transport().request_count(), 1);
}

#[tokio::test]
async fn it_starts_at_the_page_of_the_options_and_is_lazy() {
    let fake = anonymous();
    fake.transport().push_json(&page_response(
        &[ProductFactory::card_json(1, "P", 1.0, false)],
        4,
        5,
    ));

    let mut iter = fake
        .client()
        .products()
        .iterate(SearchOptions::new().with_page(4), 3, false)
        .unwrap();
    assert_eq!(fake.transport().request_count(), 0);
    assert_eq!(iter.next().await.unwrap().unwrap().id, 1);

    assert!(iter.next().await.is_none());
    assert_eq!(fake.requests()[0].query("page").as_deref(), Some("4"));
    assert!(format!("{iter:?}").contains("ProductIter"));
}

#[tokio::test]
async fn it_yields_an_error_once_and_then_ends() {
    let fake = anonymous();
    fake.transport().push_status(404);

    let iter = fake
        .client()
        .products()
        .iterate(SearchOptions::new(), 3, false)
        .unwrap();

    assert_eq!(collect(iter).await, vec![Err(Reason::NotFound)]);
}

#[tokio::test]
async fn it_validates_iteration_arguments_eagerly() {
    let fake = anonymous();
    let products = fake.client().products();

    assert!(products.iterate(SearchOptions::new(), 0, false).is_err());
    assert!(products.iterate(SearchOptions::new(), 101, false).is_err());
    assert!(
        products
            .iterate(SearchOptions::new().with_size(0), 1, false)
            .is_err()
    );
    assert!(products.iterate(SearchOptions::new(), 100, false).is_ok());
    assert_eq!(fake.transport().request_count(), 0);
}

#[tokio::test]
async fn it_rejects_malformed_search_responses() {
    let bad = [
        json!({"products": []}),
        json!({"page": {"number": 0, "size": 0, "totalElements": 0, "totalPages": 0}, "products": []}),
        json!({"page": {"number": 0, "size": 1, "totalElements": 0, "totalPages": 0}}),
        json!({"page": {"number": 0, "size": 1, "totalElements": 0, "totalPages": 0}, "products": [1]}),
        json!({"page": {"number": -1, "size": 1, "totalElements": 0, "totalPages": 0}, "products": []}),
        json!({"page": {"number": 0, "size": 1, "totalElements": 0, "totalPages": 0}, "products": [], "filters": "x"}),
        json!({"page": {"number": 0, "size": 1, "totalElements": 0, "totalPages": 0}, "products": [], "taxonomyNodes": [1]}),
    ];
    for body in bad {
        let fake = anonymous();
        fake.transport().push_json(&body);

        let error = fake
            .client()
            .products()
            .search(&SearchOptions::new())
            .await
            .unwrap_err();

        assert_reason(&error, Reason::InvalidResponse);
    }
}

#[tokio::test]
async fn it_reads_bonus_periods_and_sections() {
    let fake = anonymous();
    fake.transport().push_json(&json_fixture("bonus.json"));
    fake.transport()
        .push_json(&json!({"bonusGroups": [{"title": "Groente", "id": 77}]}));

    let periods = fake.client().bonus().periods().await.unwrap();
    let section = fake
        .client()
        .bonus()
        .section("Groente", Some("2026-09-14"))
        .await
        .unwrap();

    assert_eq!(periods[0]["bonusStartDate"], "2026-09-14");
    assert_eq!(section["bonusGroups"][0]["id"], 77);
    let request = &fake.requests()[1];
    assert_eq!(request.path(), "/mobile-services/bonuspage/v2/section");
    assert_eq!(
        request.query_pairs(),
        vec![
            ("application".to_owned(), "AHWEBSHOP".to_owned()),
            ("date".to_owned(), "2026-09-14".to_owned()),
            ("promotionType".to_owned(), "NATIONAL".to_owned()),
            ("category".to_owned(), "Groente".to_owned()),
        ]
    );
}

#[tokio::test]
async fn it_defaults_the_bonus_date_to_today_in_amsterdam() {
    let fake = anonymous();
    fake.clock().set_now(START_TIME + 11 * 3600);
    fake.push_anonymous_token();
    fake.transport().push_json(&json!({}));

    fake.client()
        .bonus()
        .section("Groente", None)
        .await
        .unwrap();

    assert_eq!(
        fake.requests()[1].query("date").as_deref(),
        Some("2026-09-15")
    );
}

#[tokio::test]
async fn it_validates_bonus_input_before_any_request() {
    let fake = anonymous();
    let bonus = fake.client().bonus();

    for (category, date) in [
        ("", Some("2026-09-14")),
        ("  ", Some("2026-09-14")),
        ("x", Some("2026-02-30")),
        ("x", Some("2026-9-1")),
        ("x", Some("tomorrow")),
    ] {
        assert_reason(
            &bonus.section(category, date).await.unwrap_err(),
            Reason::InvalidArgument,
        );
    }
    let long = "x".repeat(201);
    assert_reason(
        &bonus.section(&long, None).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_eq!(fake.transport().request_count(), 0);
}

#[tokio::test]
async fn it_rejects_malformed_bonus_responses() {
    let fake = anonymous();
    fake.transport().push_json(&json!({"periods": "x"}));
    fake.transport().push_json(&json!([1, 2]));

    assert_reason(
        &fake.client().bonus().periods().await.unwrap_err(),
        Reason::InvalidResponse,
    );
    assert_reason(
        &fake
            .client()
            .bonus()
            .section("x", Some("2026-09-14"))
            .await
            .unwrap_err(),
        Reason::InvalidResponse,
    );
}
