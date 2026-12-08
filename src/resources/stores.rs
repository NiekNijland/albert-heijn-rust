use std::fmt;
use std::sync::Arc;

use serde_json::{Value, json};

use crate::api::ApiClient;
use crate::data::StoreQuery;
use crate::error::{Error, Result};
use crate::json;
use crate::queries;

/// Store search. Anonymous profiles can use all of it.
#[derive(Clone)]
pub struct Stores {
    api: Arc<ApiClient>,
}

impl fmt::Debug for Stores {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Stores").finish_non_exhaustive()
    }
}

impl Stores {
    pub(crate) const fn new(api: Arc<ApiClient>) -> Self {
        Self { api }
    }

    /// Finds stores around a postal code or coordinates, nearest first:
    /// `{pageInfo, result, aggregation}`. The `distance` of a store is in metres, and
    /// `openingDays` lists two weeks. The total is a ranking of all stores, not a radius.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` before any request when the query is invalid,
    /// `invalid_response` for an unexpected answer, and the usual request errors.
    pub async fn search(&self, query: &StoreQuery) -> Result<Value> {
        let data = self
            .api
            .query(queries::STORES_SEARCH, query.variables()?, false)
            .await?;

        json::root_object(&data, "storesSearch")
    }

    /// One store by id with address, services and opening hours.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` for an id below 1, `not_found` when AH knows no such store,
    /// otherwise the errors of [`Stores::search`].
    pub async fn get(&self, id: u64) -> Result<Value> {
        if id < 1 {
            return Err(Error::invalid_argument("Store IDs must be positive."));
        }
        let data = self
            .api
            .lookup(queries::STORE_INFORMATION, json!({ "id": id }))
            .await?;

        json::lookup_root(&data, "storesInformation", "store").cloned()
    }

    /// Turns a place name into coordinates for [`StoreQuery::with_location`].
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` for a blank text or one longer than 100 characters,
    /// otherwise the errors of [`Stores::search`].
    pub async fn suggest_locations(&self, text: &str) -> Result<Vec<Value>> {
        if text.trim().is_empty() || text.chars().count() > 100 {
            return Err(Error::invalid_argument("Supply 1-100 characters."));
        }
        let data = self
            .api
            .query(queries::STORE_SUGGESTIONS, json!({ "search": text }), false)
            .await?;

        json::root_objects(&data, "storesGeoLocationSuggestions")
    }
}
