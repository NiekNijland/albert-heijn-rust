//! Favourites, receipts, profile, order summary.

use albert_heijn::Reason;
use serde_json::json;

use super::common::{assert_reason, graphql, member};

fn list(id: &str) -> serde_json::Value {
    json!({"id": id, "description": "Weekend", "totalSize": 1, "items": [{"id": "ITEM-7", "productId": 5, "quantity": 1}]})
}

#[tokio::test]
async fn it_lists_and_reads_favourite_lists() {
    let (fake, client) = member();
    fake.push(graphql(
        &json!({"favoriteListV2": [list("A-1"), list("B-2")]}),
    ));
    fake.push(graphql(&json!({"favoriteListV2": [list("ABC-1")]})));

    let all = client.favorites().all().await.unwrap();
    let one = client.favorites().get("abc-1").await.unwrap();

    assert_eq!(all.len(), 2);
    assert_eq!(one["items"][0]["id"], "ITEM-7");
    let bodies = fake.graphql_bodies();
    assert_eq!(bodies[0]["variables"], json!({"ids": []}));
    assert_eq!(bodies[1]["variables"], json!({"ids": ["ABC-1"]}));
}

#[tokio::test]
async fn it_reports_a_missing_favourite_list_as_not_found() {
    let (fake, client) = member();
    fake.push(graphql(&json!({"favoriteListV2": []})));

    let error = client.favorites().get("zzz").await.unwrap_err();

    assert_reason(&error, Reason::NotFound);
}

#[tokio::test]
async fn it_rejects_invalid_favourite_ids_and_inputs_before_any_request() {
    let (fake, client) = member();
    let favorites = client.favorites();
    let long = "A".repeat(101);

    for id in ["", "a b", "a_b", "é", long.as_str()] {
        assert_reason(
            &favorites.get(id).await.unwrap_err(),
            Reason::InvalidArgument,
        );
    }
    assert_reason(
        &favorites.create("  ").await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &favorites.create(&"x".repeat(101)).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &favorites.add_product("A-1", 0, 1).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &favorites.add_product("A-1", 1, 0).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &favorites.add_product("A-1", 1, 100).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &favorites.add_product("a b", 1, 1).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    let none = Vec::<&str>::new();
    assert_reason(
        &favorites.remove_items("A-1", &none).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &favorites.remove_items("A-1", &["a b"]).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    let fifty_one: Vec<String> = (0..51).map(|i| format!("ITEM-{i}")).collect();
    assert_reason(
        &favorites.remove_items("A-1", &fifty_one).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_eq!(fake.transport().request_count(), 0);
}

#[tokio::test]
async fn it_creates_a_list_adds_a_product_and_removes_items_in_three_requests() {
    let (fake, client) = member();
    fake.push(graphql(
        &json!({"favoriteListAddV2": {"status": "SUCCESS", "result": list("NEW-1")}}),
    ));
    fake.push(graphql(
        &json!({"favoriteListProductsAddV2": {"status": "SUCCESS"}}),
    ));
    fake.push(graphql(
        &json!({"favoriteListProductsDeleteV2": {"status": "SUCCESS"}}),
    ));

    let created = client.favorites().create("Weekend").await.unwrap();
    client.favorites().add_product("new-1", 5, 2).await.unwrap();
    client
        .favorites()
        .remove_items("new-1", &["item-7"])
        .await
        .unwrap();

    assert_eq!(created["id"], "NEW-1");
    let bodies = fake.graphql_bodies();
    assert_eq!(bodies.len(), 3);
    assert_eq!(bodies[0]["variables"], json!({"name": "Weekend"}));
    assert_eq!(
        bodies[1]["variables"],
        json!({"id": "NEW-1", "products": [{"productId": 5, "quantity": 2}]})
    );
    assert_eq!(
        bodies[2]["variables"],
        json!({"id": "NEW-1", "items": ["ITEM-7"]})
    );
}

#[tokio::test]
async fn it_marks_unconfirmed_and_malformed_favourite_writes_as_unknown_without_replay() {
    for data in [
        json!({"favoriteListAddV2": {"status": "FAILED"}}),
        json!({"favoriteListAddV2": {"status": "SUCCESS", "result": null}}),
        json!({"favoriteListAddV2": "x"}),
        json!({}),
    ] {
        let (fake, client) = member();
        fake.push(graphql(&data));

        let error = client.favorites().create("Weekend").await.unwrap_err();

        assert!(error.outcome_unknown(), "{data}");
        assert_eq!(fake.transport().request_count(), 1);
    }
    let (fake, client) = member();
    fake.push(graphql(
        &json!({"favoriteListProductsAddV2": {"status": "NOPE"}}),
    ));

    let error = client
        .favorites()
        .add_product("A-1", 1, 1)
        .await
        .unwrap_err();

    assert_reason(&error, Reason::MutationRejected);
    assert!(error.outcome_unknown());
}

#[tokio::test]
async fn it_reads_receipts_preserving_amounts_with_the_selected_profile() {
    let (fake, client) = member();
    fake.push(graphql(&json!({"posReceiptsPage": {"posReceipts": [
        {"id": "r1", "dateTime": "2026-09-01T10:00:00", "totalAmount": {"amount": 12.34}}
    ]}})));
    fake.push(graphql(
        &json!({"posReceiptDetails": {"id": "r1", "products": [], "discounts": []}}),
    ));

    let receipts = client.account().receipts(0, 20).await.unwrap();
    let receipt = client.account().receipt("r1").await.unwrap();

    assert_eq!(
        serde_json::to_string(&receipts[0]["totalAmount"]["amount"]).unwrap(),
        "12.34"
    );
    assert_eq!(receipt["id"], "r1");
    assert_eq!(
        fake.requests()[0].header("Authorization"),
        Some("Bearer member-access")
    );
    assert_eq!(
        fake.graphql_bodies()[0]["variables"],
        json!({"offset": 0, "limit": 20})
    );
}

#[tokio::test]
async fn it_validates_receipt_arguments_and_shapes() {
    let (fake, client) = member();

    assert_reason(
        &client.account().receipts(0, 0).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &client.account().receipts(0, 101).await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &client.account().receipt(" ").await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_reason(
        &client
            .account()
            .receipt(&"x".repeat(201))
            .await
            .unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_eq!(fake.transport().request_count(), 0);
    fake.push(graphql(&json!({"posReceiptsPage": {"posReceipts": "x"}})));
    assert_reason(
        &client.account().receipts(0, 1).await.unwrap_err(),
        Reason::InvalidResponse,
    );
    fake.push(graphql(&json!({"posReceiptDetails": null})));
    assert_reason(
        &client.account().receipt("r").await.unwrap_err(),
        Reason::InvalidResponse,
    );
}

#[tokio::test]
async fn it_reads_the_profile_and_the_active_order() {
    let (fake, client) = member();
    fake.push(graphql(
        &json!({"member": {"id": 1, "name": {"first": "A", "last": "B"}}}),
    ));
    fake.transport().push_json(&json!({"orders": []}));
    fake.transport().push_json(&json!([1]));

    let profile = client.account().profile().await.unwrap();
    let order = client.account().active_order().await.unwrap();
    let bad = client.account().active_order().await.unwrap_err();

    assert_eq!(profile["name"]["first"], "A");
    assert_eq!(order, json!({"orders": []}));
    assert_reason(&bad, Reason::InvalidResponse);
    let request = &fake.requests()[1];
    assert_eq!(request.path(), "/mobile-services/order/v1/summaries/active");
    assert_eq!(request.query("sortBy").as_deref(), Some("DEFAULT"));
}

#[tokio::test]
async fn it_requires_a_member_profile_for_account_data() {
    let fake = albert_heijn::testing::FakeClient::new();

    let error = fake.client().account().profile().await.unwrap_err();

    assert_reason(&error, Reason::Authentication);
    assert!(!error.outcome_unknown());
}
