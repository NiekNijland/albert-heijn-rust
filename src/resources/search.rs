use std::fmt;
use std::sync::Arc;

use serde_json::{Value, json};

use crate::api::ApiClient;
use crate::data::SearchProductsOptions;
use crate::error::{Error, Result};
use crate::json;
use crate::queries;

/// Search suggestions and faceted product search. Anonymous profiles can use all of it.
#[derive(Clone)]
pub struct Search {
    api: Arc<ApiClient>,
}

impl fmt::Debug for Search {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Search").finish_non_exhaustive()
    }
}

impl Search {
    pub(crate) const fn new(api: Arc<ApiClient>) -> Self {
        Self { api }
    }

    /// Suggestions for products and recipes while typing: sections with `suggestions`. The
    /// `href` values are website paths and only meant as text.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` before any request for a blank query or one longer than 200
    /// characters, `invalid_response` for an unexpected answer, and the usual request errors.
    pub async fn suggest(&self, query: &str) -> Result<Vec<Value>> {
        if query.trim().is_empty() || query.chars().count() > 200 {
            return Err(Error::invalid_argument("Supply 1-200 search characters."));
        }
        let data = self
            .api
            .query(
                queries::SEARCH_SUGGESTIONS,
                json!({ "query": query }),
                false,
            )
            .await?;

        json::root_objects(&data, "search")
    }

    /// Searches products with facets (brand, bonus, Nutri-Score, diet): `{totalFound, searchId,
    /// products, facets}`. A page has at most 40 products. The REST
    /// [`Products::search`](crate::resources::Products::search) stays available.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` before any request when the options are invalid, otherwise
    /// the errors of [`Search::suggest`].
    pub async fn products(&self, options: &SearchProductsOptions) -> Result<Value> {
        let data = self
            .api
            .query(queries::SEARCH_PRODUCTS, options.variables()?, false)
            .await?;

        json::root_object(&data, "searchProducts")
    }
}
