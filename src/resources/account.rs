use std::fmt;
use std::sync::Arc;

use serde_json::{Value, json};

use crate::api::ApiClient;
use crate::error::{Error, Result};
use crate::json;

/// The member profile, receipts and active order. Needs a connected member profile.
#[derive(Clone)]
pub struct Account {
    api: Arc<ApiClient>,
}

impl fmt::Debug for Account {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Account").finish_non_exhaustive()
    }
}

impl Account {
    pub(crate) const fn new(api: Arc<ApiClient>) -> Self {
        Self { api }
    }

    /// The member profile as raw JSON (`id` and `name`).
    ///
    /// # Errors
    ///
    /// Returns `authentication` for the anonymous or an unconnected profile,
    /// `invalid_response` for an unexpected answer and the usual request errors.
    pub async fn profile(&self) -> Result<Value> {
        let data = self
            .api
            .query(
                "query SdkMember { member { id name { first last } } }",
                json!({}),
                true,
            )
            .await?;

        member_object(&data, "member")
    }

    /// Lists point-of-sale receipts, as raw JSON with AH's amounts.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` before any request when `limit` is outside 1 through 100,
    /// otherwise the errors of [`Account::profile`].
    pub async fn receipts(&self, offset: u32, limit: u32) -> Result<Vec<Value>> {
        if !(1..=100).contains(&limit) {
            return Err(Error::invalid_argument("Use offset >= 0 and limit 1–100."));
        }
        let data = self
            .api
            .query(
                "query SdkReceipts($offset: Int!, $limit: Int!) { posReceiptsPage(pagination: {offset: $offset, limit: $limit}) { posReceipts { id dateTime totalAmount { amount } } } }",
                json!({"offset": offset, "limit": limit}),
                true,
            )
            .await?;
        let page = json::object(json::field(&data, "posReceiptsPage"), false)?;

        json::owned_objects(page.get("posReceipts"))
    }

    /// One receipt with its products and discounts, as raw JSON.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` before any request for a blank id or one longer than 200
    /// characters, otherwise the errors of [`Account::profile`].
    pub async fn receipt(&self, id: &str) -> Result<Value> {
        if id.trim().is_empty() || id.chars().count() > 200 {
            return Err(Error::invalid_argument(
                "Supply a receipt ID from receipts().",
            ));
        }
        let data = self
            .api
            .query(
                "query SdkReceipt($id: String!) { posReceiptDetails(id: $id) { id products { id quantity name price { amount } amount { amount } } discounts { name amount { amount } } } }",
                json!({"id": id}),
                true,
            )
            .await?;

        member_object(&data, "posReceiptDetails")
    }

    /// The active order summary as raw JSON.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`Account::profile`].
    pub async fn active_order(&self) -> Result<Value> {
        let data = self
            .api
            .get(
                "/mobile-services/order/v1/summaries/active",
                vec![("sortBy", "DEFAULT".to_owned())],
                true,
            )
            .await?;
        json::object(Some(&data), false)?;

        Ok(data)
    }
}

fn member_object(data: &Value, key: &str) -> Result<Value> {
    json::object(json::field(data, key), false).map(|o| Value::Object(o.clone()))
}
