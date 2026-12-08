use indexmap::{IndexMap, IndexSet};
use scraper::{ElementRef, Html};
use serde_json::{Map, Value};

use crate::data::PageContent;
use crate::error::{Error, Reason, Result};

const TAXONOMY_KEYS: [&str; 7] = [
    "id",
    "name",
    "slug",
    "parents",
    "children",
    "totalProductCount",
    "topLevelImage",
];
const FLIGHT_PREFIX: &str = "self.__next_f.push(";

/// Extracts categories, product ids, recipes and links from an HTML page.
///
/// The parser is a pure function over a string: it reads JSON-LD scripts and React Flight
/// chunks as data and never executes scripts.
#[derive(Debug, Clone, Copy)]
pub struct PageParser;

#[derive(Default)]
struct Collected {
    categories: IndexMap<i64, Value>,
    products: IndexSet<i64>,
    recipes: Vec<Value>,
}

impl PageParser {
    /// Parses a page.
    ///
    /// # Errors
    ///
    /// Returns `access_denied` when the title is empty or looks like a challenge (`access
    /// denied`, `just a moment`, `captcha`, `robot`), and `invalid_response` when a JSON-LD or
    /// Flight script has malformed JSON.
    pub fn parse(html: &str) -> Result<PageContent> {
        let document = Html::parse_document(html);
        let elements: Vec<ElementRef<'_>> = document
            .root_element()
            .descendants()
            .filter_map(ElementRef::wrap)
            .collect();

        let title = elements
            .iter()
            .find(|e| e.value().name() == "title")
            .map(|e| e.text().collect::<String>())
            .unwrap_or_default()
            .trim()
            .to_owned();
        if is_challenge(&title) {
            return Err(Error::new(
                Reason::AccessDenied,
                "AH returned an access challenge instead of a catalogue page.",
            ));
        }

        let mut collected = Collected::default();
        let flight = read_scripts(&elements, &mut collected)?;
        for line in flight.split('\n') {
            let Some(json) = flight_json(line) else {
                continue;
            };
            if let Ok(value) = serde_json::from_str::<Value>(json) {
                collect(&value, &mut collected);
            }
        }

        let mut links = IndexSet::new();
        for link in elements.iter().filter(|e| e.value().name() == "a") {
            read_link(link, &mut collected, &mut links);
        }

        Ok(PageContent {
            title,
            categories: collected.categories.into_values().collect(),
            product_ids: collected
                .products
                .into_iter()
                .filter_map(|id| u64::try_from(id).ok())
                .collect(),
            recipes: collected.recipes,
            links: links.into_iter().collect(),
        })
    }
}

fn is_challenge(title: &str) -> bool {
    let lower = title.to_ascii_lowercase();

    title.is_empty()
        || ["access denied", "just a moment", "captcha", "robot"]
            .iter()
            .any(|needle| lower.contains(needle))
}

/// Reads the JSON-LD scripts and returns the concatenated Flight strings.
fn read_scripts(elements: &[ElementRef<'_>], collected: &mut Collected) -> Result<String> {
    let mut flight = String::new();
    for script in elements.iter().filter(|e| e.value().name() == "script") {
        let text = script.text().collect::<String>();
        if script.value().attr("type") == Some("application/ld+json") {
            let value =
                serde_json::from_str::<Value>(&text).map_err(|_error| Error::malformed(false))?;
            collect(&value, collected);
        }
        let trimmed = text.trim().trim_end_matches(';');
        let Some(inner) = trimmed
            .strip_prefix(FLIGHT_PREFIX)
            .and_then(|rest| rest.strip_suffix(')'))
        else {
            continue;
        };
        let chunk =
            serde_json::from_str::<Value>(inner).map_err(|_error| Error::malformed(false))?;
        if let Some([kind, Value::String(data)]) = chunk.as_array().map(Vec::as_slice)
            && kind.as_i64() == Some(1)
        {
            flight.push_str(data);
        }
    }

    Ok(flight)
}

/// Matches `^[a-f0-9]+:([\[{].*)$` and returns the capture.
fn flight_json(line: &str) -> Option<&str> {
    let (id, rest) = line.split_once(':')?;
    let valid_id = !id.is_empty() && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));

    (valid_id && rest.starts_with(['[', '{'])).then_some(rest)
}

fn collect(value: &Value, collected: &mut Collected) {
    match value {
        Value::Object(map) => {
            collect_object(value, map, collected);
            for child in map.values() {
                collect(child, collected);
            }
        }
        Value::Array(items) => {
            for child in items {
                collect(child, collected);
            }
        }
        _ => {}
    }
}

fn collect_object(value: &Value, map: &Map<String, Value>, collected: &mut Collected) {
    let id = map.get("id").and_then(Value::as_i64);
    match map.get("__typename").and_then(Value::as_str) {
        Some("ProductTaxonomy" | "SearchTaxonomy") => {
            if let Some(id) = id
                && map.get("name").is_some_and(Value::is_string)
            {
                let node: Map<String, Value> = map
                    .iter()
                    .filter(|(key, _)| TAXONOMY_KEYS.contains(&key.as_str()))
                    .map(|(key, value)| (key.clone(), value.clone()))
                    .collect();
                collected.categories.insert(id, Value::Object(node));
            }
        }
        Some("Product") => {
            if let Some(id) = id.filter(|id| *id > 0) {
                collected.products.insert(id);
            }
        }
        _ => {}
    }
    if map.get("@type").and_then(Value::as_str) == Some("Recipe") {
        collected.recipes.push(value.clone());
    }
}

fn read_link(link: &ElementRef<'_>, collected: &mut Collected, links: &mut IndexSet<String>) {
    let href = link.value().attr("href").unwrap_or_default();
    if is_site_link(href) {
        links.insert(href.to_owned());
    }
    if let Some(id) = product_id(href) {
        collected.products.insert(id);
    }
    if let Some((id, slug)) = category_link(href) {
        collected.categories.entry(id).or_insert_with(|| {
            let mut node = Map::new();
            node.insert("id".to_owned(), Value::from(id));
            node.insert(
                "name".to_owned(),
                Value::String(link.text().collect::<String>().trim().to_owned()),
            );
            node.insert("slug".to_owned(), Value::String(slug.to_owned()));
            Value::Object(node)
        });
    }
}

/// Matches `^/(?:producten|allerhande|bonus|winkels)(?:/|\?|$)`.
fn is_site_link(href: &str) -> bool {
    let Some(rest) = href.strip_prefix('/') else {
        return false;
    };

    ["producten", "allerhande", "bonus", "winkels"]
        .iter()
        .filter_map(|section| rest.strip_prefix(section))
        .any(|after| after.is_empty() || after == "\n" || after.starts_with(['/', '?']))
}

fn saturating_id(digits: &str) -> i64 {
    digits.parse().unwrap_or(i64::MAX)
}

/// Matches `/producten/product/wi([0-9]+)` anywhere in the href.
fn product_id(href: &str) -> Option<i64> {
    const MARKER: &str = "/producten/product/wi";

    href.match_indices(MARKER).find_map(|(index, _)| {
        let rest = href.get(index + MARKER.len()..)?;
        let end = rest
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(rest.len());
        let digits = rest.get(..end).filter(|d| !d.is_empty())?;

        Some(saturating_id(digits))
    })
}

/// Matches `^/producten/([0-9]+)/([^/?]+)$`.
fn category_link(href: &str) -> Option<(i64, &str)> {
    let rest = href.strip_prefix("/producten/")?;
    let (digits, slug) = rest.split_once('/')?;
    let valid = !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
        && !slug.is_empty()
        && !slug.contains(['/', '?']);

    valid.then(|| (saturating_id(digits), slug))
}
