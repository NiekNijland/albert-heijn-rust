//! The GraphQL documents. They are copied verbatim from the verified documents of the API
//! findings (validated live on 2026-12-07) and must not be changed casually.

pub(crate) const PRODUCT_DETAIL: &str = "query ProductDetail($productId: Int!) {
  product(id: $productId) {
    id hqId title brand category summary highlights highlight additionalInformation
    icons salesUnitSize webPath ageCheck privateLabel isSponsored isSample minBestBeforeDays
    isDeactivated isMedicine isMedicalDevice shopType
    priceV2 {
      now { amount formattedV2 }
      was { amount }
      unitInfo { description price { amount formattedV2 } }
      discount { segmentId description type promotionType segmentType subtitle wasPriceVisible productCount multipleItemPromotion smartLabel }
      promotionLabel { tiers { mechanism description } }
    }
    availability { isOrderable isVisible availabilityLabel maxUnits online { status } offline { status } unavailableForOrder { status availableFrom } }
    imagePack { small { url width height } medium { url width height } large { url width height } }
    taxonomyPath { id name slugifiedName active }
    tradeItem {
      gtin gln
      contents { netContents servingSize drainedWeight servingsPerPackage statement eMark }
      ingredients { statement nonfoodIngredientStatement allergens { list contains mayContain freeFrom } }
      nutritions { basisQuantity basisQuantityDescription servingSize servingSizeDescription preparationState dailyValueIntakeReference nutrients { type name value superscript dailyValue } }
      storage { lifeSpan }
      origin { provenance }
      usage { ageDescription servingSuggestion precautions }
      contact { name address }
      marketing { description }
    }
  }
}";

pub(crate) const PRODUCT_TRADE_ITEM: &str = "query ProductTradeItem($productId: Int!) {
  product(id: $productId) {
    tradeItem {
      gtin gln
      contents { netContents servingSize drainedWeight servingsPerPackage statement eMark }
      ingredients { statement nonfoodIngredientStatement allergens { list contains mayContain freeFrom } }
      nutritions { basisQuantity basisQuantityDescription servingSize servingSizeDescription preparationState dailyValueIntakeReference nutrients { type name value superscript dailyValue } }
      storage { lifeSpan }
      origin { provenance }
      usage { ageDescription servingSuggestion precautions }
      contact { name address }
      marketing { description }
    }
  }
}";

pub(crate) const CROSS_SELLS: &str = "query ProductCrossSells($productId: Int!, $limit: Int!, $offset: Int!) {
  productCrossSellsV2(input: {productId: $productId, limit: $limit, offset: $offset}) {
    model { name version }
    products { id title brand salesUnitSize priceV2 { now { amount } was { amount } } availability { isOrderable } }
  }
}";

pub(crate) const ALTERNATIVES: &str = "query ProductAlternatives($productId: Int!, $size: PageSize!) {
  productAlternatives(id: $productId, size: $size) {
    products { id title brand salesUnitSize priceV2 { now { amount } was { amount } discount { description } } availability { isOrderable } }
  }
}";

pub(crate) const OTHER_SORTS: &str = "query ProductOtherSorts($productId: Int!) {
  productOtherSorts(id: $productId) { id title salesUnitSize }
}";

pub(crate) const CONVERT_ID: &str = "query ProductConvertId($sourceId: Int!) {
  productConvertId(sourceId: $sourceId)
}";

pub(crate) const RECIPE_SEARCH: &str = "query RecipeSearch($text: String, $start: Int, $size: PageSize, $filters: [RecipeSearchQueryFilter!], $sortBy: RecipeSearchSortOption, $sortOrder: RecipeSortOrderOption) {
  recipeSearchV2(searchText: $text, start: $start, size: $size, filters: $filters, sortBy: $sortBy, sortOrder: $sortOrder) {
    page { total hasNextPage }
    correctedSearchTerm
    filters { label name filters { name label group count selected } }
    result {
      id title slug alternateTitle diet courses publishedAt modifiedAt
      time { cook oven wait } rating { count average }
      images { rendition url width height }
      serving { number servingType min max scale isChangeable }
      nutrition { energy { name value unit } carbohydrates { name value unit } sugar { name value unit } sodium { name value unit } protein { name value unit } fat { name value unit } saturatedFat { name value unit } fibers { name value unit } }
      nutriScore author { origin { type hostName url } } flags tags { key value } matchedIngredientsNumber
    }
  }
}";

pub(crate) const RECIPE_DETAIL: &str = "query RecipeDetail($id: Int!) {
  recipe(id: $id) {
    id title alternateTitle description href slugifiedTitle publishedAt modifiedAt
    cookTime ovenTime waitTime spiciness
    servings { number servingType min max scale isChangeable }
    ingredients { id name { singular plural } quantity quantityUnit { singular plural } text servingsScale curatedBonus }
    preparation { steps summary }
    nutritions { energy { name value unit } carbohydrates { name value unit } sugar { name value unit } sodium { name value unit } protein { name value unit } fat { name value unit } saturatedFat { name value unit } fibers { name value unit } }
    nutriScore rating { count average }
    courses cuisines classifications flags tags { key value }
    images { rendition url width height }
    author { origin { type hostName url } }
    tips { type value }
    kitchenAppliances { name quantity scalable text }
    magazines { title date number issueSlug type }
    meta { title description }
    videos { preparation { id title href duration } }
  }
}";

pub(crate) const RECIPE_AUTO_SUGGESTIONS: &str = "query RecipeAutoSuggestions($query: String!) {
  recipeAutoSuggestions(query: $query)
}";

pub(crate) const RECIPES_RELATED: &str = "query RecipesRelated($recipeId: Int!) {
  recipesRelatedToRecipe(recipeId: $recipeId) { id title }
}";

pub(crate) const RECIPES_FOR_PRODUCT: &str = "query RecipesForProduct($productId: Int!) {
  recipeSuggestionsForProductId(productId: $productId) { id title }
}";

pub(crate) const RECIPE_SHOPPABLE: &str = "query RecipeShoppable($o: RecipeProductSuggestionV2Input!) {
  recipeProductSuggestionsV2(options: $o) {
    index optional
    ingredient { id name quantityFloat quantityUnit additionalInfo completeText rawIngredientText description { singular plural } }
    productSuggestion { id quantity proposer product { id title brand salesUnitSize priceV2 { now { amount } was { amount } } } }
  }
}";

pub(crate) const TOP_LEVEL_TAXONOMIES: &str = "query TopLevelTaxonomies {
  productTopLevelTaxonomies { id name slug }
}";

pub(crate) const TAXONOMY_BY_ID: &str = "query Tax($id: Int!) { productTaxonomyById(id: $id) { id name slug active ageCheck totalProductCount topLevelImage parents children } }";

pub(crate) const TAXONOMY_BY_NAME: &str = "query TaxByName($slug: String!) { productTaxonomyByName(slugifiedName: $slug) { id name slug active ageCheck totalProductCount topLevelImage parents children } }";

pub(crate) const TAXONOMY_PATH: &str = "query TaxPath($productIds: [Int!]!) { productTaxonomyPath(productIds: $productIds) { id name slugifiedName active } }";

pub(crate) const BONUS_CATEGORIES: &str = "query BonusCategories($i: PromotionSearchInput) {
  bonusCategories(input: $i) { id title untranslatedTitle type images { url width height } }
}";

pub(crate) const BONUS_PROMOTIONS: &str = "query BonusPromos($i: PromotionSearchInput) {
  bonusPromotions(input: $i) {
    id hqId title subtitle segmentType promotionType exampleText extraDescriptions productCount category
    periodStart periodEnd periodDescription storeOnly webPath singleProductPromotion
    price { now { amount } was { amount } label } images { url title width height } legacyBonusMechanism productIds
    promotionLabels { topText centerText bottomText }
  }
}";

pub(crate) const BONUS_GROUP: &str = "query BonusGroup($i: PromotionSearchInput) {
  bonusPromotions(input: $i) {
    id title productCount promotionLabels { topText centerText bottomText }
    products { id title brand salesUnitSize icons availability { isOrderable }
      priceV2 { now { amount } was { amount } discount { description promotionType segmentType } promotionLabel { tiers { mechanism description } } } }
  }
}";

pub(crate) const STORES_SEARCH: &str =
    "query StoresSearch($f: StoresFilterInput, $l: Int, $s: Int) {
  storesSearch(filter: $f, limit: $l, start: $s) {
    pageInfo { total hasNextPage }
    result {
      id name phone storeType distance
      address { street houseNumber houseNumberExtra postalCode city countryCode }
      geoLocation { latitude longitude }
      services { code description shortDescription }
      openingDays { dayName date type openingHour { openFrom openUntil } }
    }
    aggregation { storeTypes { type count } }
  }
}";

pub(crate) const STORE_INFORMATION: &str = "query StoresInformation($id: Int!) {
  storesInformation(id: $id) {
    id name phone storeType distance
    address { street houseNumber houseNumberExtra postalCode city countryCode }
    geoLocation { latitude longitude }
    services { code description shortDescription }
    openingDays { dayName date type openingHour { openFrom openUntil } }
  }
}";

pub(crate) const STORE_SUGGESTIONS: &str = "query StoresGeoLocationSuggestions($search: String!) {
  storesGeoLocationSuggestions(search: $search) { description match { position length } geoLocation { latitude longitude } }
}";

pub(crate) const ADDRESS_SEARCH: &str = "query Addr($a: AddressPartialInput!) {
  addressSearch(address: $a) { isComplete isValid isDeliveryAvailable address { street houseNumber houseNumberExtra postalCode city countryCode } }
}";

pub(crate) const DELIVERY_SLOTS: &str = "query Slots($a: MemberAddressInput!) {
  orderDeliverySlots(address: $a) {
    date dateFormatted isFullyBooked
    slots { startTime startTimeFormatted endTime endTimeFormatted day isFullyBooked shiftCode serviceCharge { price { amount } defaultPrice { amount } } }
  }
}";

pub(crate) const SEARCH_SUGGESTIONS: &str = "query SearchSuggestions($query: String!) {
  search(query: $query) { label value href type icon suggestions { label value href type icon } }
}";

pub(crate) const SEARCH_PRODUCTS: &str = "query SearchProducts($input: SearchProductsInput!) {
  searchProducts(input: $input) {
    totalFound searchId
    products { id title brand salesUnitSize icons priceV2 { now { amount } was { amount } discount { description promotionType } } availability { isOrderable } imagePack { small { url width height } } }
    facets { facets { label name type options { name value matches selected } } quickFilters { label name type options { name value matches selected } } }
  }
}";
