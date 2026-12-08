use serde::ser::SerializeStruct;
use serde::{Serialize, Serializer};
use serde_json::Value;

use super::Product;
use crate::error::Result;
use crate::json;

/// One page of search results. Pages are zero based.
///
/// Serialised in declaration order, followed by `hasNextPage`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ProductPage {
    /// Products of this page. Sponsored products beyond the page size are preserved.
    pub products: Vec<Product>,
    /// Zero based page number.
    pub number: u64,
    /// Page size.
    pub size: u64,
    /// Total number of matching products.
    pub total_elements: u64,
    /// Total number of pages.
    pub total_pages: u64,
    /// Raw filters with AH's original field names.
    pub filters: Vec<Value>,
    /// Raw taxonomy nodes (`taxonomyNodes`).
    pub categories: Vec<Value>,
}

impl ProductPage {
    /// Maps a search response of AH.
    ///
    /// # Errors
    ///
    /// Returns an error with reason `invalid_response` when the response does not have the
    /// expected shape.
    pub fn from_response(data: &Value) -> Result<Self> {
        let page = json::field(data, "page");
        json::object(page, false)?;
        let products = json::objects(json::field(data, "products"))?
            .into_iter()
            .map(|card| Product::from_card(&Value::Object(card.clone()), None))
            .collect::<Result<Vec<_>>>()?;
        let empty = Value::Array(vec![]);

        Ok(Self {
            products,
            number: json::unsigned(page.and_then(|p| json::field(p, "number")), 0)?,
            size: json::unsigned(page.and_then(|p| json::field(p, "size")), 1)?,
            total_elements: json::unsigned(page.and_then(|p| json::field(p, "totalElements")), 0)?,
            total_pages: json::unsigned(page.and_then(|p| json::field(p, "totalPages")), 0)?,
            filters: json::owned_objects(json::field(data, "filters").or(Some(&empty)))?,
            categories: json::owned_objects(json::field(data, "taxonomyNodes").or(Some(&empty)))?,
        })
    }

    /// True when `number + 1 < total_pages`.
    #[must_use]
    pub const fn has_next_page(&self) -> bool {
        self.number.saturating_add(1) < self.total_pages
    }
}

impl Serialize for ProductPage {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let mut state = serializer.serialize_struct("ProductPage", 8)?;
        state.serialize_field("products", &self.products)?;
        state.serialize_field("number", &self.number)?;
        state.serialize_field("size", &self.size)?;
        state.serialize_field("totalElements", &self.total_elements)?;
        state.serialize_field("totalPages", &self.total_pages)?;
        state.serialize_field("filters", &self.filters)?;
        state.serialize_field("categories", &self.categories)?;
        state.serialize_field("hasNextPage", &self.has_next_page())?;
        state.end()
    }
}
