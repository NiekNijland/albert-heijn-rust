use std::fmt;
use std::sync::Arc;

use crate::AlbertHeijn;
use crate::auth::{MemoryTokenStore, Profile};
use crate::config::Config;
use crate::data::TokenSet;
use crate::error::Result;
use crate::support::Clock;
use crate::support::{HttpRequest, HttpResponse};

use super::{FakeClock, FakeFetcher, FakeTransport, TokenSetFactory, token_response};

/// The unix time (2026-09-14 12:00:00 UTC) a [`FakeClient`] starts at.
pub const START_TIME: i64 = 1_789_387_200;

/// A real [`AlbertHeijn`] client wired to fakes.
///
/// ```
/// use albert_heijn::testing::{FakeClient, ProductFactory, ProductPageFactory};
/// use albert_heijn::SearchOptions;
///
/// # #[tokio::main(flavor = "current_thread")]
/// # async fn main() -> Result<(), albert_heijn::Error> {
/// let fake = FakeClient::new();
/// fake.push_anonymous_token();
/// fake.transport().push_json(&ProductPageFactory::response_json(
///     &[ProductFactory::card_json(1, "Melk", 1.99, false)],
///     0,
///     1,
/// ));
///
/// let page = fake.client().products().search(&SearchOptions::new().with_query("melk")).await?;
///
/// assert_eq!(page.products[0].price_cents, Some(199));
/// assert_eq!(fake.transport().request_count(), 2);
/// # Ok(())
/// # }
/// ```
pub struct FakeClient {
    client: AlbertHeijn,
    transport: Arc<FakeTransport>,
    clock: Arc<FakeClock>,
    fetcher: Arc<FakeFetcher>,
    store: Arc<MemoryTokenStore>,
}

impl fmt::Debug for FakeClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FakeClient").finish_non_exhaustive()
    }
}

impl Default for FakeClient {
    fn default() -> Self {
        Self::new()
    }
}

impl FakeClient {
    /// Creates a client with the default configuration, an empty token store and empty queues.
    ///
    /// # Panics
    ///
    /// Never in practice: the default configuration is valid.
    #[must_use]
    #[expect(
        clippy::expect_used,
        reason = "the default configuration is always valid, so building cannot fail"
    )]
    pub fn new() -> Self {
        Self::with_config(&Config::new()).expect("the default configuration is valid")
    }

    /// Creates a client with a custom configuration.
    ///
    /// # Errors
    ///
    /// Returns `configuration` when the configuration is invalid.
    pub fn with_config(config: &Config) -> Result<Self> {
        let transport = Arc::new(FakeTransport::new());
        let clock = Arc::new(FakeClock::starting_at(START_TIME));
        let fetcher = Arc::new(FakeFetcher::new());
        let store = Arc::new(MemoryTokenStore::new());
        let client = AlbertHeijn::builder()
            .config(config.clone())
            .transport(Arc::<FakeTransport>::clone(&transport))
            .clock(Arc::<FakeClock>::clone(&clock))
            .website_fetcher(Arc::<FakeFetcher>::clone(&fetcher))
            .token_store(Arc::<MemoryTokenStore>::clone(&store))
            .build()?;

        Ok(Self {
            client,
            transport,
            clock,
            fetcher,
            store,
        })
    }

    /// The anonymous client.
    #[must_use]
    pub const fn client(&self) -> &AlbertHeijn {
        &self.client
    }

    /// The fake transport.
    #[must_use]
    pub fn transport(&self) -> &FakeTransport {
        &self.transport
    }

    /// The fake clock.
    #[must_use]
    pub fn clock(&self) -> &FakeClock {
        &self.clock
    }

    /// The fake website fetcher.
    #[must_use]
    pub fn fetcher(&self) -> &FakeFetcher {
        &self.fetcher
    }

    /// The in-memory token store.
    #[must_use]
    pub fn store(&self) -> &MemoryTokenStore {
        &self.store
    }

    /// Queues the response of the anonymous token endpoint.
    pub fn push_anonymous_token(&self) {
        self.transport
            .push(token_response("anonymous-access", None, 7200));
    }

    /// Stores a usable member token for a profile and returns a client bound to it.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` for an invalid profile name.
    pub fn connect_member(&self, profile: &str) -> Result<AlbertHeijn> {
        let name = Profile::new(profile)?;
        self.store
            .insert(&name, TokenSetFactory::member(self.clock.now()));

        self.client.for_profile(profile)
    }

    /// Stores an arbitrary token for a profile.
    pub fn put_token(&self, profile: &Profile, token: TokenSet) {
        self.store.insert(profile, token);
    }

    /// All requests sent through the transport.
    #[must_use]
    pub fn requests(&self) -> Vec<HttpRequest> {
        self.transport.requests()
    }

    /// The paths of all requests, in order.
    #[must_use]
    pub fn paths(&self) -> Vec<String> {
        self.transport
            .requests()
            .iter()
            .map(HttpRequest::path)
            .collect()
    }

    /// The GraphQL request bodies, in order.
    #[must_use]
    pub fn graphql_bodies(&self) -> Vec<serde_json::Value> {
        self.transport
            .requests()
            .iter()
            .filter(|r| r.path() == "/graphql")
            .filter_map(HttpRequest::json_body)
            .collect()
    }

    /// Queues a plain response.
    pub fn push(&self, response: HttpResponse) {
        self.transport.push(response);
    }

    /// Queues an HTML page for the website fetcher.
    pub fn push_page<S: Into<String>>(&self, html: S) {
        self.fetcher.push_html(html);
    }

    /// The cookie jar paths of the website fetches.
    #[must_use]
    pub fn fetch_requests(&self) -> Vec<(String, String)> {
        self.fetcher
            .urls()
            .into_iter()
            .zip(self.fetcher.cookie_jars())
            .collect()
    }
}
