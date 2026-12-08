//! Retries, Retry-After, token refresh and write safety of the request pipeline.

use std::sync::Arc;
use std::time::Duration;

use albert_heijn::auth::Profile;
use albert_heijn::support::HttpResponse;
use albert_heijn::testing::{
    FakeClient, FakeTransport, START_TIME, TokenSetFactory, token_response,
};
use albert_heijn::{AlbertHeijn, Config, Reason, SearchOptions, TokenSet};
use serde_json::{Value, json};

use super::common::{anonymous, assert_reason, basket_data, graphql, member, personal};

fn periods() -> Value {
    json!({"periods": [{"bonusStartDate": "2026-09-14"}]})
}

fn rejection() -> HttpResponse {
    HttpResponse::json(
        200,
        &json!({"errors": [{"extensions": {"code": "UNAUTHENTICATED"}}]}),
    )
}

fn anonymous_with_attempts(attempts: u32) -> FakeClient {
    let fake = FakeClient::with_config(&Config::new().with_read_attempts(attempts)).unwrap();
    fake.put_token(
        &Profile::anonymous(),
        TokenSetFactory::anonymous(START_TIME),
    );

    fake
}

#[tokio::test]
async fn it_retries_a_transient_server_error_once_with_the_default_delay() {
    let fake = anonymous();
    fake.push(HttpResponse::json(503, &json!({})));
    fake.transport().push_json(&periods());

    let result = fake.client().bonus().periods().await.unwrap();

    assert_eq!(result.len(), 1);
    assert_eq!(fake.transport().request_count(), 2);
    assert_eq!(fake.clock().sleeps(), vec![Duration::from_secs(1)]);
}

#[tokio::test]
async fn it_sleeps_a_short_retry_after_and_retries() {
    let fake = anonymous();
    fake.push(HttpResponse::json(429, &json!({})).with_header("Retry-After", "2"));
    fake.transport().push_json(&periods());

    fake.client().bonus().periods().await.unwrap();

    assert_eq!(fake.clock().sleeps(), vec![Duration::from_secs(2)]);
}

#[tokio::test]
async fn it_backs_off_250_ms_times_the_attempt_after_connection_errors() {
    let fake = anonymous_with_attempts(3);
    fake.transport().push_error("connection reset");
    fake.transport().push_error("connection reset");
    fake.transport().push_json(&periods());

    fake.client().bonus().periods().await.unwrap();

    assert_eq!(
        fake.clock().sleeps(),
        vec![Duration::from_millis(250), Duration::from_millis(500)]
    );
    assert_eq!(fake.transport().request_count(), 3);
}

#[tokio::test]
async fn it_clamps_read_attempts_to_three() {
    let fake = anonymous_with_attempts(9);
    for _ in 0..5 {
        fake.transport().push_error("down");
    }

    let error = fake.client().bonus().periods().await.unwrap_err();

    assert_reason(&error, Reason::Connection);
    assert_eq!(fake.transport().request_count(), 3);
}

#[tokio::test]
async fn it_clamps_read_attempts_to_at_least_one() {
    let fake = anonymous_with_attempts(0);
    fake.transport().push_error("down");

    let error = fake.client().bonus().periods().await.unwrap_err();

    assert_reason(&error, Reason::Connection);
    assert_eq!(fake.transport().request_count(), 1);
    assert_eq!(fake.clock().sleeps().len(), 0);
}

#[tokio::test]
async fn it_reports_a_failed_read_as_connection_error_without_unknown_outcome() {
    let fake = anonymous();
    fake.transport().push_error("secret detail");
    fake.transport().push_error("secret detail");

    let error = fake.client().bonus().periods().await.unwrap_err();

    assert_reason(&error, Reason::Connection);
    assert!(!error.outcome_unknown());
    assert!(!error.to_string().contains("secret detail"));
}

#[tokio::test]
async fn it_never_replays_a_write_after_connection_loss() {
    let (fake, ah) = member();
    fake.transport().push_error("timeout");

    let error = ah.basket().add(129_400, 1).await.unwrap_err();

    assert_reason(&error, Reason::Connection);
    assert!(error.outcome_unknown());
    assert_eq!(fake.transport().request_count(), 1);
    assert_eq!(fake.clock().sleeps().len(), 0);
    assert!(!format!("{error:?}").contains("member-access"));
}

#[tokio::test]
async fn it_never_replays_a_write_after_a_server_error() {
    let (fake, ah) = member();
    fake.push(HttpResponse::json(503, &json!({})));

    let error = ah.basket().add(129_400, 1).await.unwrap_err();

    assert_reason(&error, Reason::Upstream);
    assert_eq!(error.status(), Some(503));
    assert!(error.outcome_unknown());
    assert_eq!(fake.transport().request_count(), 1);
    assert_eq!(fake.clock().sleeps().len(), 0);
}

#[tokio::test]
async fn it_does_not_flag_a_rate_limited_write_as_unknown() {
    let (fake, ah) = member();
    fake.push(HttpResponse::json(429, &json!({})).with_header("Retry-After", "1"));

    let error = ah.basket().add(129_400, 1).await.unwrap_err();

    assert_reason(&error, Reason::RateLimited);
    assert!(!error.outcome_unknown());
    assert_eq!(fake.transport().request_count(), 1);
    assert_eq!(fake.clock().sleeps().len(), 0);
}

#[tokio::test]
async fn it_returns_a_long_retry_after_without_sleeping_or_retrying() {
    let fake = anonymous();
    fake.push(HttpResponse::json(429, &json!({})).with_header("Retry-After", "120"));

    let error = fake.client().bonus().periods().await.unwrap_err();

    assert_reason(&error, Reason::RateLimited);
    assert_eq!(error.retry_after(), Some(120));
    assert_eq!(error.status(), Some(429));
    assert_eq!(fake.transport().request_count(), 1);
    assert_eq!(fake.clock().sleeps().len(), 0);
}

#[tokio::test]
async fn it_resolves_an_http_date_retry_after_with_the_injected_clock() {
    let fake = anonymous();
    fake.push(
        HttpResponse::json(429, &json!({}))
            .with_header("Retry-After", "Mon, 14 Sep 2026 12:02:00 GMT"),
    );

    let error = fake.client().bonus().periods().await.unwrap_err();

    assert_eq!(error.retry_after(), Some(120));
    assert_eq!(fake.transport().request_count(), 1);
    assert_eq!(fake.clock().sleeps().len(), 0);
}

#[tokio::test]
async fn it_maps_http_statuses_to_reasons() {
    for (status, reason) in [
        (403, Reason::AccessDenied),
        (404, Reason::NotFound),
        (418, Reason::Upstream),
        (302, Reason::Upstream),
    ] {
        let fake = anonymous();
        fake.push(HttpResponse::json(
            status,
            &json!({"secret": "private body"}),
        ));

        let error = fake.client().bonus().periods().await.unwrap_err();

        assert_reason(&error, reason);
        assert_eq!(error.status(), Some(status));
        assert_eq!(
            error.message(),
            format!("AH request failed (HTTP {status}).")
        );
        assert_eq!(fake.transport().request_count(), 1, "status {status}");
    }
}

#[tokio::test]
async fn it_stops_after_the_read_attempts_on_persistent_server_errors() {
    let fake = anonymous();
    fake.push(HttpResponse::json(500, &json!({})));
    fake.push(HttpResponse::json(500, &json!({})));

    let error = fake.client().bonus().periods().await.unwrap_err();

    assert_reason(&error, Reason::Upstream);
    assert!(!error.outcome_unknown());
    assert_eq!(fake.transport().request_count(), 2);
}

#[tokio::test]
async fn it_does_not_treat_html_with_a_success_status_as_api_data() {
    let fake = anonymous();
    fake.push(HttpResponse::new(200, "<html>Challenge</html>"));

    let error = fake.client().bonus().periods().await.unwrap_err();

    assert_reason(&error, Reason::InvalidResponse);
    assert_eq!(fake.transport().request_count(), 1);
}

#[tokio::test]
async fn it_rejects_scalar_json_bodies() {
    let fake = anonymous();
    fake.push(HttpResponse::new(200, "42"));

    let error = fake.client().bonus().periods().await.unwrap_err();

    assert_reason(&error, Reason::InvalidResponse);
}

#[tokio::test]
async fn it_treats_204_as_an_empty_object() {
    let (fake, ah) = member();
    fake.push(HttpResponse::new(204, ""));

    let order = ah.account().active_order().await.unwrap();

    assert_eq!(order, json!({}));
}

#[tokio::test]
async fn it_sends_the_documented_headers_and_query_string() {
    let (fake, ah) = member();
    fake.push(HttpResponse::json(200, &json!({"orderId": 1})));

    ah.account().active_order().await.unwrap();

    let request = fake.requests().remove(0);
    assert_eq!(request.method.as_str(), "GET");
    assert_eq!(
        request.url,
        "https://api.ah.nl/mobile-services/order/v1/summaries/active?sortBy=DEFAULT"
    );
    assert_eq!(request.header("Accept"), Some("application/json"));
    assert_eq!(request.header("Content-Type"), Some("application/json"));
    assert_eq!(request.header("User-Agent"), Some("Appie/9.28"));
    assert_eq!(request.header("x-application"), Some("AHWEBSHOP"));
    assert_eq!(
        request.header("Authorization"),
        Some("Bearer member-access")
    );
    assert_eq!(request.body, None);
    assert!(!format!("{request:?}").contains("member-access"));
}

#[tokio::test]
async fn it_encodes_query_parameters_with_rfc_3986() {
    let fake = anonymous();
    fake.push(HttpResponse::json(
        200,
        &json!({"page": {"number": 0, "size": 1, "totalElements": 0, "totalPages": 0}, "products": []}),
    ));
    let options = SearchOptions::new()
        .with_query("crème & fraîche")
        .with_size(1)
        .with_brand("Ben & Jerry's");

    fake.client().products().search(&options).await.unwrap();

    let request = fake.requests().remove(0);
    assert!(
        request.url.ends_with("?query=cr%C3%A8me%20%26%20fra%C3%AEche&page=0&size=1&sortOn=RELEVANCE&brand=Ben%20%26%20Jerry%27s"),
        "{}",
        request.url
    );
    assert_eq!(request.query("query").as_deref(), Some("crème & fraîche"));
    assert_eq!(request.query("missing"), None);
}

#[tokio::test]
async fn it_sends_graphql_with_empty_variables_as_an_object() {
    let (fake, ah) = member();
    fake.push(graphql(&json!({"member": {"id": 1}})));

    ah.account().profile().await.unwrap();

    let request = fake.requests().remove(0);
    assert_eq!(request.method.as_str(), "POST");
    assert_eq!(request.url, "https://api.ah.nl/graphql");
    let body = request.body.unwrap();
    assert!(body.contains(r#""variables":{}"#), "{body}");
    assert!(body.starts_with(r#"{"query":"#), "{body}");
}

#[tokio::test]
async fn it_refreshes_a_rejected_read_token_once() {
    let (fake, ah) = member();
    fake.put_token(
        &personal(),
        TokenSet::new("old", Some("refresh".to_owned()), START_TIME + 7200, true),
    );
    fake.push(HttpResponse::json(401, &json!({})));
    fake.push(token_response("new", None, 7200));
    fake.push(graphql(&json!({"member": {"id": 123}})));

    let profile = ah.account().profile().await.unwrap();

    assert_eq!(profile["id"], 123);
    let requests = fake.requests();
    assert_eq!(requests.len(), 3);
    assert_eq!(requests[2].header("Authorization"), Some("Bearer new"));
    assert_eq!(requests[1].json_body().unwrap()["refreshToken"], "refresh");
    let stored = fake.store().get_now(&personal()).unwrap();
    assert_eq!(stored.refresh_token(), Some("refresh"));
}

#[tokio::test]
async fn it_refreshes_a_graphql_authentication_error_on_reads_once() {
    let (fake, ah) = member();
    fake.push(rejection());
    fake.push(token_response("new", None, 7200));
    fake.push(graphql(&json!({"member": {"id": 123}})));

    assert_eq!(ah.account().profile().await.unwrap()["id"], 123);
    assert_eq!(fake.transport().request_count(), 3);
}

#[tokio::test]
async fn it_stops_after_one_refresh_on_repeated_graphql_rejections() {
    let (fake, ah) = member();
    fake.push(rejection());
    fake.push(token_response("new", None, 7200));
    fake.push(rejection());

    let error = ah.account().profile().await.unwrap_err();

    assert_reason(&error, Reason::Authentication);
    assert_eq!(fake.transport().request_count(), 3);
    assert!(
        !fake
            .store()
            .get_now(&personal())
            .unwrap()
            .usable(START_TIME)
    );
}

#[tokio::test]
async fn it_stops_after_one_refresh_on_repeated_http_401_for_reads() {
    let (fake, ah) = member();
    fake.push(HttpResponse::json(401, &json!({})));
    fake.push(token_response("new", None, 7200));
    fake.push(HttpResponse::json(401, &json!({})));

    let error = ah.account().profile().await.unwrap_err();

    assert_reason(&error, Reason::Authentication);
    assert_eq!(error.status(), Some(401));
    assert_eq!(fake.transport().request_count(), 3);
}

async fn rejected_mutation_refreshes_on_the_next_call(status: u16) {
    let (fake, ah) = member();
    fake.push(HttpResponse::json(
        status,
        &json!({"errors": [{"extensions": {"code": "UNAUTHENTICATED"}}]}),
    ));
    let basket = ah.basket();

    let error = basket.add(129_400, 1).await.unwrap_err();

    assert_reason(&error, Reason::Authentication);
    assert_eq!(fake.transport().request_count(), 1);
    assert!(
        !fake
            .store()
            .get_now(&personal())
            .unwrap()
            .usable(START_TIME)
    );

    fake.push(token_response("new", None, 7200));
    fake.push(graphql(&basket_data(
        "basketItemsAdd",
        &json!({"itemsInList": []}),
    )));
    let result = basket.add(129_400, 1).await.unwrap();

    assert_eq!(result["itemsInList"], json!([]));
    assert_eq!(fake.transport().request_count(), 3);
}

#[tokio::test]
async fn it_refreshes_after_a_http_rejected_mutation_only_on_the_next_call() {
    rejected_mutation_refreshes_on_the_next_call(401).await;
}

#[tokio::test]
async fn it_refreshes_after_a_graphql_rejected_mutation_only_on_the_next_call() {
    rejected_mutation_refreshes_on_the_next_call(200).await;
}

#[tokio::test(start_paused = true)]
async fn it_aborts_a_pending_sleep_when_the_future_is_dropped() {
    let transport = Arc::new(FakeTransport::new());
    let ah = AlbertHeijn::builder()
        .transport(Arc::<FakeTransport>::clone(&transport))
        .build()
        .unwrap();
    transport.push(token_response("anonymous", None, 7200));
    transport.push_status(503);
    transport.push_json(&periods());

    let outcome = tokio::time::timeout(Duration::from_millis(100), ah.bonus().periods()).await;

    assert!(outcome.is_err(), "the one second sleep must be cancelled");
    assert_eq!(transport.request_count(), 2);
}
