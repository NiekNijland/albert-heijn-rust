//! Captured AH responses, embedded in the crate for tests of consumers.

/// A product search response (`/mobile-services/product/search/v2`).
#[must_use]
pub const fn search_json() -> &'static str {
    include_str!("../../tests/fixtures/search.json")
}

/// A category search response with taxonomy nodes.
#[must_use]
pub const fn category_json() -> &'static str {
    include_str!("../../tests/fixtures/category.json")
}

/// A GraphQL response of the `product(id:)` query (product 129400, with trade item).
#[must_use]
pub const fn product_graphql_json() -> &'static str {
    include_str!("../../tests/fixtures/ah-2026-12/product-129400.json")
}

/// The bonus metadata response (`/mobile-services/bonuspage/v3/metadata`).
#[must_use]
pub const fn bonus_json() -> &'static str {
    include_str!("../../tests/fixtures/bonus.json")
}

/// A schema.org `Recipe` JSON-LD document.
#[must_use]
pub const fn recipe_json() -> &'static str {
    include_str!("../../tests/fixtures/recipe.json")
}

const CAPTURES: &[(&str, &str)] = &[
    (
        "addressSearch.json",
        include_str!("../../tests/fixtures/ah-2026-12/addressSearch.json"),
    ),
    (
        "bargainItems-error.json",
        include_str!("../../tests/fixtures/ah-2026-12/bargainItems-error.json"),
    ),
    (
        "bonusCategories.json",
        include_str!("../../tests/fixtures/ah-2026-12/bonusCategories.json"),
    ),
    (
        "bonusPeriods.json",
        include_str!("../../tests/fixtures/ah-2026-12/bonusPeriods.json"),
    ),
    (
        "bonusPromotions-group-821736.json",
        include_str!("../../tests/fixtures/ah-2026-12/bonusPromotions-group-821736.json"),
    ),
    (
        "bonusPromotions-spotlight.json",
        include_str!("../../tests/fixtures/ah-2026-12/bonusPromotions-spotlight.json"),
    ),
    (
        "bonusPromotions.json",
        include_str!("../../tests/fixtures/ah-2026-12/bonusPromotions.json"),
    ),
    (
        "orderDeliverySlots.json",
        include_str!("../../tests/fixtures/ah-2026-12/orderDeliverySlots.json"),
    ),
    (
        "pickupLocations-error.json",
        include_str!("../../tests/fixtures/ah-2026-12/pickupLocations-error.json"),
    ),
    (
        "product-129400.json",
        include_str!("../../tests/fixtures/ah-2026-12/product-129400.json"),
    ),
    (
        "product-1525.json",
        include_str!("../../tests/fixtures/ah-2026-12/product-1525.json"),
    ),
    (
        "product-485120.json",
        include_str!("../../tests/fixtures/ah-2026-12/product-485120.json"),
    ),
    (
        "product-543332.json",
        include_str!("../../tests/fixtures/ah-2026-12/product-543332.json"),
    ),
    (
        "product-582865.json",
        include_str!("../../tests/fixtures/ah-2026-12/product-582865.json"),
    ),
    (
        "product-584740.json",
        include_str!("../../tests/fixtures/ah-2026-12/product-584740.json"),
    ),
    (
        "product-missing-error.json",
        include_str!("../../tests/fixtures/ah-2026-12/product-missing-error.json"),
    ),
    (
        "productAlternatives.json",
        include_str!("../../tests/fixtures/ah-2026-12/productAlternatives.json"),
    ),
    (
        "productAutosuggest-error.json",
        include_str!("../../tests/fixtures/ah-2026-12/productAutosuggest-error.json"),
    ),
    (
        "productCrossSellsV2.json",
        include_str!("../../tests/fixtures/ah-2026-12/productCrossSellsV2.json"),
    ),
    (
        "productOtherSorts.json",
        include_str!("../../tests/fixtures/ah-2026-12/productOtherSorts.json"),
    ),
    (
        "productTaxonomyById-1192.json",
        include_str!("../../tests/fixtures/ah-2026-12/productTaxonomyById-1192.json"),
    ),
    (
        "productTaxonomyById-6401.json",
        include_str!("../../tests/fixtures/ah-2026-12/productTaxonomyById-6401.json"),
    ),
    (
        "productTaxonomyByName-kaas.json",
        include_str!("../../tests/fixtures/ah-2026-12/productTaxonomyByName-kaas.json"),
    ),
    (
        "productTaxonomyPath.json",
        include_str!("../../tests/fixtures/ah-2026-12/productTaxonomyPath.json"),
    ),
    (
        "productTopLevelTaxonomies.json",
        include_str!("../../tests/fixtures/ah-2026-12/productTopLevelTaxonomies.json"),
    ),
    (
        "products-batch.json",
        include_str!("../../tests/fixtures/ah-2026-12/products-batch.json"),
    ),
    (
        "recipe-1303275.json",
        include_str!("../../tests/fixtures/ah-2026-12/recipe-1303275.json"),
    ),
    (
        "recipeAutoSuggestions.json",
        include_str!("../../tests/fixtures/ah-2026-12/recipeAutoSuggestions.json"),
    ),
    (
        "recipeProductSuggestionsV2.json",
        include_str!("../../tests/fixtures/ah-2026-12/recipeProductSuggestionsV2.json"),
    ),
    (
        "recipeSearchV2-filters.json",
        include_str!("../../tests/fixtures/ah-2026-12/recipeSearchV2-filters.json"),
    ),
    (
        "recipeSearchV2.json",
        include_str!("../../tests/fixtures/ah-2026-12/recipeSearchV2.json"),
    ),
    (
        "recipeSuggestionsForProductId.json",
        include_str!("../../tests/fixtures/ah-2026-12/recipeSuggestionsForProductId.json"),
    ),
    (
        "recipeSummaries.json",
        include_str!("../../tests/fixtures/ah-2026-12/recipeSummaries.json"),
    ),
    (
        "recipeSummary.json",
        include_str!("../../tests/fixtures/ah-2026-12/recipeSummary.json"),
    ),
    (
        "recipesRelatedToRecipe.json",
        include_str!("../../tests/fixtures/ah-2026-12/recipesRelatedToRecipe.json"),
    ),
    (
        "rest-bonuspage-v2-section-kaas.json",
        include_str!("../../tests/fixtures/ah-2026-12/rest-bonuspage-v2-section-kaas.json"),
    ),
    (
        "rest-bonuspage-v2-section-spotlight.json",
        include_str!("../../tests/fixtures/ah-2026-12/rest-bonuspage-v2-section-spotlight.json"),
    ),
    (
        "rest-bonuspage-v3-metadata.json",
        include_str!("../../tests/fixtures/ah-2026-12/rest-bonuspage-v3-metadata.json"),
    ),
    (
        "rest-products-by-ids.json",
        include_str!("../../tests/fixtures/ah-2026-12/rest-products-by-ids.json"),
    ),
    (
        "rest-search-v2.json",
        include_str!("../../tests/fixtures/ah-2026-12/rest-search-v2.json"),
    ),
    (
        "search-suggestions.json",
        include_str!("../../tests/fixtures/ah-2026-12/search-suggestions.json"),
    ),
    (
        "searchCategory-2390.json",
        include_str!("../../tests/fixtures/ah-2026-12/searchCategory-2390.json"),
    ),
    (
        "searchProducts-bonus.json",
        include_str!("../../tests/fixtures/ah-2026-12/searchProducts-bonus.json"),
    ),
    (
        "searchProducts-brand.json",
        include_str!("../../tests/fixtures/ah-2026-12/searchProducts-brand.json"),
    ),
    (
        "storesGeoLocationSuggestions.json",
        include_str!("../../tests/fixtures/ah-2026-12/storesGeoLocationSuggestions.json"),
    ),
    (
        "storesInformation-5606.json",
        include_str!("../../tests/fixtures/ah-2026-12/storesInformation-5606.json"),
    ),
    (
        "storesSearch-location.json",
        include_str!("../../tests/fixtures/ah-2026-12/storesSearch-location.json"),
    ),
    (
        "storesSearch-postalcode.json",
        include_str!("../../tests/fixtures/ah-2026-12/storesSearch-postalcode.json"),
    ),
];

/// A sanitised capture of 2026-12-07 by file name, for example `"recipe-1303275.json"`.
///
/// Returns `None` for an unknown name.
#[must_use]
pub fn capture(name: &str) -> Option<&'static str> {
    CAPTURES
        .iter()
        .find(|(file, _)| *file == name)
        .map(|(_, body)| *body)
}
