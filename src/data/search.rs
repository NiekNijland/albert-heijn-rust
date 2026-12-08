use std::fmt;
use std::str::FromStr;

use crate::error::{Error, Result};

/// Sort order of a product search.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum SortOrder {
    /// `RELEVANCE`, the default.
    #[default]
    Relevance,
    /// `PRICEHIGHLOW`.
    PriceHighLow,
    /// `PRICELOWHIGH`.
    PriceLowHigh,
    /// `TAXONOMY`.
    Taxonomy,
    /// `NUTRISCORE`.
    NutriScore,
}

impl SortOrder {
    /// The value sent to AH.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Relevance => "RELEVANCE",
            Self::PriceHighLow => "PRICEHIGHLOW",
            Self::PriceLowHigh => "PRICELOWHIGH",
            Self::Taxonomy => "TAXONOMY",
            Self::NutriScore => "NUTRISCORE",
        }
    }
}

impl fmt::Display for SortOrder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for SortOrder {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self> {
        match value {
            "RELEVANCE" => Ok(Self::Relevance),
            "PRICEHIGHLOW" => Ok(Self::PriceHighLow),
            "PRICELOWHIGH" => Ok(Self::PriceLowHigh),
            "TAXONOMY" => Ok(Self::Taxonomy),
            "NUTRISCORE" => Ok(Self::NutriScore),
            _ => Err(Error::invalid_argument("Unsupported product sort order.")),
        }
    }
}

/// Options of a product search. Pages are zero based.
///
/// ```
/// use albert_heijn::{SearchOptions, SortOrder};
///
/// let options = SearchOptions::new()
///     .with_query("melk")
///     .with_size(10)
///     .with_sort(SortOrder::PriceLowHigh);
///
/// assert!(options.validate().is_ok());
/// assert!(options.with_size(0).validate().is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchOptions {
    query: String,
    page: u32,
    size: u32,
    taxonomy_id: Option<u32>,
    sort: SortOrder,
    brand: Option<String>,
}

impl Default for SearchOptions {
    fn default() -> Self {
        Self {
            query: String::new(),
            page: 0,
            size: 30,
            taxonomy_id: None,
            sort: SortOrder::Relevance,
            brand: None,
        }
    }
}

impl SearchOptions {
    /// Creates options with an empty query, page 0, size 30 and relevance sorting.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the query (at most 200 characters).
    #[must_use]
    pub fn with_query<S: Into<String>>(mut self, query: S) -> Self {
        self.query = query.into();
        self
    }

    /// Sets the zero based page.
    #[must_use]
    pub const fn with_page(mut self, page: u32) -> Self {
        self.page = page;
        self
    }

    /// Sets the page size (1 through 100).
    #[must_use]
    pub const fn with_size(mut self, size: u32) -> Self {
        self.size = size;
        self
    }

    /// Restricts the search to a taxonomy node (at least 1).
    #[must_use]
    pub const fn with_taxonomy_id(mut self, taxonomy_id: u32) -> Self {
        self.taxonomy_id = Some(taxonomy_id);
        self
    }

    /// Sets the sort order.
    #[must_use]
    pub const fn with_sort(mut self, sort: SortOrder) -> Self {
        self.sort = sort;
        self
    }

    /// Restricts the search to a brand.
    #[must_use]
    pub fn with_brand<S: Into<String>>(mut self, brand: S) -> Self {
        self.brand = Some(brand.into());
        self
    }

    /// The query.
    #[must_use]
    pub fn query(&self) -> &str {
        &self.query
    }

    /// The zero based page.
    #[must_use]
    pub const fn page(&self) -> u32 {
        self.page
    }

    /// The page size.
    #[must_use]
    pub const fn size(&self) -> u32 {
        self.size
    }

    /// The taxonomy node.
    #[must_use]
    pub const fn taxonomy_id(&self) -> Option<u32> {
        self.taxonomy_id
    }

    /// The sort order.
    #[must_use]
    pub const fn sort(&self) -> SortOrder {
        self.sort
    }

    /// The brand.
    #[must_use]
    pub fn brand(&self) -> Option<&str> {
        self.brand.as_deref()
    }

    /// Checks the bounds. Searches validate before sending anything.
    ///
    /// # Errors
    ///
    /// Returns an error with reason `invalid_argument` when the query is longer than 200
    /// characters, the size is outside 1 through 100 or the taxonomy id is 0.
    pub fn validate(&self) -> Result<()> {
        if self.query.chars().count() > 200
            || !(1..=100).contains(&self.size)
            || self.taxonomy_id == Some(0)
        {
            return Err(Error::invalid_argument(
                "Use a query up to 200 characters, page >= 0, size 1–100, and a positive category ID.",
            ));
        }

        Ok(())
    }

    pub(crate) fn parameters(&self) -> Vec<(&'static str, String)> {
        let mut parameters = vec![
            ("query", self.query.clone()),
            ("page", self.page.to_string()),
            ("size", self.size.to_string()),
            ("sortOn", self.sort.as_str().to_owned()),
        ];
        if let Some(taxonomy_id) = self.taxonomy_id {
            parameters.push(("taxonomyId", taxonomy_id.to_string()));
        }
        if let Some(brand) = &self.brand {
            parameters.push(("brand", brand.clone()));
        }

        parameters
    }
}
