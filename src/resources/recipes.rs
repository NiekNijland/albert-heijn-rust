use std::fmt;
use std::sync::Arc;

use serde_json::{Value, json};

use crate::api::ApiClient;
use crate::data::RecipeSearchOptions;
use crate::error::{Error, Result};
use crate::json;
use crate::queries;

const RECIPE_PATH: &str = "/allerhande/recept/R-R";

/// Recipes through the GraphQL API: search, detail, suggestions and shoppable ingredients.
/// Anonymous profiles can use all of it. Results are AH's JSON with its original field names.
#[derive(Clone)]
pub struct Recipes {
    api: Arc<ApiClient>,
}

impl fmt::Debug for Recipes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Recipes").finish_non_exhaustive()
    }
}

impl Recipes {
    pub(crate) const fn new(api: Arc<ApiClient>) -> Self {
        Self { api }
    }

    /// Searches recipes: `{page: {total, hasNextPage}, correctedSearchTerm, filters, result}`
    /// where `result` holds recipe summaries with `id`, `title`, `slug`, times, rating, images,
    /// servings and nutrition. A recipe page is `/allerhande/recept/R-R<id>/<slug>`.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` before any request when the options are invalid,
    /// `invalid_response` for an unexpected answer, and the usual request errors.
    pub async fn search(&self, options: &RecipeSearchOptions) -> Result<Value> {
        options.validate()?;
        let data = self
            .api
            .query(queries::RECIPE_SEARCH, options.variables(), false)
            .await?;

        json::root_object(&data, "recipeSearchV2")
    }

    /// Fetches one recipe with ingredients, steps, nutrition, servings and times. Accepts the
    /// numeric id (`"1303275"`), a recipe path or a recipe URL
    /// (`https://www.ah.nl/allerhande/recept/R-R1303275/...`).
    ///
    /// Text such as the ingredient `text` can contain HTML entities, which are returned as AH
    /// sent them.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` before any request when no recipe id can be read from the
    /// argument, `not_found` when AH knows no such recipe, otherwise the errors of
    /// [`Recipes::search`].
    pub async fn get(&self, id_or_url: &str) -> Result<Value> {
        let id = recipe_id(id_or_url)?;
        let data = self
            .api
            .lookup(queries::RECIPE_DETAIL, json!({ "id": id }))
            .await?;

        json::lookup_root(&data, "recipe", "recipe").cloned()
    }

    /// Autocomplete suggestions for a recipe search text.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` for a blank query or one longer than 200 characters,
    /// otherwise the errors of [`Recipes::search`].
    pub async fn suggest(&self, query: &str) -> Result<Vec<String>> {
        if query.trim().is_empty() || query.chars().count() > 200 {
            return Err(Error::invalid_argument("Supply 1-200 search characters."));
        }
        let data = self
            .api
            .query(
                queries::RECIPE_AUTO_SUGGESTIONS,
                json!({ "query": query }),
                false,
            )
            .await?;
        let list = json::field(&data, "recipeAutoSuggestions")
            .and_then(Value::as_array)
            .ok_or_else(|| Error::malformed(false))?;

        list.iter()
            .map(|item| json::string(Some(item)).map(str::to_owned))
            .collect()
    }

    /// Recipes related to a recipe, as `{id, title}` objects.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` for an id below 1, otherwise the errors of
    /// [`Recipes::search`].
    pub async fn related(&self, id: u64) -> Result<Vec<Value>> {
        positive(id)?;
        let data = self
            .api
            .query(queries::RECIPES_RELATED, json!({ "recipeId": id }), false)
            .await?;

        json::root_objects(&data, "recipesRelatedToRecipe")
    }

    /// Recipes that use a product, as `{id, title}` objects.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` for a product id below 1, otherwise the errors of
    /// [`Recipes::search`].
    pub async fn for_product(&self, product_id: u64) -> Result<Vec<Value>> {
        positive(product_id)?;
        let data = self
            .api
            .query(
                queries::RECIPES_FOR_PRODUCT,
                json!({ "productId": product_id }),
                false,
            )
            .await?;

        json::root_objects(&data, "recipeSuggestionsForProductId")
    }

    /// Maps the ingredients of a recipe to purchasable products, scaled to `servings` (1
    /// through 100; the recipe's own servings when `None`). Each element has the
    /// `ingredient`, `optional` and a `productSuggestion` that is null for pantry items. It
    /// never changes the basket.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` for an id below 1 or servings outside 1 through 100,
    /// otherwise the errors of [`Recipes::search`].
    pub async fn ingredient_products(&self, id: u64, servings: Option<u32>) -> Result<Vec<Value>> {
        positive(id)?;
        if servings.is_some_and(|s| !(1..=100).contains(&s)) {
            return Err(Error::invalid_argument("Use servings of 1-100."));
        }
        let mut options = json!({ "recipeId": id });
        if let (Some(servings), Some(object)) = (servings, options.as_object_mut()) {
            object.insert("numberOfServings".to_owned(), json!(servings));
        }
        let data = self
            .api
            .query(queries::RECIPE_SHOPPABLE, json!({ "o": options }), false)
            .await?;

        json::root_objects(&data, "recipeProductSuggestionsV2")
    }
}

fn positive(id: u64) -> Result<()> {
    if id < 1 {
        return Err(Error::invalid_argument(
            "Recipe and product IDs must be positive.",
        ));
    }

    Ok(())
}

/// Reads the recipe id from a number or the number in `/allerhande/recept/R-R<id>`.
fn recipe_id(value: &str) -> Result<u64> {
    let invalid = || Error::invalid_argument("Supply a recipe ID or an AH recipe URL.");
    let value = value.trim();
    let digits = if value.bytes().all(|b| b.is_ascii_digit()) {
        value
    } else {
        let path = value.strip_prefix("https://www.ah.nl").unwrap_or(value);
        let path = path.split(['?', '#']).next().unwrap_or_default();
        let rest = path.strip_prefix(RECIPE_PATH).ok_or_else(invalid)?;
        let end = rest
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(rest.len());
        if rest
            .get(end..)
            .is_some_and(|tail| !(tail.is_empty() || tail.starts_with('/')))
        {
            return Err(invalid());
        }

        rest.get(..end).unwrap_or_default()
    };

    digits
        .parse::<u64>()
        .ok()
        .filter(|id| *id >= 1)
        .ok_or_else(invalid)
}
