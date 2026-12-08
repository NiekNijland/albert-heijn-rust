use serde_json::{Value, json};

use crate::data::{Product, ProductPage, TokenSet};
use crate::support::HttpResponse;

/// Builds [`Product`] values for tests.
#[derive(Debug, Clone, Copy)]
pub struct ProductFactory;

impl ProductFactory {
    /// A product with id 129400 and price 3.19 euro.
    #[must_use]
    pub fn make() -> Product {
        Self::with(129_400, "AH Avocado eetrijp", 319)
    }

    /// A product with the given id, title and price in cents.
    #[must_use]
    pub fn with<S: Into<String>>(id: u64, title: S, price_cents: u64) -> Product {
        Product {
            id,
            title: title.into(),
            price_cents: Some(price_cents),
            previous_price_cents: None,
            unit: "1 stuk".to_owned(),
            image_url: None,
            brand: Some("AH".to_owned()),
            category: Some("Groente, aardappelen".to_owned()),
            nutri_score: None,
            is_bonus: false,
            bonus_description: None,
            available_online: true,
            is_orderable: true,
            is_sponsored: false,
            age_restricted: false,
            description: String::new(),
            trade_item: None,
        }
    }

    /// The JSON of a search card for the given values, as AH sends it.
    #[must_use]
    pub fn card_json(id: u64, title: &str, euros: f64, is_bonus: bool) -> Value {
        json!({"webshopId": id, "title": title, "currentPrice": euros, "isBonus": is_bonus})
    }
}

/// Builds [`ProductPage`] values and search responses for tests.
#[derive(Debug, Clone, Copy)]
pub struct ProductPageFactory;

impl ProductPageFactory {
    /// A page with the given products, page number and total number of pages.
    #[must_use]
    pub fn make(products: Vec<Product>, number: u64, total_pages: u64) -> ProductPage {
        ProductPage {
            total_elements: u64::try_from(products.len())
                .unwrap_or(0)
                .saturating_mul(total_pages),
            products,
            number,
            size: 30,
            total_pages,
            filters: Vec::new(),
            categories: Vec::new(),
        }
    }

    /// The JSON body of a search response for the given card JSON values.
    #[must_use]
    pub fn response_json(cards: &[Value], number: u64, total_pages: u64) -> Value {
        json!({
            "page": {"number": number, "size": 30, "totalElements": cards.len() as u64 * total_pages, "totalPages": total_pages},
            "products": cards,
        })
    }
}

/// Builds [`TokenSet`] values for tests.
#[derive(Debug, Clone, Copy)]
pub struct TokenSetFactory;

impl TokenSetFactory {
    /// A member token that is usable for two hours after `now`.
    #[must_use]
    pub fn member(now: i64) -> TokenSet {
        TokenSet::new(
            "member-access",
            Some("member-refresh".to_owned()),
            now + 7200,
            true,
        )
    }

    /// An anonymous token that is usable for two hours after `now`.
    #[must_use]
    pub fn anonymous(now: i64) -> TokenSet {
        TokenSet::new("anonymous-access", None, now + 7200, false)
    }

    /// A member token that expired.
    #[must_use]
    pub fn expired_member() -> TokenSet {
        TokenSet::new("expired-access", Some("member-refresh".to_owned()), 0, true)
    }
}

/// The HTTP response of a token endpoint.
#[must_use]
pub fn token_response(
    access_token: &str,
    refresh_token: Option<&str>,
    expires_in: i64,
) -> HttpResponse {
    let mut body = json!({"access_token": access_token, "expires_in": expires_in});
    if let (Some(refresh), Some(object)) = (refresh_token, body.as_object_mut()) {
        object.insert(
            "refresh_token".to_owned(),
            Value::String(refresh.to_owned()),
        );
    }

    HttpResponse::json(200, &body)
}

/// The HTTP response of a GraphQL operation with the given `data`.
#[must_use]
pub fn graphql_response(data: &Value) -> HttpResponse {
    HttpResponse::json(200, &json!({ "data": data }))
}
