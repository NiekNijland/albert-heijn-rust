//! The testing feature: fake transport, clock, fetcher and factories.

use std::time::Duration;

use albert_heijn::support::{Clock, Transport};
use albert_heijn::support::{HttpRequest, HttpResponse, Method};
use albert_heijn::testing::{
    FakeClock, FakeTransport, ProductFactory, ProductPageFactory, TokenSetFactory, fixtures,
    graphql_response, token_response,
};
use albert_heijn::{Reason, SearchOptions};
use serde_json::json;

use super::common::{anonymous, assert_reason};

fn request() -> HttpRequest {
    HttpRequest {
        method: Method::Get,
        url: "https://api.ah.nl/mobile-services/x?a=1&b=two%20words".to_owned(),
        headers: vec![("Authorization".to_owned(), "Bearer secret".to_owned())],
        body: Some(r#"{"k":1}"#.to_owned()),
    }
}

#[tokio::test]
async fn it_replays_the_queue_and_fails_loudly_when_exhausted() {
    let transport = FakeTransport::new();
    transport.push_status(204);
    transport.push_error("reset");
    transport
        .push_responder(|request| Ok(HttpResponse::json(200, &json!({"path": request.path()}))));

    assert_eq!(transport.send(request()).await.unwrap().status, 204);
    assert!(transport.send(request()).await.is_err());
    assert_eq!(
        transport.send(request()).await.unwrap().body,
        r#"{"path":"/mobile-services/x"}"#
    );
    assert_eq!(transport.remaining(), 0);
    assert!(transport.send(request()).await.is_err());
    assert_eq!(transport.request_count(), 4);
    assert!(format!("{transport:?}").contains("FakeTransport"));
}

#[test]
fn it_exposes_request_details_without_leaking_header_values() {
    let request = request();

    assert_eq!(request.path(), "/mobile-services/x");
    assert_eq!(request.query("b").as_deref(), Some("two words"));
    assert_eq!(request.query("missing"), None);
    assert_eq!(request.header("authorization"), Some("Bearer secret"));
    assert_eq!(request.json_body(), Some(json!({"k": 1})));
    let debug = format!("{request:?}");
    assert!(!debug.contains("secret"));
}

#[tokio::test]
async fn it_records_sleeps_and_advances_time() {
    let clock = FakeClock::starting_at(100);

    clock.sleep(Duration::from_secs(3)).await;
    clock.sleep(Duration::from_millis(250)).await;
    clock.advance(10);

    assert_eq!(
        clock.sleeps(),
        vec![Duration::from_secs(3), Duration::from_millis(250)]
    );
    assert_eq!(clock.now(), 113);
    clock.set_now(5);
    assert_eq!(clock.now(), 5);
    assert_eq!(FakeClock::new().now(), 0);
}

#[test]
fn it_builds_products_pages_and_tokens() {
    let product = ProductFactory::with(9, "Kaas", 450);
    let page = ProductPageFactory::make(vec![product.clone()], 0, 3);

    assert_eq!(product.price_cents, Some(450));
    assert_eq!(ProductFactory::make().id, 129_400);
    assert!(page.has_next_page());
    assert!(!ProductPageFactory::make(vec![product], 2, 3).has_next_page());
    assert!(TokenSetFactory::member(1000).usable(1000));
    assert!(!TokenSetFactory::expired_member().usable(1000));
    assert!(TokenSetFactory::anonymous(1000).refresh_token().is_none());
    assert_eq!(token_response("a", Some("r"), 60).status, 200);
    assert_eq!(
        graphql_response(&json!({"x": 1})).body,
        r#"{"data":{"x":1}}"#
    );
}

#[test]
fn it_embeds_the_fixtures() {
    for body in [
        fixtures::search_json(),
        fixtures::category_json(),
        fixtures::product_graphql_json(),
        fixtures::bonus_json(),
        fixtures::recipe_json(),
    ] {
        assert!(serde_json::from_str::<serde_json::Value>(body).is_ok());
    }
    assert!(fixtures::capture("recipe-1303275.json").is_some());
    assert!(fixtures::capture("nope.json").is_none());
}

#[tokio::test]
async fn it_lets_consumers_drive_the_full_pipeline() {
    let fake = anonymous();
    fake.transport()
        .push_json(&ProductPageFactory::response_json(
            &[ProductFactory::card_json(1, "Melk", 1.99, false)],
            0,
            1,
        ));

    let page = fake
        .client()
        .products()
        .search(&SearchOptions::new())
        .await
        .unwrap();

    assert_eq!(page.products[0].price_cents, Some(199));
    assert_eq!(
        fake.paths(),
        vec!["/mobile-services/product/search/v2".to_owned()]
    );
    assert!(format!("{fake:?}").contains("FakeClient"));
    let empty = fake
        .client()
        .products()
        .search(&SearchOptions::new())
        .await
        .unwrap_err();
    assert_reason(&empty, Reason::Connection);
}
