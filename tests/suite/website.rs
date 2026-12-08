//! The website client and page parser (best-effort scraping) through the fake fetcher.

use albert_heijn::support::Clock;
use albert_heijn::testing::FakeClient;
use albert_heijn::website::{FetchError, FetchResponse, PageParser};
use albert_heijn::{Error, Reason};
use std::time::Duration;

use super::common::{assert_reason, fixture};

const CATEGORY_URL: &str = "https://www.ah.nl/producten/6401/groente-aardappelen";

fn html(title: &str, body: &str) -> String {
    format!("<html><head><title>{title}</title></head><body>{body}</body></html>")
}

#[tokio::test]
async fn it_parses_a_category_page() {
    let fake = FakeClient::new();
    fake.push_page(fixture("category.html"));

    let page = fake
        .client()
        .website()
        .page("/producten/6401/groente-aardappelen")
        .await
        .unwrap();

    assert_eq!(page.url, CATEGORY_URL);
    assert_eq!(
        page.title,
        "Aardappel, groente, fruit bestellen | Albert Heijn"
    );
    assert!(page.product_ids.contains(&129_400));
    let category = page.categories.iter().find(|c| c["id"] == 6401).unwrap();
    assert_eq!(category["name"], "Groente, aardappelen");
    assert!(
        category["children"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| *c == 1789)
    );
    assert!(page.links.iter().all(|l| l.starts_with('/')));
    assert_eq!(fake.fetcher().urls(), vec![CATEGORY_URL.to_owned()]);
}

#[tokio::test]
async fn it_reads_a_recipe_from_json_ld() {
    let fake = FakeClient::new();
    let body = html(
        "AH Recept",
        &format!(
            r#"<script type="application/ld+json">{}</script>"#,
            fixture("recipe.json")
        ),
    );
    fake.push_page(body);

    let page = fake
        .client()
        .website()
        .page(
            "https://www.ah.nl/allerhande/recept/R-R1197537/plaattaart-met-prei-spruitjes-en-spek",
        )
        .await
        .unwrap();

    assert_eq!(page.recipes.len(), 1);
    assert_eq!(
        page.recipes[0]["name"],
        "Plaattaart met prei, spruitjes en spek"
    );
}

#[tokio::test]
async fn it_rejects_urls_outside_the_allow_list_before_fetching() {
    let fake = FakeClient::new();
    let website = fake.client().website();

    for url in [
        "https://evil.example/producten",
        "https://user:pass@www.ah.nl/producten",
        "http://www.ah.nl/producten",
        "https://www.ah.nl/mijn/account",
        "https://www.ah.nl/producten/../mijn",
        "https://www.ah.nl:8443/producten",
        "/mijn/account",
        "",
    ] {
        assert_reason(
            &website.page(url).await.unwrap_err(),
            Reason::InvalidArgument,
        );
    }
    assert_eq!(fake.fetcher().urls().len(), 0);
}

#[tokio::test]
async fn it_follows_redirects_within_the_allow_list_and_shares_one_cookie_jar() {
    let fake = FakeClient::new();
    fake.fetcher()
        .push_redirect(301, "https://www.ah.nl/producten/6401/x");
    fake.fetcher().push_redirect(302, "https://www.ah.nl/bonus");
    fake.push_page(html("Bonus", ""));

    let page = fake
        .client()
        .website()
        .page("/producten/6401")
        .await
        .unwrap();

    assert_eq!(page.url, "https://www.ah.nl/bonus");
    assert_eq!(fake.fetcher().urls().len(), 3);
    let jars = fake.fetcher().cookie_jars();
    assert!(jars.iter().all(|jar| *jar == jars[0]));
    assert!(
        !std::path::Path::new(&jars[0]).exists(),
        "the cookie jar is removed"
    );
}

#[tokio::test]
async fn it_rejects_a_redirect_to_another_host() {
    let fake = FakeClient::new();
    fake.fetcher()
        .push_redirect(302, "https://evil.example/steal");

    let error = fake.client().website().page("/bonus").await.unwrap_err();

    assert_reason(&error, Reason::InvalidArgument);
    assert_eq!(fake.fetcher().urls().len(), 1);
}

#[tokio::test]
async fn it_stops_after_four_fetches_with_reason_redirect() {
    let fake = FakeClient::new();
    for _ in 0..6 {
        fake.fetcher().push_redirect(302, "https://www.ah.nl/bonus");
    }

    let error = fake.client().website().page("/bonus").await.unwrap_err();

    assert_reason(&error, Reason::Redirect);
    assert_eq!(fake.fetcher().urls().len(), 4);
}

#[tokio::test]
async fn it_treats_a_redirect_without_location_as_a_failure() {
    let fake = FakeClient::new();
    fake.fetcher().push_status(302, None);

    let error = fake.client().website().page("/bonus").await.unwrap_err();

    assert_reason(&error, Reason::AccessDenied);
    assert_eq!(error.status(), Some(302));
}

#[tokio::test]
async fn it_reports_challenge_pages_as_access_denied() {
    for title in [
        "Access Denied",
        "Just a moment...",
        "Please solve this CAPTCHA",
        "Are you a robot?",
        "",
    ] {
        let fake = FakeClient::new();
        fake.push_page(html(title, ""));

        let error = fake.client().website().page("/bonus").await.unwrap_err();

        assert_reason(&error, Reason::AccessDenied);
    }
}

#[tokio::test]
async fn it_maps_http_statuses() {
    let fake = FakeClient::new();
    fake.fetcher().push_status(403, None);
    let error = fake.client().website().page("/bonus").await.unwrap_err();
    assert_reason(&error, Reason::AccessDenied);
    assert_eq!(error.status(), Some(403));

    let fake = FakeClient::new();
    fake.fetcher().push_status(429, Some("30"));
    let error = fake.client().website().page("/bonus").await.unwrap_err();
    assert_reason(&error, Reason::RateLimited);
    assert_eq!(error.retry_after(), Some(30));
    assert_eq!(
        fake.fetcher().urls().len(),
        1,
        "a long Retry-After is returned, not slept"
    );
    assert_eq!(fake.clock().sleeps().len(), 0);
}

#[tokio::test]
async fn it_retries_a_short_rate_limit_once() {
    let fake = FakeClient::new();
    fake.fetcher().push_status(429, Some("2"));
    fake.fetcher().push_status(503, None);

    let error = fake.client().website().page("/bonus").await.unwrap_err();

    assert_reason(&error, Reason::AccessDenied);
    assert_eq!(error.status(), Some(503));
    assert_eq!(fake.fetcher().urls().len(), 2);
    assert_eq!(fake.clock().sleeps(), vec![Duration::from_secs(2)]);
}

#[tokio::test]
async fn it_rejects_non_html_content() {
    let fake = FakeClient::new();
    fake.fetcher().push(Ok(FetchResponse {
        status: 200,
        content_type: Some("application/json".to_owned()),
        body: "{}".to_owned(),
        ..FetchResponse::default()
    }));
    fake.fetcher().push(Ok(FetchResponse {
        status: 200,
        body: html("x", ""),
        ..FetchResponse::default()
    }));

    assert_reason(
        &fake.client().website().page("/bonus").await.unwrap_err(),
        Reason::InvalidResponse,
    );
    assert_reason(
        &fake.client().website().page("/bonus").await.unwrap_err(),
        Reason::InvalidResponse,
    );
}

#[tokio::test]
async fn it_retries_transient_failures_with_backoff_and_the_same_cookie_jar() {
    let fake = FakeClient::new();
    fake.fetcher().push_transient_failure();
    fake.push_page(html("Bonus", ""));

    fake.client().website().page("/bonus").await.unwrap();

    assert_eq!(fake.clock().sleeps(), vec![Duration::from_millis(250)]);
    let jars = fake.fetcher().cookie_jars();
    assert_eq!(jars.len(), 2);
    assert_eq!(jars[0], jars[1]);
}

#[tokio::test]
async fn it_bounds_retries_and_does_not_retry_fatal_failures() {
    let fake = FakeClient::new();
    fake.fetcher().push_transient_failure();
    fake.fetcher().push_transient_failure();
    fake.fetcher().push_transient_failure();

    let error = fake.client().website().page("/bonus").await.unwrap_err();

    assert_reason(&error, Reason::Transport);
    assert_eq!(fake.fetcher().urls().len(), 2);

    let fake = FakeClient::new();
    fake.fetcher().push(Err(FetchError::fatal(Error::new(
        Reason::Transport,
        "boom",
    ))));

    assert_reason(
        &fake.client().website().page("/bonus").await.unwrap_err(),
        Reason::Transport,
    );
    assert_eq!(fake.fetcher().urls().len(), 1);
    assert_eq!(fake.clock().sleeps().len(), 0);
}

#[test]
fn it_collects_flight_chunks_and_links() {
    let chunk = r#"self.__next_f.push([1,"1a:{\"__typename\":\"Product\",\"id\":77}\n2b:[{\"__typename\":\"ProductTaxonomy\",\"id\":5,\"name\":\"Kaas\",\"slug\":\"kaas\",\"extra\":1}]\n"])"#;
    let page = html(
        "Kaas",
        &format!(
            r#"<script>{chunk}</script>
            <a href="/producten/product/wi99/kaas">kaas</a>
            <a href="/producten/7/zuivel">Zuivel</a>
            <a href="/producten/5/kaas">other name</a>
            <a href="/bonus">b</a><a href="/mijn/x">x</a><a href="https://www.ah.nl/bonus">abs</a>"#
        ),
    );

    let content = PageParser::parse(&page).unwrap();

    assert_eq!(content.product_ids, vec![77, 99]);
    assert_eq!(content.categories.len(), 2);
    assert_eq!(content.categories[0]["name"], "Kaas");
    assert!(content.categories[0].get("extra").is_none());
    assert_eq!(content.categories[1]["name"], "Zuivel");
    assert_eq!(
        content.links,
        vec![
            "/producten/product/wi99/kaas",
            "/producten/7/zuivel",
            "/producten/5/kaas",
            "/bonus"
        ]
    );
}

#[test]
fn it_rejects_malformed_script_json() {
    let ld = html(
        "T",
        r#"<script type="application/ld+json">{not json</script>"#,
    );
    let flight = html("T", "<script>self.__next_f.push([1,)</script>");

    assert_reason(
        &PageParser::parse(&ld).unwrap_err(),
        Reason::InvalidResponse,
    );
    assert_reason(
        &PageParser::parse(&flight).unwrap_err(),
        Reason::InvalidResponse,
    );
}

#[test]
fn it_ignores_non_matching_flight_lines_and_other_scripts() {
    let page = html(
        "T",
        r#"<script>var x = 1;</script><script>self.__next_f.push([0])</script><script>self.__next_f.push([1,"not-json\nzz:{bad\n"])</script>"#,
    );

    let content = PageParser::parse(&page).unwrap();

    assert!(
        content.product_ids.is_empty()
            && content.categories.is_empty()
            && content.recipes.is_empty()
    );
}

#[tokio::test]
async fn it_uses_the_injected_clock_for_http_date_retry_after() {
    let fake = FakeClient::new();
    let now = fake.clock().now();
    assert!(now > 0);
    fake.fetcher()
        .push_status(429, Some("Mon, 14 Sep 2026 12:00:10 GMT"));

    let error = fake.client().website().page("/bonus").await.unwrap_err();

    assert_eq!(error.retry_after(), Some(10));
}
