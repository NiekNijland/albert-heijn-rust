//! Property tests of the pure parsers.
#![cfg(test)]

use albert_heijn::data::{BonusPromotionOptions, SearchProductsOptions, StoreQuery};
use albert_heijn::website::PageParser;
use albert_heijn::{SearchOptions, to_canonical_json};
use proptest::prelude::*;
use serde_json::Value;

proptest! {
    #[test]
    fn the_page_parser_never_panics(html in "\\PC*") {
        drop(PageParser::parse(&html));
    }

    #[test]
    fn the_page_parser_never_panics_on_markup(
        title in "[ -~]{0,30}",
        script in "[ -~]{0,60}",
        href in "[ -~]{0,40}",
    ) {
        let html = format!(
            "<html><title>{title}</title><script type=\"application/ld+json\">{script}</script>\
             <script>self.__next_f.push([1,\"{script}\"])</script><a href=\"{href}\">x</a></html>"
        );
        drop(PageParser::parse(&html));
    }

    #[test]
    fn canonical_json_round_trips_and_ends_with_a_newline(
        text in "\\PC{0,40}",
        number in proptest::num::i64::ANY,
    ) {
        let value = serde_json::json!({"text": text, "number": number, "list": [1, 2.5, null]});

        let out = to_canonical_json(&value).unwrap();

        prop_assert!(out.ends_with('\n'));
        prop_assert_eq!(serde_json::from_str::<Value>(&out).unwrap(), value);
    }

    #[test]
    fn option_validation_never_panics(text in "\\PC{0,300}", number in proptest::num::u32::ANY) {
        drop(SearchOptions::new().with_query(text.clone()).with_size(number).validate());
        drop(SearchProductsOptions::new(text.clone()).with_size(number).with_brand(text.clone()).validate());
        drop(StoreQuery::new().with_postal_code(text.clone()).with_limit(number).validate());
        drop(BonusPromotionOptions::new().with_period(text.clone(), text).validate());
    }

    #[test]
    fn valid_postal_codes_are_accepted(digits in "[1-9][0-9]{3}", letters in "[A-Za-z]{2}", space in proptest::bool::ANY) {
        let code = if space { format!("{digits} {letters}") } else { format!("{digits}{letters}") };

        prop_assert!(StoreQuery::new().with_postal_code(code).validate().is_ok());
    }
}
