use std::collections::BTreeMap;
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use crate::api::{ApiClient, HttpApi};
use crate::auth::{Authentication, MemoryTokenStore, Profile, TokenStore};
use crate::config::Config;
use crate::error::Result;
use crate::resources::{
    Account, Basket, Bonus, Categories, Delivery, Favorites, Products, Recipes, Search, Stores,
};
use crate::support::{Clock, ReqwestTransport, TokioClock, Transport};
use crate::website::{CurlImpersonateFetcher, WebsiteClient, WebsiteFetcher};

type CartLocks = Mutex<BTreeMap<String, Arc<tokio::sync::Mutex<()>>>>;

struct Shared {
    authentication: Arc<Authentication>,
    http: Arc<HttpApi>,
    website: Arc<WebsiteClient>,
    cart_locks: CartLocks,
}

/// Client for the Albert Heijn mobile API and public website.
///
/// The client is bound to one profile (default `anonymous`, public reads only). Use
/// [`AlbertHeijn::for_profile`] to get a client for a connected member profile; it never
/// changes another client. Cloning is cheap.
///
/// ```no_run
/// use albert_heijn::{AlbertHeijn, SearchOptions};
///
/// # async fn run() -> Result<(), albert_heijn::Error> {
/// let ah = AlbertHeijn::new()?;
/// let page = ah.products().search(&SearchOptions::new().with_query("melk").with_size(3)).await?;
///
/// for product in &page.products {
///     println!("{} {:?}", product.title, product.price_cents);
/// }
/// # Ok(())
/// # }
/// ```
#[derive(Clone)]
pub struct AlbertHeijn {
    shared: Arc<Shared>,
    api: Arc<ApiClient>,
    profile: Profile,
}

impl fmt::Debug for AlbertHeijn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AlbertHeijn")
            .field("profile", &self.profile)
            .finish_non_exhaustive()
    }
}

impl AlbertHeijn {
    /// Creates an anonymous client with the default configuration, an in-memory token store
    /// and `curl-impersonate` for website requests.
    ///
    /// # Errors
    ///
    /// Returns `configuration` when the HTTP client cannot be built.
    pub fn new() -> Result<Self> {
        Self::builder().build()
    }

    /// Creates an anonymous client with the given configuration.
    ///
    /// # Errors
    ///
    /// Returns `configuration` when the configuration is invalid.
    pub fn with_config(config: Config) -> Result<Self> {
        Self::builder().config(config).build()
    }

    /// Starts a builder to inject the transport, fetcher, token store or clock.
    #[must_use]
    pub fn builder() -> AlbertHeijnBuilder {
        AlbertHeijnBuilder::default()
    }

    /// Returns a separate client bound to another profile. The original is unchanged.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` when the name does not match `^[a-zA-Z0-9_-]{1,64}$`.
    pub fn for_profile(&self, profile: &str) -> Result<Self> {
        let profile = Profile::new(profile)?;
        let api = Arc::new(ApiClient::new(
            Arc::clone(&self.shared.authentication),
            Arc::clone(&self.shared.http),
            profile.clone(),
        ));

        Ok(Self {
            shared: Arc::clone(&self.shared),
            api,
            profile,
        })
    }

    /// The profile this client is bound to.
    #[must_use]
    pub const fn profile(&self) -> &Profile {
        &self.profile
    }

    /// Login, token import and logout.
    #[must_use]
    pub fn auth(&self) -> &Authentication {
        &self.shared.authentication
    }

    /// Product search and detail.
    #[must_use]
    pub fn products(&self) -> Products {
        Products::new(Arc::clone(&self.api))
    }

    /// Bonus periods and sections.
    #[must_use]
    pub fn bonus(&self) -> Bonus {
        Bonus::new(Arc::clone(&self.api))
    }

    /// The basket of the profile.
    #[must_use]
    pub fn basket(&self) -> Basket {
        let lock = Arc::clone(
            self.shared
                .cart_locks
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .entry(self.profile.as_str().to_owned())
                .or_default(),
        );

        Basket::new(Arc::clone(&self.api), lock)
    }

    /// Favourite lists of the profile.
    #[must_use]
    pub fn favorites(&self) -> Favorites {
        Favorites::new(Arc::clone(&self.api))
    }

    /// Receipts, member profile and active order.
    #[must_use]
    pub fn account(&self) -> Account {
        Account::new(Arc::clone(&self.api))
    }

    /// Recipe search, detail, suggestions and shoppable ingredients.
    #[must_use]
    pub fn recipes(&self) -> Recipes {
        Recipes::new(Arc::clone(&self.api))
    }

    /// Product categories (taxonomy).
    #[must_use]
    pub fn categories(&self) -> Categories {
        Categories::new(Arc::clone(&self.api))
    }

    /// Store search.
    #[must_use]
    pub fn stores(&self) -> Stores {
        Stores::new(Arc::clone(&self.api))
    }

    /// Read-only delivery availability and slots.
    #[must_use]
    pub fn delivery(&self) -> Delivery {
        Delivery::new(Arc::clone(&self.api))
    }

    /// Search suggestions and faceted product search.
    #[must_use]
    pub fn search(&self) -> Search {
        Search::new(Arc::clone(&self.api))
    }

    /// Public website pages (best-effort website access).
    #[must_use]
    pub fn website(&self) -> &WebsiteClient {
        &self.shared.website
    }
}

/// Builder of an [`AlbertHeijn`] client.
#[derive(Default)]
pub struct AlbertHeijnBuilder {
    config: Config,
    transport: Option<Arc<dyn Transport>>,
    fetcher: Option<Arc<dyn WebsiteFetcher>>,
    store: Option<Arc<dyn TokenStore>>,
    clock: Option<Arc<dyn Clock>>,
}

impl fmt::Debug for AlbertHeijnBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AlbertHeijnBuilder")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

impl AlbertHeijnBuilder {
    /// Sets the configuration.
    #[must_use]
    pub fn config(mut self, config: Config) -> Self {
        self.config = config;
        self
    }

    /// Replaces the HTTP transport.
    #[must_use]
    pub fn transport(mut self, transport: Arc<dyn Transport>) -> Self {
        self.transport = Some(transport);
        self
    }

    /// Replaces the website fetcher.
    #[must_use]
    pub fn website_fetcher(mut self, fetcher: Arc<dyn WebsiteFetcher>) -> Self {
        self.fetcher = Some(fetcher);
        self
    }

    /// Replaces the token store.
    #[must_use]
    pub fn token_store(mut self, store: Arc<dyn TokenStore>) -> Self {
        self.store = Some(store);
        self
    }

    /// Replaces the clock.
    #[must_use]
    pub fn clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = Some(clock);
        self
    }

    /// Builds the anonymous client.
    ///
    /// # Errors
    ///
    /// Returns `configuration` when the configuration is invalid or the default HTTP client
    /// cannot be built.
    pub fn build(self) -> Result<AlbertHeijn> {
        self.config.validate()?;
        let clock = self.clock.unwrap_or_else(|| Arc::new(TokioClock));
        let transport = match self.transport {
            Some(transport) => transport,
            None => Arc::new(ReqwestTransport::new(&self.config)?),
        };
        let fetcher = self
            .fetcher
            .unwrap_or_else(|| Arc::new(CurlImpersonateFetcher::new(&self.config)));
        let store = self
            .store
            .unwrap_or_else(|| Arc::new(MemoryTokenStore::new()));
        let attempts = self.config.attempts();
        let http = Arc::new(HttpApi::new(transport, Arc::clone(&clock), self.config));
        let authentication = Arc::new(Authentication::new(store, Arc::clone(&http)));
        let website = Arc::new(WebsiteClient::new(fetcher, clock, attempts));
        let profile = Profile::anonymous();
        let api = Arc::new(ApiClient::new(
            Arc::clone(&authentication),
            Arc::clone(&http),
            profile.clone(),
        ));

        Ok(AlbertHeijn {
            shared: Arc::new(Shared {
                authentication,
                http,
                website,
                cart_locks: Mutex::new(BTreeMap::new()),
            }),
            api,
            profile,
        })
    }
}
