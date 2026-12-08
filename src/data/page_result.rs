use serde::ser::SerializeStruct;
use serde::{Serialize, Serializer};
use serde_json::Value;

/// What the page parser extracted from one HTML page.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PageContent {
    /// The page title.
    pub title: String,
    /// Taxonomy nodes and category links, first writer wins per id.
    pub categories: Vec<Value>,
    /// Product ids in order of first appearance.
    pub product_ids: Vec<u64>,
    /// JSON-LD `Recipe` objects with the original key order.
    pub recipes: Vec<Value>,
    /// Site-relative links under `/producten`, `/allerhande`, `/bonus` and `/winkels`.
    pub links: Vec<String>,
}

impl PageContent {
    /// Adds the final URL of the page.
    #[must_use]
    pub fn into_result<S: Into<String>>(self, url: S) -> PageResult {
        PageResult {
            url: url.into(),
            title: self.title,
            categories: self.categories,
            product_ids: self.product_ids,
            recipes: self.recipes,
            links: self.links,
        }
    }
}

/// A fetched and parsed page of `www.ah.nl`.
///
/// Serialised as `url, title, categories, productIds, recipes, links`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PageResult {
    /// The final URL after redirects.
    pub url: String,
    /// The page title.
    pub title: String,
    /// Taxonomy nodes and category links, first writer wins per id.
    pub categories: Vec<Value>,
    /// Product ids in order of first appearance.
    pub product_ids: Vec<u64>,
    /// JSON-LD `Recipe` objects with the original key order.
    pub recipes: Vec<Value>,
    /// Site-relative links under `/producten`, `/allerhande`, `/bonus` and `/winkels`.
    pub links: Vec<String>,
}

impl Serialize for PageResult {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut state = serializer.serialize_struct("PageResult", 6)?;
        state.serialize_field("url", &self.url)?;
        state.serialize_field("title", &self.title)?;
        state.serialize_field("categories", &self.categories)?;
        state.serialize_field("productIds", &self.product_ids)?;
        state.serialize_field("recipes", &self.recipes)?;
        state.serialize_field("links", &self.links)?;
        state.end()
    }
}
