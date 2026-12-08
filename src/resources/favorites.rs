use std::fmt;
use std::sync::Arc;

use serde_json::{Value, json};

use crate::api::ApiClient;
use crate::error::{Error, Reason, Result};
use crate::json;

const FIELDS: &str = "id description totalSize items { id productId quantity }";

/// Favourite lists of a member profile. Needs a connected member profile.
///
/// Writes are sent exactly once and never retried.
#[derive(Clone)]
pub struct Favorites {
    api: Arc<ApiClient>,
}

impl fmt::Debug for Favorites {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Favorites").finish_non_exhaustive()
    }
}

impl Favorites {
    pub(crate) const fn new(api: Arc<ApiClient>) -> Self {
        Self { api }
    }

    /// Lists all favourite lists as raw JSON.
    ///
    /// # Errors
    ///
    /// Returns `authentication` for the anonymous or an unconnected profile,
    /// `invalid_response` for an unexpected answer and the usual request errors.
    pub async fn all(&self) -> Result<Vec<Value>> {
        let query = format!(
            "query SdkFavoriteLists($ids: [String!]!) {{ favoriteListV2(ids: $ids) {{ {FIELDS} }} }}"
        );
        let data = self.api.query(&query, json!({"ids": []}), true).await?;

        json::owned_objects(json::field(&data, "favoriteListV2"))
    }

    /// Reads one list. The id is upper-cased.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` before any request for an invalid id, `not_found` when AH
    /// returns no such list, otherwise the errors of [`Favorites::all`].
    pub async fn get(&self, id: &str) -> Result<Value> {
        let id = normalise(id)?;
        let query = format!(
            "query SdkFavoriteList($ids: [String!]!) {{ favoriteListV2(ids: $ids) {{ {FIELDS} }} }}"
        );
        let data = self.api.query(&query, json!({"ids": [id]}), true).await?;
        json::owned_objects(json::field(&data, "favoriteListV2"))?
            .into_iter()
            .next()
            .ok_or_else(|| {
                Error::new(
                    Reason::NotFound,
                    "AH did not return the requested favorite list.",
                )
            })
    }

    /// Creates a list. Never retried.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` before any request for a blank name or one longer than 100
    /// characters, `mutation_rejected` when AH does not confirm, otherwise the usual request
    /// errors with `outcome_unknown` set when the write may have been applied.
    pub async fn create(&self, name: &str) -> Result<Value> {
        if name.trim().is_empty() || name.chars().count() > 100 {
            return Err(Error::invalid_argument(
                "A list name must contain 1–100 characters.",
            ));
        }
        let query = format!(
            "mutation SdkFavoriteCreate($name: String!) {{ favoriteListAddV2(description: $name) {{ status errorMessage result {{ {FIELDS} }} }} }}"
        );
        let data = self.api.mutation(&query, json!({"name": name})).await?;
        let result = confirmed(&data, "favoriteListAddV2")?;

        json::object(result.get("result").filter(|r| !r.is_null()), true)
            .map(|o| Value::Object(o.clone()))
    }

    /// Adds a product to a list. Never retried.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` before any request for an invalid list id, a product id
    /// below 1 or a quantity outside 1 through 99, otherwise the errors of
    /// [`Favorites::create`].
    pub async fn add_product(&self, list_id: &str, product_id: u64, quantity: u32) -> Result<()> {
        if product_id < 1 || !(1..=99).contains(&quantity) {
            return Err(Error::invalid_argument(
                "Use a positive product ID and quantity 1–99.",
            ));
        }
        let id = normalise(list_id)?;
        let data = self
            .api
            .mutation(
                "mutation SdkFavoriteAdd($id: String!, $products: [FavoriteListProductMutation!]!) { favoriteListProductsAddV2(id: $id, products: $products) { status errorMessage } }",
                json!({"id": id, "products": [{"productId": product_id, "quantity": quantity}]}),
            )
            .await?;
        confirmed(&data, "favoriteListProductsAddV2").map(|_| ())
    }

    /// Removes items from a list. Uses the list item ids returned by [`Favorites::get`], not
    /// product ids. Never retried.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` before any request for an invalid list id, no items, more
    /// than 50 items or an invalid item id, otherwise the errors of [`Favorites::create`].
    pub async fn remove_items<S: AsRef<str> + Sync>(
        &self,
        list_id: &str,
        item_ids: &[S],
    ) -> Result<()> {
        if item_ids.is_empty() || item_ids.len() > 50 {
            return Err(Error::invalid_argument("Supply 1–50 list item IDs."));
        }
        let id = normalise(list_id)?;
        let items = item_ids
            .iter()
            .map(|item| normalise(item.as_ref()))
            .collect::<Result<Vec<_>>>()?;
        let data = self
            .api
            .mutation(
                "mutation SdkFavoriteRemove($id: String!, $items: [String!]!) { favoriteListProductsDeleteV2(id: $id, itemIds: $items) { status errorMessage } }",
                json!({"id": id, "items": items}),
            )
            .await?;
        confirmed(&data, "favoriteListProductsDeleteV2").map(|_| ())
    }
}

fn normalise(id: &str) -> Result<String> {
    let valid =
        (1..=100).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    if !valid {
        return Err(Error::invalid_argument("Invalid favorite list or item ID."));
    }

    Ok(id.to_ascii_uppercase())
}

fn confirmed<'a>(data: &'a Value, operation: &str) -> Result<&'a json::Object> {
    let result = json::object(json::field(data, operation), true)?;
    if result.get("status").and_then(Value::as_str) != Some("SUCCESS") {
        return Err(Error::new(
            Reason::MutationRejected,
            "AH did not confirm the favorite-list change. Read the list before retrying.",
        )
        .with_outcome_unknown(true));
    }

    Ok(result)
}
