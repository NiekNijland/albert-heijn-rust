//! Login, refresh, logout, profile isolation and the profile lock.

use std::sync::{Arc, Mutex};

use albert_heijn::auth::{LockRelease, Locker, MemoryTokenStore, Profile, TokenStore};
use albert_heijn::support::{BoxFuture, HttpResponse};
use albert_heijn::testing::{
    FakeClient, FakeTransport, START_TIME, TokenSetFactory, token_response,
};
use albert_heijn::{AlbertHeijn, Reason, Result, TokenSet};
use serde_json::json;

use super::common::{anonymous, assert_reason, member, personal};

#[test]
fn it_validates_profile_names() {
    for valid in ["a", "personal", "A_b-9", &"x".repeat(64)] {
        assert!(Profile::new(valid).is_ok(), "{valid}");
    }
    for invalid in [
        "",
        "has space",
        "dot.dot",
        "über",
        "line\n",
        &"x".repeat(65),
    ] {
        let error = Profile::new(invalid).unwrap_err();
        assert_reason(&error, Reason::InvalidArgument);
    }
    assert!(Profile::anonymous().is_anonymous());
    assert_eq!("work".parse::<Profile>().unwrap().to_string(), "work");
}

#[tokio::test]
async fn it_rejects_an_invalid_profile_for_a_new_client() {
    let fake = FakeClient::new();

    let error = fake.client().for_profile("not valid").unwrap_err();

    assert_reason(&error, Reason::InvalidArgument);
    assert_eq!(fake.client().profile().as_str(), "anonymous");
    assert_eq!(
        fake.client()
            .for_profile("work")
            .unwrap()
            .profile()
            .as_str(),
        "work"
    );
}

#[test]
fn it_never_shows_secrets_in_debug_or_json() {
    let token = TokenSet::new("alice-secret", Some("alice-refresh".to_owned()), 1000, true);

    let debug = format!("{token:?}");
    let json = serde_json::to_string(&token).unwrap();

    for output in [debug, json] {
        assert!(!output.contains("alice-secret"), "{output}");
        assert!(!output.contains("alice-refresh"), "{output}");
        assert!(output.contains("[redacted]"), "{output}");
    }
}

#[tokio::test]
async fn it_keeps_profiles_isolated_in_the_store() {
    let store = MemoryTokenStore::new();
    let alice = Profile::new("alice").unwrap();
    let bob = Profile::new("bob").unwrap();
    store
        .put(&alice, TokenSet::new("alice-secret", None, 1000, true))
        .await
        .unwrap();
    store
        .put(&bob, TokenSet::new("bob-secret", None, 1000, true))
        .await
        .unwrap();

    assert_eq!(
        store.get(&alice).await.unwrap().unwrap().access_token(),
        "alice-secret"
    );
    assert_eq!(
        store.get(&bob).await.unwrap().unwrap().access_token(),
        "bob-secret"
    );
    assert!(store.get(&Profile::anonymous()).await.unwrap().is_none());
    store.forget(&alice).await.unwrap();
    assert!(store.get(&alice).await.unwrap().is_none());
    assert!(store.get(&bob).await.unwrap().is_some());
}

#[tokio::test]
async fn it_rotates_expired_member_tokens_and_keeps_them_authenticated() {
    let fake = FakeClient::new();
    fake.put_token(&personal(), TokenSetFactory::expired_member());
    fake.push(token_response("new-access", Some("rotated-refresh"), 7200));
    let ah = fake.client().for_profile("personal").unwrap();

    let token = ah.auth().token(&personal(), true).await.unwrap();

    assert_eq!(token.access_token(), "new-access");
    assert_eq!(token.expires_at(), START_TIME + 7200);
    assert!(token.authenticated());
    let stored = fake.store().get_now(&personal()).unwrap();
    assert_eq!(stored.refresh_token(), Some("rotated-refresh"));
    assert_eq!(
        fake.requests()[0].json_body().unwrap()["refreshToken"],
        "member-refresh"
    );
    assert_eq!(
        fake.requests()[0].json_body().unwrap()["clientId"],
        "appie-ios"
    );
    assert_eq!(
        ah.auth()
            .token(&personal(), true)
            .await
            .unwrap()
            .access_token(),
        "new-access"
    );
    assert_eq!(fake.transport().request_count(), 1);
}

#[tokio::test]
async fn it_keeps_the_previous_refresh_token_when_the_response_has_none() {
    let fake = FakeClient::new();
    fake.put_token(&personal(), TokenSetFactory::expired_member());
    fake.push(token_response("new-access", None, 7200));

    fake.client().auth().token(&personal(), true).await.unwrap();

    let stored = fake.store().get_now(&personal()).unwrap();
    assert_eq!(stored.refresh_token(), Some("member-refresh"));
}

#[tokio::test]
async fn it_does_not_downgrade_to_anonymous_or_delete_credentials_when_refresh_fails() {
    let fake = FakeClient::new();
    fake.put_token(&personal(), TokenSetFactory::expired_member());
    fake.push(HttpResponse::json(
        401,
        &json!({"secret": "should-not-be-in-errors"}),
    ));

    let error = fake
        .client()
        .auth()
        .token(&personal(), true)
        .await
        .unwrap_err();

    assert_reason(&error, Reason::Authentication);
    assert!(!error.to_string().contains("should-not-be-in-errors"));
    assert_eq!(
        fake.store().get_now(&personal()).unwrap().refresh_token(),
        Some("member-refresh")
    );
    assert_eq!(fake.transport().request_count(), 1);
}

#[tokio::test]
async fn it_fails_without_a_refresh_token() {
    let fake = FakeClient::new();
    fake.put_token(&personal(), TokenSet::new("old", None, 0, true));

    let error = fake
        .client()
        .auth()
        .token(&personal(), true)
        .await
        .unwrap_err();

    assert_reason(&error, Reason::Authentication);
    assert_eq!(
        error.message(),
        "AH credentials expired. Reconnect this profile."
    );
    assert_eq!(fake.transport().request_count(), 0);
}

#[tokio::test]
async fn it_blocks_anonymous_and_unconnected_profiles_from_mutating_baskets() {
    for profile in ["anonymous", "missing-account"] {
        let fake = FakeClient::new();
        let ah = fake.client().for_profile(profile).unwrap();

        let error = ah.basket().add(129_400, 1).await.unwrap_err();

        assert_reason(&error, Reason::Authentication);
        assert_eq!(fake.transport().request_count(), 0, "{profile}");
        assert!(!error.outcome_unknown());
    }
}

#[tokio::test]
async fn it_does_not_use_an_anonymous_token_for_a_member_profile() {
    let fake = FakeClient::new();
    fake.put_token(&personal(), TokenSetFactory::anonymous(START_TIME));

    let error = fake
        .client()
        .auth()
        .token(&personal(), false)
        .await
        .unwrap_err();

    assert_reason(&error, Reason::Authentication);
    assert_eq!(fake.transport().request_count(), 0);
}

#[tokio::test]
async fn it_stores_member_tokens_on_login_and_logout_only_removes_the_selected_profile() {
    let fake = FakeClient::new();
    fake.put_token(
        &Profile::new("other").unwrap(),
        TokenSetFactory::member(START_TIME),
    );
    fake.push(token_response("member", Some("refresh"), 7200));

    fake.client()
        .auth()
        .login("personal", "one-time-code")
        .await
        .unwrap();

    let stored = fake.store().get_now(&personal()).unwrap();
    assert!(stored.authenticated());
    assert_eq!(stored.access_token(), "member");
    let body = fake.requests()[0].json_body().unwrap();
    assert_eq!(body["code"], "one-time-code");
    assert_eq!(body["clientId"], "appie-ios");
    assert_eq!(fake.requests()[0].path(), "/mobile-auth/v1/auth/token");
    assert_eq!(fake.requests()[0].header("Authorization"), None);

    fake.client().auth().logout("personal").await.unwrap();

    assert!(fake.store().get_now(&personal()).is_none());
    assert!(
        fake.store()
            .get_now(&Profile::new("other").unwrap())
            .is_some()
    );
}

#[tokio::test]
async fn it_imports_a_refresh_token() {
    let fake = FakeClient::new();
    fake.push(token_response("imported", Some("next-refresh"), 7200));

    fake.client()
        .auth()
        .import_refresh_token("personal", "refresh-from-user")
        .await
        .unwrap();

    let body = fake.requests()[0].json_body().unwrap();
    assert_eq!(body["refreshToken"], "refresh-from-user");
    assert_eq!(
        fake.requests()[0].path(),
        "/mobile-auth/v1/auth/token/refresh"
    );
    let stored = fake.store().get_now(&personal()).unwrap();
    assert_eq!(stored.access_token(), "imported");
    assert_eq!(stored.refresh_token(), Some("next-refresh"));
    assert!(stored.authenticated());
}

#[tokio::test]
async fn it_validates_login_input_before_any_request() {
    let fake = FakeClient::new();
    let auth = fake.client().auth();

    for (profile, code) in [
        ("anonymous", "code"),
        ("bad name", "code"),
        ("personal", ""),
        ("personal", "   "),
        ("personal", "appie://login-exit?code=abc"),
    ] {
        let error = auth.login(profile, code).await.unwrap_err();
        assert_reason(&error, Reason::InvalidArgument);
    }
    for (profile, token) in [("anonymous", "t"), ("bad name", "t"), ("personal", " ")] {
        let error = auth.import_refresh_token(profile, token).await.unwrap_err();
        assert_reason(&error, Reason::InvalidArgument);
    }
    assert_reason(
        &auth.logout("bad name").await.unwrap_err(),
        Reason::InvalidArgument,
    );
    assert_eq!(fake.transport().request_count(), 0);
}

#[tokio::test]
async fn it_does_not_expire_a_newer_token_on_a_late_rejection() {
    let fake = FakeClient::new();
    fake.put_token(&personal(), TokenSetFactory::member(START_TIME));

    fake.client()
        .auth()
        .invalidate(&personal(), "old")
        .await
        .unwrap();
    assert!(
        fake.store()
            .get_now(&personal())
            .unwrap()
            .usable(START_TIME)
    );

    fake.client()
        .auth()
        .invalidate(&personal(), "member-access")
        .await
        .unwrap();
    assert!(
        !fake
            .store()
            .get_now(&personal())
            .unwrap()
            .usable(START_TIME)
    );
    fake.client()
        .auth()
        .invalidate(&Profile::new("nobody").unwrap(), "x")
        .await
        .unwrap();
}

#[test]
fn it_builds_the_login_url_with_rfc_3986_encoding() {
    let fake = FakeClient::new();

    assert_eq!(
        fake.client().auth().login_url(),
        "https://login.ah.nl/login?client_id=appie-ios&response_type=code&redirect_uri=appie%3A%2F%2Flogin-exit"
    );
    let custom =
        FakeClient::with_config(&albert_heijn::Config::new().with_client_id("a b&c")).unwrap();
    assert!(
        custom
            .client()
            .auth()
            .login_url()
            .contains("client_id=a%20b%26c&")
    );
}

#[tokio::test]
async fn it_fetches_an_anonymous_token_once_and_reuses_it() {
    let fake = FakeClient::new();
    fake.push_anonymous_token();
    fake.transport().push_json(&json!({"periods": []}));
    fake.transport().push_json(&json!({"periods": []}));

    fake.client().bonus().periods().await.unwrap();
    fake.client().bonus().periods().await.unwrap();

    let paths = fake.paths();
    assert_eq!(
        paths,
        vec![
            "/mobile-auth/v1/auth/token/anonymous",
            "/mobile-services/bonuspage/v3/metadata",
            "/mobile-services/bonuspage/v3/metadata"
        ]
    );
    assert_eq!(
        fake.requests()[0].json_body().unwrap(),
        json!({"clientId": "appie-ios"})
    );
    assert_eq!(
        fake.requests()[1].header("Authorization"),
        Some("Bearer anonymous-access")
    );
}

#[tokio::test]
async fn it_reacquires_an_anonymous_token_that_expires_within_a_minute() {
    let fake = FakeClient::new();
    fake.put_token(
        &Profile::anonymous(),
        TokenSet::new("short", None, START_TIME + 60, false),
    );
    fake.push_anonymous_token();
    fake.transport().push_json(&json!({"periods": []}));

    fake.client().bonus().periods().await.unwrap();

    assert_eq!(
        fake.requests()[1].header("Authorization"),
        Some("Bearer anonymous-access")
    );
}

#[tokio::test]
async fn it_does_not_report_an_unknown_cart_outcome_when_the_token_refresh_fails() {
    let cases = [
        (token_response_null(), Reason::InvalidResponse, None),
        (
            HttpResponse::json(503, &json!({})),
            Reason::Upstream,
            Some(503),
        ),
    ];
    for (response, reason, status) in cases {
        let fake = FakeClient::new();
        fake.put_token(&personal(), TokenSetFactory::expired_member());
        fake.push(response);

        let error = fake
            .client()
            .for_profile("personal")
            .unwrap()
            .basket()
            .add(129_400, 1)
            .await
            .unwrap_err();

        assert_reason(&error, reason);
        assert_eq!(error.status(), status);
        assert!(!error.outcome_unknown());
        assert_eq!(fake.transport().request_count(), 1);
    }
}

fn token_response_null() -> HttpResponse {
    HttpResponse::json(200, &json!({"access_token": null, "expires_in": 7200}))
}

#[tokio::test]
async fn it_does_not_report_an_unknown_cart_outcome_when_the_refresh_connection_fails() {
    let fake = FakeClient::new();
    fake.put_token(&personal(), TokenSetFactory::expired_member());
    fake.transport().push_error("down");

    let error = fake
        .client()
        .for_profile("personal")
        .unwrap()
        .basket()
        .add(129_400, 1)
        .await
        .unwrap_err();

    assert_reason(&error, Reason::Connection);
    assert!(!error.outcome_unknown());
    assert_eq!(fake.transport().request_count(), 1);
    assert!(fake.paths().iter().all(|path| path != "/graphql"));
}

#[tokio::test]
async fn it_rejects_malformed_token_responses() {
    let bad = [
        json!({"access_token": "a"}),
        json!({"access_token": "a", "expires_in": 0}),
        json!({"access_token": "a", "expires_in": 7200.5}),
        json!({"access_token": "a", "expires_in": "7200"}),
        json!({"access_token": "a", "expires_in": 7200, "refresh_token": 5}),
        json!({"access_token": 5, "expires_in": 7200}),
        json!({"access_token": "a", "expires_in": i64::MAX}),
    ];
    for body in bad {
        let fake = FakeClient::new();
        fake.push(HttpResponse::json(200, &body));

        let error = fake.client().bonus().periods().await.unwrap_err();

        assert_reason(&error, Reason::InvalidResponse);
        assert!(!error.outcome_unknown());
    }
}

struct StuckStore;

impl TokenStore for StuckStore {
    fn get<'a>(&'a self, _profile: &'a Profile) -> BoxFuture<'a, Result<Option<TokenSet>>> {
        Box::pin(std::future::pending())
    }

    fn put<'a>(&'a self, _profile: &'a Profile, _token: TokenSet) -> BoxFuture<'a, Result<()>> {
        Box::pin(async { Ok(()) })
    }

    fn forget<'a>(&'a self, _profile: &'a Profile) -> BoxFuture<'a, Result<()>> {
        Box::pin(async { Ok(()) })
    }
}

#[tokio::test(start_paused = true)]
async fn it_reports_token_busy_when_the_profile_lock_is_held_for_five_seconds() {
    let ah = AlbertHeijn::builder()
        .token_store(Arc::new(StuckStore))
        .transport(Arc::new(FakeTransport::new()))
        .build()
        .unwrap();
    let first = ah.clone();
    let holder =
        tokio::spawn(async move { first.auth().token(&Profile::anonymous(), false).await });
    tokio::task::yield_now().await;

    let error = ah
        .auth()
        .token(&Profile::anonymous(), false)
        .await
        .unwrap_err();

    assert_reason(&error, Reason::TokenBusy);
    assert_eq!(
        error.message(),
        "Another request is refreshing this AH profile. Try again shortly."
    );
    let other = ah.auth().logout("someone-else").await;
    assert!(other.is_ok(), "other profiles are not blocked");
    holder.abort();
}

#[derive(Default)]
struct RecordingStore {
    inner: MemoryTokenStore,
    events: Arc<Mutex<Vec<String>>>,
}

struct RecordingLocker {
    events: Arc<Mutex<Vec<String>>>,
}

impl Locker for RecordingLocker {
    fn lock<'a>(&'a self, profile: &'a Profile) -> BoxFuture<'a, Result<LockRelease>> {
        self.events.lock().unwrap().push(format!("lock {profile}"));
        let events = Arc::clone(&self.events);
        let name = profile.to_string();

        Box::pin(async move {
            Ok(LockRelease::new(move || {
                events.lock().unwrap().push(format!("release {name}"));
            }))
        })
    }
}

struct LockedStore {
    store: RecordingStore,
    locker: RecordingLocker,
}

impl TokenStore for LockedStore {
    fn get<'a>(&'a self, profile: &'a Profile) -> BoxFuture<'a, Result<Option<TokenSet>>> {
        self.store.events.lock().unwrap().push("get".to_owned());
        self.store.inner.get(profile)
    }

    fn put<'a>(&'a self, profile: &'a Profile, token: TokenSet) -> BoxFuture<'a, Result<()>> {
        self.store.events.lock().unwrap().push("put".to_owned());
        self.store.inner.put(profile, token)
    }

    fn forget<'a>(&'a self, profile: &'a Profile) -> BoxFuture<'a, Result<()>> {
        self.store.inner.forget(profile)
    }

    fn locker(&self) -> Option<&dyn Locker> {
        Some(&self.locker)
    }
}

#[tokio::test]
async fn it_uses_the_optional_locker_of_the_store_around_token_operations() {
    let events = Arc::new(Mutex::new(Vec::new()));
    let store = LockedStore {
        store: RecordingStore {
            inner: MemoryTokenStore::new(),
            events: Arc::clone(&events),
        },
        locker: RecordingLocker {
            events: Arc::clone(&events),
        },
    };
    let transport = Arc::new(FakeTransport::new());
    transport.push(token_response("anonymous", None, 7200));
    let ah = AlbertHeijn::builder()
        .token_store(Arc::new(store))
        .transport(transport)
        .build()
        .unwrap();

    ah.auth().token(&Profile::anonymous(), false).await.unwrap();

    assert_eq!(
        *events.lock().unwrap(),
        vec!["lock anonymous", "get", "put", "release anonymous"]
    );
}

#[tokio::test]
async fn it_serialises_concurrent_refreshes_of_one_profile() {
    let fake = FakeClient::new();
    fake.put_token(&personal(), TokenSetFactory::expired_member());
    fake.push(token_response("new-access", Some("rotated"), 7200));
    let ah = fake.client().clone();

    let (profile, auth) = (personal(), ah.auth());
    let (first, second) = tokio::join!(auth.token(&profile, true), auth.token(&profile, true));

    assert_eq!(first.unwrap().access_token(), "new-access");
    assert_eq!(second.unwrap().access_token(), "new-access");
    assert_eq!(fake.transport().request_count(), 1);
}

#[tokio::test]
async fn it_keeps_other_profiles_untouched_when_a_client_binds_a_profile() {
    let (fake, ah) = member();
    fake.push(HttpResponse::json(
        200,
        &json!({"data": {"member": {"id": 1}}}),
    ));
    let anonymous = anonymous();

    ah.account().profile().await.unwrap();
    let error = fake.client().account().profile().await.unwrap_err();

    assert_reason(&error, Reason::Authentication);
    assert_eq!(fake.client().profile().as_str(), "anonymous");
    assert_eq!(anonymous.transport().request_count(), 0);
}
