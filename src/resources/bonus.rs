use std::fmt;
use std::sync::Arc;

use serde_json::{Value, json};

use crate::api::ApiClient;
use crate::data::BonusPromotionOptions;
use crate::error::{Error, Result};
use crate::json;
use crate::queries;
use crate::support::dates::{amsterdam_date, is_valid_date};

/// Bonus periods, sections, promotions and categories. Anonymous profiles can use all of it.
#[derive(Clone)]
pub struct Bonus {
    api: Arc<ApiClient>,
}

impl fmt::Debug for Bonus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Bonus").finish_non_exhaustive()
    }
}

impl Bonus {
    pub(crate) const fn new(api: Arc<ApiClient>) -> Self {
        Self { api }
    }

    /// Lists the bonus periods with their section names and promotion types, as raw JSON.
    ///
    /// # Errors
    ///
    /// Returns `invalid_response` for an unexpected answer and the usual request errors.
    pub async fn periods(&self) -> Result<Vec<Value>> {
        let data = self
            .api
            .get("/mobile-services/bonuspage/v3/metadata", Vec::new(), false)
            .await?;

        json::owned_objects(json::field(&data, "periods"))
    }

    /// Fetches one bonus section as raw JSON. Sections contain promotion groups, not
    /// necessarily individually purchasable products. `date` defaults to today in
    /// Europe/Amsterdam.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` before any request for a blank category (or one longer than
    /// 200 characters) or a date that is not a real `YYYY-MM-DD`; otherwise
    /// `invalid_response` and the usual request errors.
    pub async fn section(&self, category: &str, date: Option<&str>) -> Result<Value> {
        let date = date.map_or_else(|| amsterdam_date(self.api.clock().now()), str::to_owned);
        if !is_valid_date(&date) || category.trim().is_empty() || category.chars().count() > 200 {
            return Err(Error::invalid_argument(
                "Supply a Bonus category from periods() and a valid YYYY-MM-DD date.",
            ));
        }
        let response = self
            .api
            .get(
                "/mobile-services/bonuspage/v2/section",
                vec![
                    ("application", "AHWEBSHOP".to_owned()),
                    ("date", date),
                    ("promotionType", "NATIONAL".to_owned()),
                    ("category", category.to_owned()),
                ],
                false,
            )
            .await?;
        json::object(Some(&response), false)?;

        Ok(response)
    }

    /// Lists promotions through GraphQL: the whole current week (all types, including ETOS and
    /// Gall & Gall) in one call, the spotlight, or one group with its `products`. Money is
    /// `{amount}` in euros and `productIds` lists the webshop ids of a promotion.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` before any request when the options are invalid,
    /// `invalid_response` for an unexpected answer, and the usual request errors.
    pub async fn promotions(&self, options: &BonusPromotionOptions) -> Result<Vec<Value>> {
        options.validate()?;
        let query = if options.is_group() {
            queries::BONUS_GROUP
        } else {
            queries::BONUS_PROMOTIONS
        };
        let data = self.api.query(query, options.variables(), false).await?;

        json::root_objects(&data, "bonusPromotions")
    }

    /// Lists the Bonus categories (`id`, `title`, `type`, `images`) through GraphQL.
    ///
    /// # Errors
    ///
    /// Returns `invalid_response` for an unexpected answer and the usual request errors.
    pub async fn categories(&self) -> Result<Vec<Value>> {
        let data = self
            .api
            .query(queries::BONUS_CATEGORIES, json!({"i": {}}), false)
            .await?;

        json::root_objects(&data, "bonusCategories")
    }
}
