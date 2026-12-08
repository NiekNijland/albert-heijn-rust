use std::collections::BTreeSet;
use std::fmt;
use std::sync::Arc;

use serde_json::{Value, json};

use crate::api::ApiClient;
use crate::error::{Error, Reason, Result};
use crate::json;

const FIELDS: &str = "summary { orderId state quantity price { totalPrice { amount } discount { amount } } } itemsInList { id quantity } itemsInOrder { id quantity isClosed }";

/// One line of [`Basket::add_many`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BasketItem {
    /// Product id, at least 1.
    pub id: u64,
    /// Quantity to add, 1 through 99.
    pub quantity: u32,
}

impl BasketItem {
    /// Creates an item.
    #[must_use]
    pub const fn new(id: u64, quantity: u32) -> Self {
        Self { id, quantity }
    }
}

/// The shopping basket of a member profile. Needs a connected member profile.
///
/// Writes are sent exactly once and never retried; after an error with
/// [`outcome_unknown`](crate::Error::outcome_unknown) read the basket before trying again.
/// There is no checkout, payment or order placement.
#[derive(Clone)]
pub struct Basket {
    api: Arc<ApiClient>,
    cart_lock: Arc<tokio::sync::Mutex<()>>,
}

impl fmt::Debug for Basket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Basket").finish_non_exhaustive()
    }
}

impl Basket {
    pub(crate) const fn new(api: Arc<ApiClient>, cart_lock: Arc<tokio::sync::Mutex<()>>) -> Self {
        Self { api, cart_lock }
    }

    /// Reads the basket as raw JSON.
    ///
    /// # Errors
    ///
    /// Returns `authentication` for the anonymous or an unconnected profile,
    /// `invalid_response` for an unexpected answer and the usual request errors.
    pub async fn get(&self) -> Result<Value> {
        let query = format!("query SdkBasket {{ basket {{ {FIELDS} }} }}");
        let data = self.api.query(&query, json!({}), true).await?;

        json::object(json::field(&data, "basket"), false).map(|o| Value::Object(o.clone()))
    }

    /// Increments the quantity of a product by `quantity`. Never retried.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` before any request for an id below 1 or a quantity outside
    /// 1 through 99; `graphql` or `mutation_rejected` when AH does not confirm; otherwise the
    /// usual request errors, with `outcome_unknown` set when the write may have been applied.
    pub async fn add(&self, product_id: u64, quantity: u32) -> Result<Value> {
        validate(product_id, quantity, 1)?;

        self.change(
            "basketItemsAdd",
            "BasketMutation",
            json!([{"id": product_id, "quantity": quantity, "description": null}]),
        )
        .await
    }

    /// Sets the absolute quantity of a product; 0 removes it. Never retried.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` before any request for an id below 1 or a quantity above 99,
    /// otherwise the errors of [`Basket::add`].
    pub async fn set_quantity(&self, product_id: u64, quantity: u32) -> Result<Value> {
        validate(product_id, quantity, 0)?;
        if quantity == 0 {
            return self.remove(product_id).await;
        }

        self.change(
            "basketItemsUpdate",
            "BasketMutation",
            json!([{"id": product_id, "quantity": quantity, "description": null}]),
        )
        .await
    }

    /// Removes a product. Never retried.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` before any request for an id below 1, otherwise the errors
    /// of [`Basket::add`].
    pub async fn remove(&self, product_id: u64) -> Result<Value> {
        validate(product_id, 0, 0)?;

        self.change(
            "basketItemsDelete",
            "BasketDelete",
            json!([{"id": product_id, "description": null}]),
        )
        .await
    }

    /// Adds 1 through 50 distinct products in one request. Never retried.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` before any request for an empty or longer list, duplicate
    /// ids, an id below 1 or a quantity outside 1 through 99, otherwise the errors of
    /// [`Basket::add`].
    pub async fn add_many(&self, items: &[BasketItem]) -> Result<Value> {
        if items.is_empty() || items.len() > 50 {
            return Err(Error::invalid_argument(
                "Supply between 1 and 50 basket items.",
            ));
        }
        let mut seen = BTreeSet::new();
        let mut payload = Vec::with_capacity(items.len());
        for item in items {
            validate(item.id, item.quantity, 1)?;
            if !seen.insert(item.id) {
                return Err(Error::invalid_argument(
                    "Duplicate product IDs are not allowed in one basket operation.",
                ));
            }
            payload.push(json!({"id": item.id, "quantity": item.quantity, "description": null}));
        }

        self.change("basketItemsAdd", "BasketMutation", Value::Array(payload))
            .await
    }

    /// Like [`Basket::add`], but first reads the basket and refuses to change it when it is
    /// linked to an order. While one checked call runs for a client and profile, another fails at once with `token_busy`.
    ///
    /// This is a precheck, not an atomic guarantee: another process or the AH app can link an
    /// order between the read and the write.
    ///
    /// # Errors
    ///
    /// Returns `order_protected` when the basket is linked to an order or its shopping-list
    /// context cannot be established, `token_busy` while another checked change of the same
    /// client and profile is running, otherwise the errors of [`Basket::add`].
    pub async fn add_checked(&self, product_id: u64, quantity: u32) -> Result<Value> {
        validate(product_id, quantity, 1)?;
        let _guard = self.lock()?;
        Self::assert_no_order_context(&self.get().await?)?;

        self.add(product_id, quantity).await
    }

    /// Like [`Basket::set_quantity`], with the order precheck of [`Basket::add_checked`].
    ///
    /// # Errors
    ///
    /// Returns `order_protected` when the basket is linked to an order, otherwise the errors
    /// of [`Basket::set_quantity`].
    pub async fn set_quantity_checked(&self, product_id: u64, quantity: u32) -> Result<Value> {
        validate(product_id, quantity, 0)?;
        let _guard = self.lock()?;
        Self::assert_no_order_context(&self.get().await?)?;

        self.set_quantity(product_id, quantity).await
    }

    /// Checks that a basket read by [`Basket::get`] is not linked to an order: `summary.orderId`
    /// and `summary.state` must be present and null, and `itemsInOrder` must be null or empty.
    ///
    /// # Errors
    ///
    /// Returns `order_protected` when the basket is linked to an order or the keys are
    /// missing, and `invalid_response` when `summary` or `itemsInOrder` have the wrong shape.
    pub fn assert_no_order_context(basket: &Value) -> Result<()> {
        let summary = json::object(json::field(basket, "summary"), false)?;
        let order_items = match basket.get("itemsInOrder") {
            Some(Value::Null) => Vec::new(),
            other => json::objects(other)?,
        };
        let unlinked = |key: &str| summary.get(key).is_some_and(Value::is_null);

        if unlinked("orderId") && unlinked("state") && order_items.is_empty() {
            return Ok(());
        }

        Err(Error::new(
            Reason::OrderProtected,
            "This basket is linked to an order or its separate shopping-list context could not be established. Cart changes are blocked.",
        ))
    }

    fn lock(&self) -> Result<tokio::sync::MutexGuard<'_, ()>> {
        self.cart_lock.try_lock().map_err(|_error| {
            Error::new(
                Reason::TokenBusy,
                "Another cart operation is running. Read the basket before retrying.",
            )
        })
    }

    async fn change(&self, operation: &str, input_type: &str, items: Value) -> Result<Value> {
        let query = format!(
            "mutation SdkBasketChange($items: [{input_type}!]!) {{ {operation}(items: $items) {{ status errorMessage result {{ {FIELDS} }} }} }}"
        );
        let data = self.api.mutation(&query, json!({ "items": items })).await?;
        let result = json::object(json::field(&data, operation), true)?;
        if result.get("status").and_then(Value::as_str) != Some("SUCCESS") {
            return Err(Error::new(
                Reason::MutationRejected,
                "AH did not confirm the basket change. Read the basket before trying again.",
            )
            .with_outcome_unknown(true));
        }

        json::object(result.get("result").filter(|r| !r.is_null()), true)
            .map(|o| Value::Object(o.clone()))
    }
}

fn validate(id: u64, quantity: u32, minimum: u32) -> Result<()> {
    if id < 1 || quantity < minimum || quantity > 99 {
        return Err(Error::invalid_argument(format!(
            "Use a positive product ID and quantity {minimum}–99."
        )));
    }

    Ok(())
}
