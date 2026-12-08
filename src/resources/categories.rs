use std::fmt;
use std::sync::Arc;

use serde_json::{Value, json};

use crate::api::ApiClient;
use crate::data::{ProductPage, SearchOptions};
use crate::error::{Error, Result};
use crate::json;
use crate::queries;

/// Product categories (taxonomy). Anonymous profiles can use all of it.
#[derive(Clone)]
pub struct Categories {
    api: Arc<ApiClient>,
}

impl fmt::Debug for Categories {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Categories").finish_non_exhaustive()
    }
}

impl Categories {
    pub(crate) const fn new(api: Arc<ApiClient>) -> Self {
        Self { api }
    }

    /// The top level categories as `{id, name, slug}`.
    ///
    /// # Errors
    ///
    /// Returns `invalid_response` for an unexpected answer and the usual request errors.
    pub async fn top_level(&self) -> Result<Vec<Value>> {
        let data = self
            .api
            .query(queries::TOP_LEVEL_TAXONOMIES, json!({}), false)
            .await?;

        json::root_objects(&data, "productTopLevelTaxonomies")
    }

    /// A category and all its descendants as AH's flat list: the requested node first, then
    /// every descendant. `parents` and `children` are lists of node ids, and a child id can be
    /// missing from the list.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` for an id below 1, `not_found` when AH returns nothing for
    /// the id, otherwise the errors of [`Categories::top_level`].
    pub async fn tree(&self, id: u32) -> Result<Vec<Value>> {
        if id < 1 {
            return Err(Error::invalid_argument("Category IDs must be positive."));
        }
        let data = self
            .api
            .lookup(queries::TAXONOMY_BY_ID, json!({ "id": id }))
            .await?;

        nodes(&data, "productTaxonomyById")
    }

    /// Like [`Categories::tree`], by the slug of the category (`kaas`).
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` for a blank slug or one longer than 100 characters,
    /// otherwise the errors of [`Categories::tree`].
    pub async fn by_name(&self, slug: &str) -> Result<Vec<Value>> {
        if slug.trim().is_empty() || slug.chars().count() > 100 {
            return Err(Error::invalid_argument("Supply a category slug."));
        }
        let data = self
            .api
            .lookup(queries::TAXONOMY_BY_NAME, json!({ "slug": slug }))
            .await?;

        nodes(&data, "productTaxonomyByName")
    }

    /// The breadcrumb (main category first, leaf last) of 1 through 20 products as one flat
    /// list without a product id per entry; ask for one product at a time to keep them apart.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` for no ids, more than 20 or an id below 1, otherwise the
    /// errors of [`Categories::top_level`].
    pub async fn path(&self, product_ids: &[u64]) -> Result<Vec<Value>> {
        if product_ids.is_empty() || product_ids.len() > 20 || product_ids.contains(&0) {
            return Err(Error::invalid_argument("Supply 1-20 positive product IDs."));
        }
        let data = self
            .api
            .query(
                queries::TAXONOMY_PATH,
                json!({ "productIds": product_ids }),
                false,
            )
            .await?;

        json::root_objects(&data, "productTaxonomyPath")
    }

    /// Lists the products of a category through the product search (`taxonomyId`). The query of
    /// `options` may be empty.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` for an id below 1 or invalid options, otherwise the errors of
    /// [`Products::search`](crate::resources::Products::search).
    pub async fn products(&self, id: u32, options: &SearchOptions) -> Result<ProductPage> {
        if id < 1 {
            return Err(Error::invalid_argument("Category IDs must be positive."));
        }
        let options = options.clone().with_taxonomy_id(id);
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
}

fn nodes(data: &Value, key: &str) -> Result<Vec<Value>> {
    let root = json::lookup_root(data, key, "category")?;
    let list = json::owned_objects(Some(root))?;
    if list.is_empty() {
        return Err(Error::new(
            crate::error::Reason::NotFound,
            "AH did not return the requested category.",
        ));
    }

    Ok(list)
}
