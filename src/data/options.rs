//! Option objects of the Phase 2 operations. Every one has a `validate` method that the
//! accessors call before any I/O, and builder style `with_*` setters.

use serde_json::{Value, json};

use crate::error::{Error, Result};
use crate::support::dates::is_valid_date;

fn text(value: &str, max: usize, what: &str) -> Result<()> {
    if value.trim().is_empty() || value.chars().count() > max {
        return Err(Error::invalid_argument(format!(
            "{what} must contain 1-{max} characters."
        )));
    }

    Ok(())
}

fn slug(value: &str, what: &str) -> Result<()> {
    let valid = (1..=100).contains(&value.len())
        && value.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'.' | b'_')
        });
    if !valid {
        return Err(Error::invalid_argument(format!(
            "{what} must be a lowercase slug of 1-100 characters."
        )));
    }

    Ok(())
}

/// Validates and normalises a Dutch postal code (`1012JS` or `1012 js`) to `1012JS`.
pub(crate) fn postal_code(value: &str) -> Result<String> {
    let compact: String = value.chars().filter(|c| *c != ' ').collect();
    let bytes = compact.as_bytes();
    let valid = value.matches(' ').count() <= 1
        && bytes.len() == 6
        && bytes.first().is_some_and(|b| (b'1'..=b'9').contains(b))
        && bytes
            .get(1..4)
            .is_some_and(|d| d.iter().all(u8::is_ascii_digit))
        && bytes
            .get(4..6)
            .is_some_and(|l| l.iter().all(u8::is_ascii_alphabetic))
        && (!value.contains(' ') || value.as_bytes().get(4) == Some(&b' '));
    if !valid {
        return Err(Error::invalid_argument(
            "Supply a Dutch postal code like 1012JS.",
        ));
    }

    Ok(compact.to_ascii_uppercase())
}

/// Sort field of a recipe search.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RecipeSort {
    /// `NEWEST`.
    Newest,
    /// `POPULAR`.
    Popular,
    /// `TOTAL_TIME`.
    TotalTime,
}

impl RecipeSort {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Newest => "NEWEST",
            Self::Popular => "POPULAR",
            Self::TotalTime => "TOTAL_TIME",
        }
    }
}

/// Sort direction of a recipe search.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SortDirection {
    /// `ASC`.
    Ascending,
    /// `DESC`.
    Descending,
}

impl SortDirection {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Ascending => "ASC",
            Self::Descending => "DESC",
        }
    }
}

/// Options of [`Recipes::search`](crate::resources::Recipes::search).
///
/// ```
/// use albert_heijn::data::{RecipeSearchOptions, RecipeSort, SortDirection};
///
/// let options = RecipeSearchOptions::new()
///     .with_query("pasta")
///     .with_filter("menugang", ["voorgerecht"])
///     .with_sort(RecipeSort::Newest, SortDirection::Descending)
///     .with_size(20);
///
/// assert!(options.validate().is_ok());
/// assert!(options.with_size(101).validate().is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipeSearchOptions {
    query: Option<String>,
    filters: Vec<(String, Vec<String>)>,
    sort: Option<(RecipeSort, SortDirection)>,
    start: u32,
    size: u32,
}

impl Default for RecipeSearchOptions {
    fn default() -> Self {
        Self {
            query: None,
            filters: Vec::new(),
            sort: None,
            start: 0,
            size: 10,
        }
    }
}

impl RecipeSearchOptions {
    /// Creates options for the first ten recipes without a query.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the search text (at most 200 characters).
    #[must_use]
    pub fn with_query<S: Into<String>>(mut self, query: S) -> Self {
        self.query = Some(query.into());
        self
    }

    /// Adds a filter: a group such as `menugang` and one or more values.
    #[must_use]
    pub fn with_filter<G, I, V>(mut self, group: G, values: I) -> Self
    where
        G: Into<String>,
        I: IntoIterator<Item = V>,
        V: Into<String>,
    {
        self.filters
            .push((group.into(), values.into_iter().map(Into::into).collect()));
        self
    }

    /// Sets the sort field and direction.
    #[must_use]
    pub const fn with_sort(mut self, sort: RecipeSort, direction: SortDirection) -> Self {
        self.sort = Some((sort, direction));
        self
    }

    /// Sets the result offset (not a page number).
    #[must_use]
    pub const fn with_start(mut self, start: u32) -> Self {
        self.start = start;
        self
    }

    /// Sets the number of results (1 through 100; AH silently answers 10 above 100).
    #[must_use]
    pub const fn with_size(mut self, size: u32) -> Self {
        self.size = size;
        self
    }

    /// The result offset.
    #[must_use]
    pub const fn start(&self) -> u32 {
        self.start
    }

    /// The number of results.
    #[must_use]
    pub const fn size(&self) -> u32 {
        self.size
    }

    /// Checks the bounds.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` for a blank or too long query, a size outside 1 through 100,
    /// a blank filter group or a filter without values.
    pub fn validate(&self) -> Result<()> {
        if let Some(query) = &self.query {
            text(query, 200, "The search text")?;
        }
        if !(1..=100).contains(&self.size) {
            return Err(Error::invalid_argument("Use a size of 1-100."));
        }
        for (group, values) in &self.filters {
            text(group, 100, "A filter group")?;
            if values.is_empty() || values.len() > 50 {
                return Err(Error::invalid_argument("A filter needs 1-50 values."));
            }
            for value in values {
                text(value, 100, "A filter value")?;
            }
        }

        Ok(())
    }

    pub(crate) fn variables(&self) -> Value {
        let filters = (!self.filters.is_empty()).then(|| {
            self.filters
                .iter()
                .map(|(group, values)| json!({"group": group, "values": values}))
                .collect::<Vec<_>>()
        });

        json!({
            "text": self.query,
            "start": self.start,
            "size": self.size,
            "filters": filters,
            "sortBy": self.sort.map(|(sort, _)| sort.as_str()),
            "sortOrder": self.sort.map(|(_, direction)| direction.as_str()),
        })
    }
}

/// Options of [`Bonus::promotions`](crate::resources::Bonus::promotions): the whole current
/// week by default, the spotlight, or one promotion group with its products.
///
/// ```
/// use albert_heijn::data::BonusPromotionOptions;
///
/// let options = BonusPromotionOptions::new().with_period("2026-12-07", "2026-12-13");
///
/// assert!(options.validate().is_ok());
/// assert!(BonusPromotionOptions::new().with_group("").validate().is_err());
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BonusPromotionOptions {
    group: Option<String>,
    period: Option<(String, String)>,
    spotlight: bool,
    promotion_type: Option<String>,
}

impl BonusPromotionOptions {
    /// Creates options for all promotions of the current week.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns one promotion group by id, for example `821736`, including its products.
    #[must_use]
    pub fn with_group<S: Into<String>>(mut self, group: S) -> Self {
        self.group = Some(group.into());
        self
    }

    /// Restricts the promotions to a period, both dates as `YYYY-MM-DD`.
    #[must_use]
    pub fn with_period<S: Into<String>>(mut self, start: S, end: S) -> Self {
        self.period = Some((start.into(), end.into()));
        self
    }

    /// Returns only the spotlight promotions.
    #[must_use]
    pub const fn with_spotlight(mut self) -> Self {
        self.spotlight = true;
        self
    }

    /// Restricts the promotions to a type such as `NATIONAL`, `ETOS` or `GALL`.
    #[must_use]
    pub fn with_promotion_type<S: Into<String>>(mut self, promotion_type: S) -> Self {
        self.promotion_type = Some(promotion_type.into());
        self
    }

    /// Checks the values.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` for a blank group, a date that is not a real `YYYY-MM-DD`,
    /// an end before the start, or a promotion type that is not upper case letters.
    pub fn validate(&self) -> Result<()> {
        if let Some(group) = &self.group {
            text(group, 100, "A promotion group id")?;
        }
        if let Some((start, end)) = &self.period
            && (!is_valid_date(start) || !is_valid_date(end) || end < start)
        {
            return Err(Error::invalid_argument(
                "Use real YYYY-MM-DD dates with the end on or after the start.",
            ));
        }
        if let Some(kind) = &self.promotion_type
            && (kind.is_empty()
                || kind.len() > 40
                || !kind.bytes().all(|b| b.is_ascii_uppercase() || b == b'_'))
        {
            return Err(Error::invalid_argument(
                "A promotion type is written in upper case letters, for example NATIONAL.",
            ));
        }

        Ok(())
    }

    pub(crate) fn is_group(&self) -> bool {
        self.group.is_some()
    }

    pub(crate) fn variables(&self) -> Value {
        let mut input = serde_json::Map::new();
        if let Some(group) = &self.group {
            input.insert("id".to_owned(), json!(group));
        }
        if let Some((start, end)) = &self.period {
            input.insert("periodStart".to_owned(), json!(start));
            input.insert("periodEnd".to_owned(), json!(end));
        }
        if self.spotlight {
            input.insert("spotlight".to_owned(), json!(true));
        }
        if let Some(kind) = &self.promotion_type {
            input.insert("promotionType".to_owned(), json!(kind));
        }

        json!({ "i": input })
    }
}

/// A store lookup by postal code or by coordinates.
///
/// ```
/// use albert_heijn::data::StoreQuery;
///
/// let query = StoreQuery::new().with_postal_code("1012 JS").with_limit(3);
///
/// assert!(query.validate().is_ok());
/// assert!(StoreQuery::new().validate().is_err());
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct StoreQuery {
    postal_code: Option<String>,
    location: Option<(f64, f64)>,
    limit: u32,
    start: u32,
}

impl Default for StoreQuery {
    fn default() -> Self {
        Self {
            postal_code: None,
            location: None,
            limit: 10,
            start: 0,
        }
    }
}

impl StoreQuery {
    /// Creates a query that still needs a postal code or a location.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Searches around a Dutch postal code.
    #[must_use]
    pub fn with_postal_code<S: Into<String>>(mut self, postal_code: S) -> Self {
        self.postal_code = Some(postal_code.into());
        self
    }

    /// Searches around coordinates.
    #[must_use]
    pub const fn with_location(mut self, latitude: f64, longitude: f64) -> Self {
        self.location = Some((latitude, longitude));
        self
    }

    /// Sets the number of stores (1 through 50, default 10).
    #[must_use]
    pub const fn with_limit(mut self, limit: u32) -> Self {
        self.limit = limit;
        self
    }

    /// Sets the offset in the distance ranking.
    #[must_use]
    pub const fn with_start(mut self, start: u32) -> Self {
        self.start = start;
        self
    }

    /// Checks the values.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` unless exactly one of postal code and location is set, the
    /// postal code is Dutch, the coordinates are finite and in range, or the limit is outside
    /// 1 through 50.
    pub fn validate(&self) -> Result<()> {
        match (&self.postal_code, self.location) {
            (Some(code), None) => {
                postal_code(code)?;
            }
            (None, Some((latitude, longitude))) => {
                if !(latitude.is_finite()
                    && longitude.is_finite()
                    && (-90.0..=90.0).contains(&latitude)
                    && (-180.0..=180.0).contains(&longitude))
                {
                    return Err(Error::invalid_argument(
                        "Use a latitude of -90 to 90 and a longitude of -180 to 180.",
                    ));
                }
            }
            _ => {
                return Err(Error::invalid_argument(
                    "Supply either a postal code or a location.",
                ));
            }
        }
        if !(1..=50).contains(&self.limit) {
            return Err(Error::invalid_argument("Use a limit of 1-50."));
        }

        Ok(())
    }

    pub(crate) fn variables(&self) -> Result<Value> {
        self.validate()?;
        let filter = match (&self.postal_code, self.location) {
            (Some(code), _) => json!({"postalCode": postal_code(code)?}),
            (None, Some((latitude, longitude))) => {
                json!({"location": {"latitude": latitude, "longitude": longitude}})
            }
            (None, None) => Value::Null,
        };

        Ok(json!({"f": filter, "l": self.limit, "s": self.start}))
    }
}

/// A delivery address for [`Delivery::slots`](crate::resources::Delivery::slots).
///
/// ```
/// use albert_heijn::data::DeliveryAddress;
///
/// let address = DeliveryAddress::new("1506 MA", 11, "Zaandam", "Provincialeweg");
///
/// assert!(address.validate().is_ok());
/// assert!(DeliveryAddress::new("1506", 11, "Zaandam", "Provincialeweg").validate().is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeliveryAddress {
    postal_code: String,
    house_number: u32,
    house_number_extra: Option<String>,
    city: String,
    street: String,
}

impl DeliveryAddress {
    /// Creates an address. The street and city are those returned by
    /// [`Delivery::address`](crate::resources::Delivery::address).
    #[must_use]
    pub fn new<P, C, S>(postal_code: P, house_number: u32, city: C, street: S) -> Self
    where
        P: Into<String>,
        C: Into<String>,
        S: Into<String>,
    {
        Self {
            postal_code: postal_code.into(),
            house_number,
            house_number_extra: None,
            city: city.into(),
            street: street.into(),
        }
    }

    /// Sets the house number addition.
    #[must_use]
    pub fn with_house_number_extra<S: Into<String>>(mut self, extra: S) -> Self {
        self.house_number_extra = Some(extra.into());
        self
    }

    /// Checks the values.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` for a postal code that is not Dutch, a house number of 0, or
    /// a blank city, street or addition.
    pub fn validate(&self) -> Result<()> {
        postal_code(&self.postal_code)?;
        if self.house_number < 1 {
            return Err(Error::invalid_argument(
                "The house number must be at least 1.",
            ));
        }
        text(&self.city, 100, "The city")?;
        text(&self.street, 100, "The street")?;
        if let Some(extra) = &self.house_number_extra {
            text(extra, 20, "The house number addition")?;
        }

        Ok(())
    }

    pub(crate) fn variables(&self) -> Result<Value> {
        self.validate()?;
        let mut address = serde_json::Map::new();
        address.insert(
            "postalCode".to_owned(),
            json!(postal_code(&self.postal_code)?),
        );
        address.insert("houseNumber".to_owned(), json!(self.house_number));
        if let Some(extra) = &self.house_number_extra {
            address.insert("houseNumberExtra".to_owned(), json!(extra));
        }
        address.insert("city".to_owned(), json!(self.city));
        address.insert("street".to_owned(), json!(self.street));
        address.insert("countryCode".to_owned(), json!("NLD"));

        Ok(json!({ "a": address }))
    }
}

/// Sort of [`Search::products`](crate::resources::Search::products).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum SearchSort {
    /// `RELEVANCE`, the default.
    #[default]
    Relevance,
    /// `PRICE_LOW_HIGH`.
    PriceLowHigh,
}

impl SearchSort {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Relevance => "RELEVANCE",
            Self::PriceLowHigh => "PRICE_LOW_HIGH",
        }
    }
}

/// Options of [`Search::products`](crate::resources::Search::products): a query with facets.
///
/// ```
/// use albert_heijn::data::{SearchProductsOptions, SearchSort};
///
/// let options = SearchProductsOptions::new("kaas")
///     .with_brand("old-amsterdam")
///     .with_bonus_only()
///     .with_nutri_scores(["a", "b"])
///     .with_sort(SearchSort::PriceLowHigh);
///
/// assert!(options.validate().is_ok());
/// assert!(options.with_size(41).validate().is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchProductsOptions {
    query: String,
    sort: SearchSort,
    page: u32,
    size: u32,
    brands: Vec<String>,
    bonus_only: bool,
    nutri_scores: Vec<String>,
    diets: Vec<String>,
}

impl SearchProductsOptions {
    /// Creates options for the first 30 results of a query.
    #[must_use]
    pub fn new<S: Into<String>>(query: S) -> Self {
        Self {
            query: query.into(),
            sort: SearchSort::Relevance,
            page: 0,
            size: 30,
            brands: Vec::new(),
            bonus_only: false,
            nutri_scores: Vec::new(),
            diets: Vec::new(),
        }
    }

    /// Sets the sort.
    #[must_use]
    pub const fn with_sort(mut self, sort: SearchSort) -> Self {
        self.sort = sort;
        self
    }

    /// Sets the zero based page.
    #[must_use]
    pub const fn with_page(mut self, page: u32) -> Self {
        self.page = page;
        self
    }

    /// Sets the page size (1 through 40, the limit of AH).
    #[must_use]
    pub const fn with_size(mut self, size: u32) -> Self {
        self.size = size;
        self
    }

    /// Adds a brand facet value, the slug of the brand (`old-amsterdam`).
    #[must_use]
    pub fn with_brand<S: Into<String>>(mut self, brand: S) -> Self {
        self.brands.push(brand.into());
        self
    }

    /// Keeps only products in the bonus.
    #[must_use]
    pub const fn with_bonus_only(mut self) -> Self {
        self.bonus_only = true;
        self
    }

    /// Keeps only products with one of the Nutri-Scores (`a` through `e`).
    #[must_use]
    pub fn with_nutri_scores<I, S>(mut self, scores: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.nutri_scores = scores.into_iter().map(Into::into).collect();
        self
    }

    /// Keeps only products that fit one of the diets (slugs such as `vegetarisch`).
    #[must_use]
    pub fn with_diets<I, S>(mut self, diets: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.diets = diets.into_iter().map(Into::into).collect();
        self
    }

    /// Checks the values.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` for a blank or too long query, a size outside 1 through 40,
    /// a Nutri-Score other than `a` through `e` or an invalid brand or diet slug.
    pub fn validate(&self) -> Result<()> {
        text(&self.query, 200, "The query")?;
        if !(1..=40).contains(&self.size) {
            return Err(Error::invalid_argument("Use a size of 1-40."));
        }
        if self.brands.len() > 20 || self.diets.len() > 20 || self.nutri_scores.len() > 5 {
            return Err(Error::invalid_argument("Too many facet values."));
        }
        for value in self.brands.iter().chain(&self.diets) {
            slug(value, "A facet value")?;
        }
        if self
            .nutri_scores
            .iter()
            .any(|score| !matches!(score.as_str(), "a" | "b" | "c" | "d" | "e"))
        {
            return Err(Error::invalid_argument(
                "A Nutri-Score is one of a, b, c, d or e.",
            ));
        }

        Ok(())
    }

    pub(crate) fn variables(&self) -> Result<Value> {
        self.validate()?;
        let mut facets = Vec::new();
        let mut facet = |label: &str, values: Vec<Value>| {
            if !values.is_empty() {
                facets.push(json!({"label": label, "values": {"values": values}}));
            }
        };
        facet(
            "product.brand.name",
            self.brands.iter().map(|b| json!(b)).collect(),
        );
        facet(
            "bonus",
            if self.bonus_only {
                vec![json!(true)]
            } else {
                Vec::new()
            },
        );
        facet(
            "product.properties.nutri-score",
            self.nutri_scores.iter().map(|s| json!(s)).collect(),
        );
        facet(
            "product.properties.dieet",
            self.diets.iter().map(|d| json!(d)).collect(),
        );
        let mut search_input = json!({"page": {"number": self.page, "size": self.size}});
        if let (false, Some(object)) = (facets.is_empty(), search_input.as_object_mut()) {
            object.insert("facets".to_owned(), Value::Array(facets));
        }

        Ok(json!({"input": {
            "query": self.query,
            "sortType": self.sort.as_str(),
            "searchInput": search_input,
        }}))
    }
}
