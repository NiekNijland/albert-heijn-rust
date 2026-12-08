//! Shared helpers for the test modules.

use albert_heijn::auth::Profile;
use albert_heijn::support::HttpResponse;
use albert_heijn::testing::{FakeClient, START_TIME, TokenSetFactory, graphql_response};
use albert_heijn::{AlbertHeijn, Error, Reason};
use serde_json::{Value, json};

pub(crate) fn fixture(name: &str) -> String {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));

    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("fixture {path} must exist: {e}"))
}

pub(crate) fn json_fixture(name: &str) -> Value {
    serde_json::from_str(&fixture(name)).expect("fixture is valid JSON")
}

pub(crate) fn personal() -> Profile {
    Profile::new("personal").expect("valid profile")
}

/// A fake client whose anonymous profile already holds a usable token, so the first request is
/// the API request itself.
pub(crate) fn anonymous() -> FakeClient {
    let fake = FakeClient::new();
    fake.put_token(
        &Profile::anonymous(),
        TokenSetFactory::anonymous(START_TIME),
    );

    fake
}

/// A fake client and a client bound to a connected `personal` member profile.
pub(crate) fn member() -> (FakeClient, AlbertHeijn) {
    let fake = FakeClient::new();
    let client = fake.connect_member("personal").expect("valid profile");

    (fake, client)
}

pub(crate) fn graphql(data: &Value) -> HttpResponse {
    graphql_response(data)
}

pub(crate) fn basket_data(operation: &str, result: &Value) -> Value {
    json!({ operation: {"status": "SUCCESS", "result": result} })
}

pub(crate) fn assert_reason(error: &Error, reason: Reason) {
    assert_eq!(error.reason(), reason, "{error:?}");
}
