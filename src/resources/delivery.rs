use std::fmt;
use std::sync::Arc;

use serde_json::{Value, json};

use crate::api::ApiClient;
use crate::data::DeliveryAddress;
use crate::data::options::postal_code;
use crate::error::{Error, Result};
use crate::json;
use crate::queries;

/// Delivery availability and slots, read-only: it never books a slot. Addresses are personal
/// data, so the crate never logs or stores them. Anonymous profiles can use all of it.
#[derive(Clone)]
pub struct Delivery {
    api: Arc<ApiClient>,
}

impl fmt::Debug for Delivery {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Delivery").finish_non_exhaustive()
    }
}

impl Delivery {
    pub(crate) const fn new(api: Arc<ApiClient>) -> Self {
        Self { api }
    }

    /// Completes an address from a postal code and house number and tells whether delivery is
    /// available: `{isComplete, isValid, isDeliveryAvailable, address}`.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` before any request for a postal code that is not Dutch, a
    /// house number of 0 or a blank suffix, `invalid_response` for an unexpected answer, and
    /// the usual request errors.
    pub async fn address(
        &self,
        postal: &str,
        house_number: u32,
        suffix: Option<&str>,
    ) -> Result<Value> {
        let postal = postal_code(postal)?;
        if house_number < 1 || suffix.is_some_and(|s| s.trim().is_empty() || s.chars().count() > 20)
        {
            return Err(Error::invalid_argument(
                "Supply a house number of at least 1 and a suffix of 1-20 characters.",
            ));
        }
        let mut address = json!({
            "postalCode": postal,
            "houseNumber": house_number,
            "countryCode": "NLD",
        });
        if let (Some(suffix), Some(object)) = (suffix, address.as_object_mut()) {
            object.insert("houseNumberExtra".to_owned(), json!(suffix));
        }
        let data = self
            .api
            .query(queries::ADDRESS_SEARCH, json!({ "a": address }), false)
            .await?;

        json::root_object(&data, "addressSearch")
    }

    /// The delivery slots of the next days for an address, read-only: one object per day with
    /// its `slots`. Timestamps are UTC, the `*Formatted` fields are local time.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` before any request for an invalid address, otherwise the
    /// errors of [`Delivery::address`].
    pub async fn slots(&self, address: &DeliveryAddress) -> Result<Vec<Value>> {
        let data = self
            .api
            .query(queries::DELIVERY_SLOTS, address.variables()?, false)
            .await?;

        json::root_objects(&data, "orderDeliverySlots")
    }
}
