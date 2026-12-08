use std::collections::{BTreeSet, VecDeque};
use std::fmt;
use std::sync::Arc;

use serde_json::{Value, json};

use crate::api::ApiClient;
use crate::data::{Product, ProductPage, SearchOptions};
use crate::error::{Error, Result};
use crate::json;
use crate::queries;

/// Product search and detail. Anonymous profiles can use all of it.
#[derive(Clone)]
pub struct Products {
    api: Arc<ApiClient>,
}

impl fmt::Debug for Products {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Products").finish_non_exhaustive()
    }
}

impl Products {
    pub(crate) const fn new(api: Arc<ApiClient>) -> Self {
        Self { api }
    }

    /// Searches products. Pages are zero based.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` before any request when the options are out of bounds,
    /// `invalid_response` for an unexpected answer, and the usual request errors.
    pub async fn search(&self, options: &SearchOptions) -> Result<ProductPage> {
        options.validate()?;
        let data = self
            .api
            .get(
                "/mobile-services/product/search/v2",
                options.parameters(),
                false,
            )
            .await?;

        ProductPage::from_response(&data)
    }

    /// Fetches one product including its trade item (GTIN, ingredients, allergens, nutrition).
    ///
    /// Fields without a source in the GraphQL answer are `None`: see [`Product::from_graphql`].
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` for an id below 1, `not_found` when AH knows no such
    /// product, `invalid_response` for an unexpected answer, and the usual request errors.
    pub async fn get(&self, id: u64) -> Result<Product> {
        Product::from_graphql(&self.detail(id).await?)
    }

    /// The raw trade item (GTIN, contents, ingredients, allergens, nutrition, storage, origin)
    /// of a product, or `None` for virtual bundles that have none.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`Products::get`].
    pub async fn trade_item(&self, id: u64) -> Result<Option<Value>> {
        positive(id)?;
        let data = self
            .api
            .lookup(queries::PRODUCT_TRADE_ITEM, json!({ "productId": id }))
            .await?;
        let product = json::lookup_root(&data, "product", "product")?;

        Ok(json::field(product, "tradeItem")
            .filter(|item| !item.is_null())
            .cloned())
    }

    async fn detail(&self, id: u64) -> Result<Value> {
        positive(id)?;
        let data = self
            .api
            .lookup(queries::PRODUCT_DETAIL, json!({ "productId": id }))
            .await?;

        json::lookup_root(&data, "product", "product").cloned()
    }

    /// Fetches at most 20 distinct products in one request, preserving the input order.
    /// Repeated ids are sent once and ids that AH does not know are skipped without error.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` before any request for more than 20 ids or an id below 1,
    /// `invalid_response` for an unexpected answer, and the usual request errors.
    pub async fn many(&self, ids: &[u64]) -> Result<Vec<Product>> {
        if ids.len() > 20 {
            return Err(Error::invalid_argument(
                "Supply a list of at most 20 product IDs.",
            ));
        }
        ids.iter().try_for_each(|id| positive(*id))?;
        let mut seen = BTreeSet::new();
        let mut parameters: Vec<(&'static str, String)> = ids
            .iter()
            .filter(|id| seen.insert(**id))
            .map(|id| ("ids", id.to_string()))
            .collect();
        if parameters.is_empty() {
            return Ok(Vec::new());
        }
        parameters.push(("sortOn", "INPUT_PRODUCT_IDS".to_owned()));
        let data = self
            .api
            .get(
                "/mobile-services/product/search/v2/products",
                parameters,
                false,
            )
            .await?;

        json::objects(Some(&data))?
            .into_iter()
            .map(|card| Product::from_card(&Value::Object(card.clone()), None))
            .collect()
    }

    /// Complementary products of a product, as AH's `{model, products}` object.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` for an id below 1, `invalid_response` for an unexpected
    /// answer, and the usual request errors.
    pub async fn cross_sells(&self, id: u64) -> Result<Value> {
        positive(id)?;
        let data = self
            .api
            .query(
                queries::CROSS_SELLS,
                json!({"productId": id, "limit": 20, "offset": 0}),
                false,
            )
            .await?;

        json::root_object(&data, "productCrossSellsV2")
    }

    /// Similar products (other brands and sizes) as AH's `{model, products}` object. `size` is
    /// the number of products, 1 through 40.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` for an id below 1 or a size outside 1 through 40, otherwise
    /// the errors of [`Products::cross_sells`].
    pub async fn alternatives(&self, id: u64, size: u32) -> Result<Value> {
        positive(id)?;
        if !(1..=40).contains(&size) {
            return Err(Error::invalid_argument("Use a size of 1-40."));
        }
        let data = self
            .api
            .query(
                queries::ALTERNATIVES,
                json!({"productId": id, "size": size}),
                false,
            )
            .await?;

        json::root_object(&data, "productAlternatives")
    }

    /// Other pack sizes and variants of a product as `{id, title, salesUnitSize}` objects.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`Products::cross_sells`].
    pub async fn other_sorts(&self, id: u64) -> Result<Vec<Value>> {
        positive(id)?;
        let data = self
            .api
            .query(queries::OTHER_SORTS, json!({ "productId": id }), false)
            .await?;

        json::root_objects(&data, "productOtherSorts")
    }

    /// Converts an `hqId` to the webshop id used everywhere else.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` for an id below 1, `not_found` when AH has no conversion,
    /// otherwise the errors of [`Products::cross_sells`].
    pub async fn convert_id(&self, source_id: u64) -> Result<u64> {
        positive(source_id)?;
        let data = self
            .api
            .lookup(queries::CONVERT_ID, json!({ "sourceId": source_id }))
            .await?;

        json::unsigned(
            Some(json::lookup_root(&data, "productConvertId", "product")?),
            1,
        )
    }

    /// Iterates over the products of consecutive result pages, starting at the page of
    /// `options`. Products are de-duplicated by id (sponsored repeats), and `bonus_only` keeps
    /// bonus products only. The iteration stops after `max_pages` pages (1 through 100), at the
    /// last page, or at an empty page.
    ///
    /// ```no_run
    /// use albert_heijn::{AlbertHeijn, SearchOptions};
    ///
    /// # async fn run() -> Result<(), albert_heijn::Error> {
    /// let ah = AlbertHeijn::new()?;
    /// let mut products = ah.products().iterate(SearchOptions::new().with_query("melk"), 5, false)?;
    ///
    /// while let Some(product) = products.next().await {
    ///     println!("{}", product?.title);
    /// }
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` before any request when the options are out of bounds or
    /// `max_pages` is outside 1 through 100.
    pub fn iterate(
        &self,
        options: SearchOptions,
        max_pages: u32,
        bonus_only: bool,
    ) -> Result<ProductIter> {
        if !(1..=100).contains(&max_pages) {
            return Err(Error::invalid_argument(
                "maxPages must be between 1 and 100.",
            ));
        }
        options.validate()?;

        Ok(ProductIter {
            products: self.clone(),
            options,
            max_pages,
            bonus_only,
            fetched: 0,
            seen: BTreeSet::new(),
            buffer: VecDeque::new(),
            finished: false,
        })
    }
}

/// Lazy iterator over search results. Call [`ProductIter::next`] until it returns `None`.
///
/// An error ends the iteration after it has been returned once.
pub struct ProductIter {
    products: Products,
    options: SearchOptions,
    max_pages: u32,
    bonus_only: bool,
    fetched: u32,
    seen: BTreeSet<u64>,
    buffer: VecDeque<Product>,
    finished: bool,
}

impl fmt::Debug for ProductIter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProductIter")
            .field("fetched", &self.fetched)
            .field("finished", &self.finished)
            .finish_non_exhaustive()
    }
}

impl ProductIter {
    /// Returns the next product, fetching the next page when needed.
    pub async fn next(&mut self) -> Option<Result<Product>> {
        loop {
            if let Some(product) = self.buffer.pop_front() {
                return Some(Ok(product));
            }
            if self.finished || self.fetched >= self.max_pages {
                return None;
            }
            if let Err(error) = self.load_page().await {
                self.finished = true;

                return Some(Err(error));
            }
        }
    }

    async fn load_page(&mut self) -> Result<()> {
        let options = self
            .options
            .clone()
            .with_page(self.options.page().saturating_add(self.fetched));
        let page = self.products.search(&options).await?;
        self.fetched += 1;
        for product in &page.products {
            if (!self.bonus_only || product.is_bonus) && self.seen.insert(product.id) {
                self.buffer.push_back(product.clone());
            }
        }
        if !page.has_next_page() || page.products.is_empty() {
            self.finished = true;
        }

        Ok(())
    }
}

fn positive(id: u64) -> Result<()> {
    if id < 1 {
        return Err(Error::invalid_argument("Product IDs must be positive."));
    }

    Ok(())
}
