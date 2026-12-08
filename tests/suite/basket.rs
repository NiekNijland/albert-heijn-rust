//! Basket reads and writes, and order protection.

use std::sync::Arc;

use albert_heijn::Reason;
use albert_heijn::resources::{Basket, BasketItem};
use serde_json::{Value, json};

use super::common::{assert_reason, basket_data, graphql, member};

fn clean_basket() -> Value {
    json!({
        "summary": {"orderId": null, "state": null, "quantity": 0},
        "itemsInList": [],
        "itemsInOrder": null,
    })
}

fn basket_response(basket: &Value) -> albert_heijn::support::HttpResponse {
    graphql(&json!({ "basket": basket }))
}

#[tokio::test]
async fn it_reads_the_basket_with_the_member_bearer() {
    let (fake, client) = member();
    fake.push(basket_response(&clean_basket()));

    let basket = client.basket().get().await.unwrap();

    assert_eq!(basket["summary"]["quantity"], 0);
    let request = &fake.requests()[0];
    assert_eq!(
        request.header("Authorization"),
        Some("Bearer member-access")
    );
    let body = &fake.graphql_bodies()[0];
    assert!(
        body["query"]
            .as_str()
            .unwrap()
            .starts_with("query SdkBasket { basket {")
    );
}

#[tokio::test]
async fn it_requires_a_connected_member_for_the_basket() {
    let fake = albert_heijn::testing::FakeClient::new();

    let anonymous = fake.client().basket().get().await.unwrap_err();
    let unconnected = fake
        .client()
        .for_profile("nobody")
        .unwrap()
        .basket()
        .get()
        .await
        .unwrap_err();

    assert_reason(&anonymous, Reason::Authentication);
    assert_reason(&unconnected, Reason::Authentication);
    assert_eq!(fake.transport().request_count(), 0);
}

#[tokio::test]
async fn it_rejects_a_malformed_basket_read() {
    let (fake, client) = member();
    fake.push(graphql(&json!({"basket": null})));

    let error = client.basket().get().await.unwrap_err();

    assert_reason(&error, Reason::InvalidResponse);
    assert!(!error.outcome_unknown());
}

#[tokio::test]
async fn it_uses_distinct_operations_for_add_update_and_remove() {
    let (fake, client) = member();
    let result = clean_basket();
    fake.push(graphql(&basket_data("basketItemsAdd", &result)));
    fake.push(graphql(&basket_data("basketItemsUpdate", &result)));
    fake.push(graphql(&basket_data("basketItemsDelete", &result)));
    fake.push(graphql(&basket_data("basketItemsDelete", &result)));

    client.basket().add(7, 2).await.unwrap();
    client.basket().set_quantity(7, 5).await.unwrap();
    client.basket().remove(7).await.unwrap();
    client.basket().set_quantity(7, 0).await.unwrap();

    let bodies = fake.graphql_bodies();
    let query = |i: usize| bodies[i]["query"].as_str().unwrap().to_owned();
    assert!(query(0).contains("basketItemsAdd(items: $items)"));
    assert!(query(1).contains("basketItemsUpdate(items: $items)"));
    assert!(query(2).contains("mutation SdkBasketChange($items: [BasketDelete!]!)"));
    assert!(query(2).contains("basketItemsDelete(items: $items)"));
    assert_eq!(query(2), query(3));
    assert_eq!(
        bodies[0]["variables"],
        json!({"items": [{"id": 7, "quantity": 2, "description": null}]})
    );
    assert_eq!(
        bodies[1]["variables"],
        json!({"items": [{"id": 7, "quantity": 5, "description": null}]})
    );
    assert_eq!(
        bodies[2]["variables"],
        json!({"items": [{"id": 7, "description": null}]})
    );
}

#[tokio::test]
async fn it_adds_many_distinct_products_in_one_request() {
    let (fake, client) = member();
    fake.push(graphql(&basket_data("basketItemsAdd", &clean_basket())));

    client
        .basket()
        .add_many(&[BasketItem::new(1, 2), BasketItem::new(3, 99)])
        .await
        .unwrap();

    assert_eq!(fake.transport().request_count(), 1);
    assert_eq!(
        fake.graphql_bodies()[0]["variables"],
        json!({"items": [
            {"id": 1, "quantity": 2, "description": null},
            {"id": 3, "quantity": 99, "description": null},
        ]})
    );
}

#[tokio::test]
async fn it_rejects_invalid_batches_before_any_request() {
    let (fake, client) = member();
    let basket = client.basket();
    let fifty_one: Vec<BasketItem> = (1..=51).map(|id| BasketItem::new(id, 1)).collect();

    assert_reason(
        &basket.add_many(&[]).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &basket.add_many(&fifty_one).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &basket
            .add_many(&[BasketItem::new(1, 1), BasketItem::new(1, 2)])
            .await
            .unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &basket.add_many(&[BasketItem::new(0, 1)]).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &basket.add_many(&[BasketItem::new(1, 0)]).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &basket
            .add_many(&[BasketItem::new(1, 100)])
            .await
            .unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &basket.add(0, 1).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &basket.add(1, 0).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &basket.add(1, 100).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &basket.set_quantity(0, 1).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &basket.set_quantity(1, 100).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &basket.remove(0).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &basket.add_checked(0, 1).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &basket.set_quantity_checked(1, 100).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_eq!(fake.transport().request_count(), 0);
}

#[tokio::test]
async fn it_reports_an_unconfirmed_change_with_unknown_outcome() {
    let (fake, client) = member();
    fake.push(graphql(
        &json!({"basketItemsAdd": {"status": "FAILED", "errorMessage": "nope", "result": null}}),
    ));

    let error = client.basket().add(1, 1).await.unwrap_err();

    assert_reason(&error, Reason::MutationRejected);
    assert!(error.outcome_unknown());
    assert!(!error.message().contains("nope"));
}

#[tokio::test]
async fn it_marks_malformed_write_responses_as_unknown_and_never_replays() {
    let bodies = [
        json!({}),
        json!({"basketItemsAdd": "x"}),
        json!({"basketItemsAdd": {"status": "SUCCESS"}}),
        json!({"basketItemsAdd": {"status": "SUCCESS", "result": []}}),
    ];
    for data in bodies {
        let (fake, client) = member();
        fake.push(graphql(&data));

        let error = client.basket().add(1, 1).await.unwrap_err();

        assert!(error.outcome_unknown(), "{data}");
        assert!(
            matches!(
                error.reason(),
                Reason::InvalidResponse | Reason::MutationRejected
            ),
            "{data}"
        );
        assert_eq!(fake.transport().request_count(), 1);
    }
}

#[tokio::test]
async fn it_does_not_replay_a_write_after_a_server_error() {
    let (fake, client) = member();
    fake.transport().push_status(503);

    let error = client.basket().add(1, 1).await.unwrap_err();

    assert!(error.outcome_unknown());
    assert_eq!(fake.transport().request_count(), 1);
}

#[tokio::test]
async fn it_does_not_replay_a_write_after_a_connection_error() {
    let (fake, client) = member();
    fake.transport().push_error("connection reset");

    let error = client.basket().add(1, 1).await.unwrap_err();

    assert_reason(&error, Reason::Connection);
    assert!(error.outcome_unknown());
    assert_eq!(fake.transport().request_count(), 1);
}

#[tokio::test]
async fn it_changes_a_clean_basket_after_the_order_precheck() {
    let (fake, client) = member();
    fake.push(basket_response(&clean_basket()));
    fake.push(graphql(&basket_data("basketItemsAdd", &clean_basket())));
    fake.push(basket_response(&clean_basket()));
    fake.push(graphql(&basket_data("basketItemsUpdate", &clean_basket())));

    client.basket().add_checked(1, 1).await.unwrap();
    client.basket().set_quantity_checked(1, 3).await.unwrap();

    let bodies = fake.graphql_bodies();
    let starts = |i: usize, text: &str| bodies[i]["query"].as_str().unwrap().starts_with(text);
    assert!(starts(0, "query SdkBasket") && starts(2, "query SdkBasket"));
    assert!(starts(1, "mutation SdkBasketChange") && starts(3, "mutation SdkBasketChange"));
}

#[tokio::test]
async fn it_blocks_changes_to_a_basket_linked_to_an_order() {
    let linked = [
        json!({"summary": {"orderId": 5, "state": null}, "itemsInOrder": []}),
        json!({"summary": {"orderId": null, "state": "OPEN"}, "itemsInOrder": null}),
        json!({"summary": {"orderId": null, "state": null}, "itemsInOrder": [{"id": 1}]}),
        json!({"summary": {"state": null}, "itemsInOrder": null}),
        json!({"summary": {"orderId": null}, "itemsInOrder": null}),
    ];
    for basket in linked {
        let (fake, client) = member();
        fake.push(basket_response(&basket));

        let added = client.basket().add_checked(1, 1).await.unwrap_err();

        assert_reason(&added, Reason::OrderProtected);
        assert_eq!(
            fake.transport().request_count(),
            1,
            "no write after a blocked precheck: {basket}"
        );
    }
    let (fake, client) = member();
    fake.push(basket_response(
        &json!({"summary": {"orderId": 9, "state": "X"}, "itemsInOrder": null}),
    ));

    let updated = client
        .basket()
        .set_quantity_checked(1, 0)
        .await
        .unwrap_err();

    assert_reason(&updated, Reason::OrderProtected);
    assert_eq!(fake.transport().request_count(), 1);
}

#[test]
fn it_checks_the_order_context_of_a_basket_value() {
    let ok = |basket: Value| Basket::assert_no_order_context(&basket).is_ok();
    let reason = |basket: Value| {
        Basket::assert_no_order_context(&basket)
            .unwrap_err()
            .reason()
    };

    assert!(ok(
        json!({"summary": {"orderId": null, "state": null}, "itemsInOrder": null})
    ));
    assert!(ok(
        json!({"summary": {"orderId": null, "state": null}, "itemsInOrder": []})
    ));
    assert_eq!(
        reason(json!({"summary": {"orderId": null, "state": null}})),
        Reason::InvalidResponse
    );
    assert_eq!(
        reason(json!({"summary": {"orderId": 1, "state": null}, "itemsInOrder": null})),
        Reason::OrderProtected
    );
    assert_eq!(
        reason(json!({"summary": {"orderId": null, "state": "A"}, "itemsInOrder": []})),
        Reason::OrderProtected
    );
    assert_eq!(
        reason(json!({"summary": {}, "itemsInOrder": null})),
        Reason::OrderProtected
    );
    assert_eq!(
        reason(json!({"summary": {"orderId": null, "state": null}, "itemsInOrder": [{"id": 1}]})),
        Reason::OrderProtected
    );
    assert_eq!(reason(json!({})), Reason::InvalidResponse);
    assert_eq!(reason(json!({"summary": []})), Reason::InvalidResponse);
    assert_eq!(
        reason(json!({"summary": {"orderId": null, "state": null}, "itemsInOrder": "x"})),
        Reason::InvalidResponse
    );
}

struct Gate {
    entered: tokio::sync::Notify,
    release: tokio::sync::Notify,
}

impl albert_heijn::support::Transport for Gate {
    fn send(
        &self,
        _request: albert_heijn::support::HttpRequest,
    ) -> albert_heijn::support::BoxFuture<
        '_,
        Result<albert_heijn::support::HttpResponse, albert_heijn::support::TransportError>,
    > {
        Box::pin(async move {
            self.entered.notify_one();
            self.release.notified().await;

            Ok(albert_heijn::support::HttpResponse::json(
                200,
                &json!({"data": {"basket": clean_basket()}}),
            ))
        })
    }
}

#[tokio::test]
async fn it_fails_a_concurrent_checked_change_with_token_busy() {
    use albert_heijn::auth::{MemoryTokenStore, Profile};
    use albert_heijn::testing::{START_TIME, TokenSetFactory};

    let gate = Arc::new(Gate {
        entered: tokio::sync::Notify::new(),
        release: tokio::sync::Notify::new(),
    });
    let store = Arc::new(MemoryTokenStore::new());
    store.insert(
        &Profile::new("personal").unwrap(),
        TokenSetFactory::member(START_TIME),
    );
    let client = albert_heijn::AlbertHeijn::builder()
        .transport(Arc::<Gate>::clone(&gate))
        .token_store(Arc::<MemoryTokenStore>::clone(&store))
        .clock(Arc::new(albert_heijn::testing::FakeClock::starting_at(
            START_TIME,
        )))
        .build()
        .unwrap()
        .for_profile("personal")
        .unwrap();
    let first = client.clone();
    let running = tokio::spawn(async move { first.basket().add_checked(1, 1).await });
    gate.entered.notified().await;

    let error = client.basket().add_checked(2, 1).await.unwrap_err();
    let other = client
        .basket()
        .set_quantity_checked(2, 1)
        .await
        .unwrap_err();

    assert_reason(&error, Reason::TokenBusy);
    assert_reason(&other, Reason::TokenBusy);
    assert_eq!(
        error.message(),
        "Another cart operation is running. Read the basket before retrying."
    );
    gate.release.notify_one();
    drop(running);
}
