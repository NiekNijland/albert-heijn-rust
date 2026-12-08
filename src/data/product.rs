use serde::ser::SerializeStruct;
use serde::{Serialize, Serializer};
use serde_json::Value;

use super::text::plain_text;
use crate::error::{Error, Result};
use crate::json;

/// A product card, optionally with the raw `tradeItem` of the detail endpoint.
///
/// Serialised as camelCase keys in declaration order, followed by `url` and `currency`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the fields mirror the wire format of AH product cards"
)]
pub struct Product {
    /// AH webshop id (`webshopId`).
    pub id: u64,
    /// Product title.
    pub title: String,
    /// Current price in cents, from `currentPrice` else `priceBeforeBonus`.
    pub price_cents: Option<u64>,
    /// Price before the bonus in cents.
    pub previous_price_cents: Option<u64>,
    /// Sales unit, for example `2 stuks`.
    pub unit: String,
    /// Image URL, kept only for `https://static.ah.nl`.
    pub image_url: Option<String>,
    /// Brand.
    pub brand: Option<String>,
    /// Main category name.
    pub category: Option<String>,
    /// Nutri-Score letter.
    pub nutri_score: Option<String>,
    /// True while the product is in the bonus.
    pub is_bonus: bool,
    /// Bonus mechanism, for example `2 voor 3`.
    pub bonus_description: Option<String>,
    /// True when the product can be ordered online.
    pub available_online: bool,
    /// True when the product can be ordered.
    pub is_orderable: bool,
    /// True for sponsored placements.
    pub is_sponsored: bool,
    /// True for age restricted products (`nix18`).
    pub age_restricted: bool,
    /// Plain text description: tags stripped, entities decoded, trimmed.
    pub description: String,
    /// Raw `tradeItem` of the detail endpoint, with AH's key order.
    pub trade_item: Option<Value>,
}

impl Product {
    /// Maps a product card of AH, optionally with the raw trade item.
    ///
    /// # Errors
    ///
    /// Returns an error with reason `invalid_response` when `webshopId` or `title` is missing
    /// or any field has the wrong type.
    pub fn from_card(card: &Value, trade_item: Option<Value>) -> Result<Self> {
        let empty = Value::Array(Vec::new());
        let images = json::objects(json::field(card, "images").or(Some(&empty)))?;
        let image = match images.first().and_then(|first| first.get("url")) {
            Some(url) if !url.is_null() => Some(json::string(Some(url))?),
            _ => None,
        };

        Ok(Self {
            id: json::unsigned(json::field(card, "webshopId"), 1)?,
            title: json::string(json::field(card, "title"))?.to_owned(),
            price_cents: json::cents(
                json::field(card, "currentPrice").or_else(|| json::field(card, "priceBeforeBonus")),
            )?,
            previous_price_cents: json::cents(json::field(card, "priceBeforeBonus"))?,
            unit: optional_text(card, "salesUnitSize")?.unwrap_or_default(),
            image_url: image.filter(|url| is_ah_image(url)).map(str::to_owned),
            brand: optional_text(card, "brand")?,
            category: optional_text(card, "mainCategory")?,
            nutri_score: optional_text(card, "nutriscore")?,
            is_bonus: json::boolean_or(json::field(card, "isBonus"), false)?,
            bonus_description: optional_text(card, "bonusMechanism")?,
            available_online: json::boolean_or(json::field(card, "availableOnline"), false)?,
            is_orderable: json::boolean_or(json::field(card, "isOrderable"), false)?,
            is_sponsored: json::boolean_or(json::field(card, "isSponsored"), false)?,
            age_restricted: json::boolean_or(json::field(card, "nix18"), false)?,
            description: plain_text(
                optional_text(card, "descriptionHighlights")?
                    .unwrap_or_default()
                    .as_str(),
            ),
            trade_item,
        })
    }

    /// Maps the `product` of the GraphQL `product(id:)` query, including its raw `tradeItem`.
    ///
    /// `priceV2.now.amount` and `priceV2.was.amount` become the price and the previous price,
    /// a present `priceV2.discount` marks a bonus product and gives the bonus description,
    /// `availability.online.status` of `AVAILABLE` means available online, the Nutri-Score
    /// comes from the `NUTRISCORE_<letter>` icon, the category is the first `taxonomyPath`
    /// entry (else the part of `category` before the `/`), the first `imagePack` large image
    /// is kept when it is on `https://static.ah.nl`, `salesUnitSize` is the unit and `summary`
    /// is the description.
    ///
    /// # Errors
    ///
    /// Returns an error with reason `invalid_response` when `id` or `title` is missing or any
    /// field has the wrong type.
    pub fn from_graphql(product: &Value) -> Result<Self> {
        let price = json::field(product, "priceV2");
        let amount = |key: &str| {
            price
                .and_then(|p| json::field(p, key))
                .and_then(|p| json::field(p, "amount"))
        };
        let discount = price.and_then(|p| json::field(p, "discount"));
        let availability = json::field(product, "availability");
        let online_status = availability
            .and_then(|a| json::field(a, "online"))
            .and_then(|o| json::field(o, "status"));

        Ok(Self {
            id: json::unsigned(json::field(product, "id"), 1)?,
            title: json::string(json::field(product, "title"))?.to_owned(),
            price_cents: json::cents(amount("now"))?,
            previous_price_cents: json::cents(amount("was"))?,
            unit: optional_text(product, "salesUnitSize")?.unwrap_or_default(),
            image_url: graphql_image(product)?.filter(|url| is_ah_image(url)),
            brand: optional_text(product, "brand")?,
            category: graphql_category(product)?,
            nutri_score: nutri_score(product)?,
            is_bonus: discount.is_some(),
            bonus_description: discount
                .map(|d| optional_text(d, "description"))
                .transpose()?
                .flatten(),
            available_online: online_status
                .map(|s| json::string(Some(s)))
                .transpose()?
                .is_some_and(|status| status == "AVAILABLE"),
            is_orderable: json::boolean_or(
                availability.and_then(|a| json::field(a, "isOrderable")),
                false,
            )?,
            is_sponsored: json::boolean_or(json::field(product, "isSponsored"), false)?,
            age_restricted: json::boolean_or(json::field(product, "ageCheck"), false)?,
            description: optional_text(product, "summary")?
                .unwrap_or_default()
                .trim()
                .to_owned(),
            trade_item: json::field(product, "tradeItem").cloned(),
        })
    }

    /// The product page on `www.ah.nl`.
    #[must_use]
    pub fn url(&self) -> String {
        format!("https://www.ah.nl/producten/product/wi{}", self.id)
    }
}

fn optional_text(card: &Value, key: &str) -> Result<Option<String>> {
    json::field(card, key)
        .map(|value| json::string(Some(value)).map(str::to_owned))
        .transpose()
}

/// The first large image of `imagePack`, which AH sends as a list of packs or as one pack,
/// each with a single image or a list of images.
fn graphql_image(product: &Value) -> Result<Option<String>> {
    let first = |value: Option<&Value>| match value {
        Some(Value::Array(items)) => items.first().cloned(),
        Some(other) if !other.is_null() => Some(other.clone()),
        _ => None,
    };
    let pack = first(json::field(product, "imagePack"));
    let large = first(pack.as_ref().and_then(|p| json::field(p, "large")));

    large
        .as_ref()
        .and_then(|image| json::field(image, "url"))
        .map(|url| json::string(Some(url)).map(str::to_owned))
        .transpose()
}

/// The main category: the name of the first `taxonomyPath` entry, else the part of `category`
/// before the `/`.
fn graphql_category(product: &Value) -> Result<Option<String>> {
    let path = json::field(product, "taxonomyPath")
        .map(|path| json::objects(Some(path)))
        .transpose()?;
    if let Some(name) = path
        .as_ref()
        .and_then(|p| p.first())
        .and_then(|n| n.get("name"))
    {
        return json::string(Some(name)).map(|n| Some(n.to_owned()));
    }

    Ok(optional_text(product, "category")?
        .map(|category| category.split('/').next().unwrap_or_default().to_owned()))
}

/// The Nutri-Score letter of the `NUTRISCORE_<letter>` icon.
fn nutri_score(product: &Value) -> Result<Option<String>> {
    let Some(icons) = json::field(product, "icons") else {
        return Ok(None);
    };
    let icons = icons.as_array().ok_or_else(|| Error::malformed(false))?;
    for icon in icons {
        let icon = json::string(Some(icon))?;
        if let Some(letter) = icon.strip_prefix("NUTRISCORE_").filter(|l| !l.is_empty()) {
            return Ok(Some(letter.to_owned()));
        }
    }

    Ok(None)
}

fn is_ah_image(url: &str) -> bool {
    url.strip_prefix("https://static.ah.nl")
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['/', '?', '#']))
}

impl Serialize for Product {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let mut state = serializer.serialize_struct("Product", 19)?;
        state.serialize_field("id", &self.id)?;
        state.serialize_field("title", &self.title)?;
        state.serialize_field("priceCents", &self.price_cents)?;
        state.serialize_field("previousPriceCents", &self.previous_price_cents)?;
        state.serialize_field("unit", &self.unit)?;
        state.serialize_field("imageUrl", &self.image_url)?;
        state.serialize_field("brand", &self.brand)?;
        state.serialize_field("category", &self.category)?;
        state.serialize_field("nutriScore", &self.nutri_score)?;
        state.serialize_field("isBonus", &self.is_bonus)?;
        state.serialize_field("bonusDescription", &self.bonus_description)?;
        state.serialize_field("availableOnline", &self.available_online)?;
        state.serialize_field("isOrderable", &self.is_orderable)?;
        state.serialize_field("isSponsored", &self.is_sponsored)?;
        state.serialize_field("ageRestricted", &self.age_restricted)?;
        state.serialize_field("description", &self.description)?;
        state.serialize_field("tradeItem", &self.trade_item)?;
        state.serialize_field("url", &self.url())?;
        state.serialize_field("currency", "EUR")?;
        state.end()
    }
}
