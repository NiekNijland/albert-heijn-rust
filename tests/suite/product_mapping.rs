//! Product mapping quirks of the card and GraphQL shapes.

use albert_heijn::{Product, Reason};
use serde_json::{Value, json};

use super::common::{assert_reason, json_fixture};

fn card(extra: &Value) -> Value {
    let mut base = json!({"webshopId": 1, "title": "Sample"});
    if let (Some(base), Some(extra)) = (base.as_object_mut(), extra.as_object()) {
        for (key, value) in extra {
            base.insert(key.clone(), value.clone());
        }
    }

    base
}

#[test]
fn it_keeps_zero_and_missing_prices_distinct_and_removes_external_images() {
    let free = Product::from_card(
        &card(&json!({"currentPrice": 0, "priceBeforeBonus": 2.99})),
        None,
    )
    .unwrap();
    let unknown = Product::from_card(
        &card(&json!({"images": [{"url": "https://untrusted.example/tracker"}]})),
        None,
    )
    .unwrap();

    assert_eq!(free.price_cents, Some(0));
    assert_eq!(free.previous_price_cents, Some(299));
    assert_eq!(unknown.price_cents, None);
    assert_eq!(unknown.image_url, None);
}

#[test]
fn it_falls_back_to_the_price_before_bonus_and_rounds_half_away_from_zero() {
    let product = Product::from_card(&card(&json!({"priceBeforeBonus": 3.19})), None).unwrap();
    assert_eq!(product.price_cents, Some(319));
    for (euros, cents) in [
        (5.1, 510),
        (0.005, 1),
        (1.005, 100),
        (2.675, 268),
        (7.0, 700),
        (0.0, 0),
    ] {
        let product = Product::from_card(&card(&json!({"currentPrice": euros})), None).unwrap();
        assert_eq!(product.price_cents, Some(cents), "{euros}");
    }
}

#[test]
fn it_rejects_negative_and_non_numeric_prices() {
    for price in [
        json!(-1),
        json!(-0.01),
        json!("3.19"),
        json!(true),
        json!([1]),
    ] {
        let error = Product::from_card(&card(&json!({"currentPrice": price})), None).unwrap_err();
        assert_reason(&error, Reason::InvalidResponse);
    }
    let error = Product::from_card(&card(&json!({"currentPrice": 1e300})), None).unwrap_err();
    assert_reason(&error, Reason::InvalidResponse);
    let error = Product::from_card(&card(&json!({"currentPrice": u64::MAX})), None).unwrap_err();
    assert_reason(&error, Reason::InvalidResponse);
}

#[test]
fn it_fails_instead_of_coercing_invalid_shapes() {
    let bad = [
        json!({"webshopId": "not-an-id", "title": "Broken response"}),
        json!({"webshopId": 0, "title": "t"}),
        json!({"webshopId": -5, "title": "t"}),
        json!({"webshopId": 1.5, "title": "t"}),
        json!({"title": "no id"}),
        json!({"webshopId": 1}),
        json!({"webshopId": 1, "title": 5}),
        json!({"webshopId": 1, "title": "t", "brand": 5}),
        json!({"webshopId": 1, "title": "t", "isBonus": "yes"}),
        json!({"webshopId": 1, "title": "t", "images": "x"}),
        json!({"webshopId": 1, "title": "t", "images": [1]}),
        json!({"webshopId": 1, "title": "t", "images": [{"url": 5}]}),
        json!({"webshopId": 1, "title": "t", "descriptionHighlights": 5}),
        json!("not an object"),
    ];
    for value in bad {
        let error = Product::from_card(&value, None).unwrap_err();
        assert_reason(&error, Reason::InvalidResponse);
        assert!(!error.outcome_unknown());
    }
}

#[test]
fn it_treats_null_fields_like_missing_ones() {
    let product = Product::from_card(
        &card(&json!({"brand": null, "isBonus": null, "images": null, "salesUnitSize": null, "descriptionHighlights": null})),
        None,
    )
    .unwrap();

    assert_eq!(product.brand, None);
    assert!(!product.is_bonus);
    assert_eq!(product.unit, "");
    assert_eq!(product.description, "");
}

#[test]
fn it_keeps_only_https_images_on_static_ah_nl() {
    let image = |url: &str| {
        Product::from_card(&card(&json!({"images": [{"url": url}]})), None)
            .unwrap()
            .image_url
    };

    assert_eq!(
        image("https://static.ah.nl/dam/x?y=1").as_deref(),
        Some("https://static.ah.nl/dam/x?y=1")
    );
    for url in [
        "http://static.ah.nl/dam/x",
        "https://static.ah.nl.evil.example/x",
        "https://evil@static.ah.nl/x",
        "https://static.ah.nl:444/x",
        "https://cdn.ah.nl/x",
        "//static.ah.nl/x",
        "",
    ] {
        assert_eq!(image(url), None, "{url}");
    }
}

#[test]
fn it_maps_a_full_card_and_strips_tags_from_the_description() {
    let product = Product::from_card(
        &card(&json!({
            "currentPrice": 1.99, "priceBeforeBonus": 2.49, "salesUnitSize": "1 l",
            "brand": "AH", "mainCategory": "Zuivel", "nutriscore": "A", "isBonus": true,
            "bonusMechanism": "2 voor 3", "availableOnline": true, "isOrderable": true,
            "isSponsored": true, "nix18": true,
            "descriptionHighlights": " <p>Tom &amp; Jerry&#039;s</p><ul><li>Eén</li></ul> "
        })),
        Some(json!({"gtin": "1"})),
    )
    .unwrap();

    assert_eq!(product.unit, "1 l");
    assert_eq!(product.brand.as_deref(), Some("AH"));
    assert_eq!(product.category.as_deref(), Some("Zuivel"));
    assert_eq!(product.nutri_score.as_deref(), Some("A"));
    assert!(product.is_bonus && product.available_online && product.is_orderable);
    assert!(product.is_sponsored && product.age_restricted);
    assert_eq!(product.bonus_description.as_deref(), Some("2 voor 3"));
    assert_eq!(product.description, "Tom & Jerry's".to_owned() + "Eén");
    assert_eq!(product.trade_item, Some(json!({"gtin": "1"})));
}

#[test]
fn it_serialises_with_declared_key_order_url_and_currency() {
    let product = Product::from_card(&card(&json!({"currentPrice": 1.0})), None).unwrap();

    let text = serde_json::to_string(&product).unwrap();

    assert_eq!(
        text,
        r#"{"id":1,"title":"Sample","priceCents":100,"previousPriceCents":null,"unit":"","imageUrl":null,"brand":null,"category":null,"nutriScore":null,"isBonus":false,"bonusDescription":null,"availableOnline":false,"isOrderable":false,"isSponsored":false,"ageRestricted":false,"description":"","tradeItem":null,"url":"https://www.ah.nl/producten/product/wi1","currency":"EUR"}"#
    );
}

#[test]
fn it_maps_the_graphql_product() {
    let fixture = json_fixture("ah-2026-12/product-129400.json");

    let product = Product::from_graphql(&fixture["data"]["product"]).unwrap();

    assert_eq!(product.id, 129_400);
    assert_eq!(product.price_cents, Some(319));
    assert_eq!(product.previous_price_cents, Some(319));
    assert!(!product.is_bonus);
    assert_eq!(product.bonus_description, None);
    assert!(product.available_online && product.is_orderable);
    assert!(!product.age_restricted && !product.is_sponsored);
    assert_eq!(product.unit, "2 stuks");
    assert_eq!(product.nutri_score.as_deref(), Some("A"));
    assert_eq!(product.category.as_deref(), Some("Groente, aardappelen"));
    assert_eq!(product.brand.as_deref(), Some("AH"));
    assert!(
        product
            .image_url
            .as_deref()
            .unwrap()
            .starts_with("https://static.ah.nl/")
    );
    assert!(product.description.starts_with("Avocado is een zachte"));
    assert!(!product.description.ends_with(char::is_whitespace));
    assert_eq!(
        product.trade_item.as_ref().unwrap()["gtin"],
        "08710400388142"
    );
}

#[test]
fn it_maps_every_captured_product() {
    for name in [
        "product-1525",
        "product-543332",
        "product-485120",
        "product-582865",
        "product-584740",
    ] {
        let fixture = json_fixture(&format!("ah-2026-12/{name}.json"));

        let product = Product::from_graphql(&fixture["data"]["product"]).unwrap();

        assert!(product.id > 0 && !product.title.is_empty(), "{name}");
    }
    let wine = json_fixture("ah-2026-12/product-584740.json");
    let wine = Product::from_graphql(&wine["data"]["product"]).unwrap();
    assert!(wine.age_restricted);
    assert_eq!(wine.trade_item, None);
}

#[test]
fn it_maps_graphql_discounts_icons_and_image_shapes() {
    let product = Product::from_graphql(&json!({
        "id": 7, "title": "Bonus", "ageCheck": true, "isSponsored": true,
        "icons": ["VEGETARIAN", "NUTRISCORE_C"], "category": "Zuivel/Melk",
        "priceV2": {"now": {"amount": 1.5}, "was": {"amount": 2}, "discount": {"description": "25% korting"}},
        "availability": {"isOrderable": false, "online": {"status": "UNAVAILABLE"}},
        "imagePack": [{"large": {"url": "https://static.ah.nl/a"}}, {"large": {"url": "https://static.ah.nl/b"}}],
        "summary": "  Plain text with < and & signs  ",
    }))
    .unwrap();

    assert!(product.is_bonus && product.is_sponsored);
    assert_eq!(product.bonus_description.as_deref(), Some("25% korting"));
    assert_eq!(product.nutri_score.as_deref(), Some("C"));
    assert_eq!(product.category.as_deref(), Some("Zuivel"));
    assert_eq!(product.price_cents, Some(150));
    assert_eq!(product.previous_price_cents, Some(200));
    assert!(!product.available_online && !product.is_orderable && product.age_restricted);
    assert_eq!(product.image_url.as_deref(), Some("https://static.ah.nl/a"));
    assert_eq!(product.description, "Plain text with < and & signs");
}

#[test]
fn it_leaves_fields_without_a_source_empty() {
    let product = Product::from_graphql(&json!({"id": 7, "title": "Bare"})).unwrap();

    assert_eq!(product.price_cents, None);
    assert_eq!(product.nutri_score, None);
    assert_eq!(product.category, None);
    assert_eq!(product.image_url, None);
    assert_eq!(product.trade_item, None);
    assert!(!product.is_bonus);
}

#[test]
fn it_rejects_malformed_graphql_products() {
    for value in [
        json!({"id": 1}),
        json!({"title": "t"}),
        json!({"id": 1, "title": "t", "priceV2": {"now": {"amount": "x"}}}),
        json!({"id": 1, "title": "t", "availability": {"online": {"status": 5}}}),
        json!({"id": 1, "title": "t", "imagePack": [{"large": {"url": 5}}]}),
        json!({"id": 1, "title": "t", "ageCheck": "no"}),
        json!({"id": 1, "title": "t", "icons": "x"}),
        json!({"id": 1, "title": "t", "icons": [1]}),
        json!({"id": 1, "title": "t", "taxonomyPath": [{"name": 5}]}),
    ] {
        assert_reason(
            &Product::from_graphql(&value).unwrap_err(),
            Reason::InvalidResponse,
        );
    }
}
