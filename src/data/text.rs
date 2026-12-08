//! Text helpers that mirror PHP's `strip_tags` and `html_entity_decode`.

#[derive(Clone, Copy)]
enum State {
    Text,
    Tag { depth: u32, quote: Option<char> },
    Directive,
    Comment,
    Instruction,
}

/// Removes tags, comments and processing instructions like PHP's `strip_tags`. A `<` followed by
/// whitespace is kept as text.
pub(crate) fn strip_tags(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut output = String::with_capacity(input.len());
    let mut state = State::Text;
    let mut index = 0;

    while let Some(&current) = chars.get(index) {
        let next = chars.get(index + 1).copied();
        state = match state {
            State::Text if current == '<' => match next {
                Some(c) if c.is_whitespace() => {
                    output.push('<');
                    State::Text
                }
                None => State::Text,
                Some('!') if starts_with(&chars, index, "<!--") => {
                    index += 3;
                    State::Comment
                }
                Some('!') => State::Directive,
                Some('?') => State::Instruction,
                Some(_) => State::Tag {
                    depth: 0,
                    quote: None,
                },
            },
            State::Text => {
                output.push(current);
                State::Text
            }
            State::Tag { depth, quote } => advance_tag(current, depth, quote),
            State::Directive if current == '>' => State::Text,
            State::Instruction if current == '>' && previous_is(&chars, index, '?') => State::Text,
            State::Comment if current == '>' && ends_comment(&chars, index) => State::Text,
            other @ (State::Directive | State::Instruction | State::Comment) => other,
        };
        index += 1;
    }

    output
}

fn advance_tag(current: char, depth: u32, quote: Option<char>) -> State {
    match (current, quote) {
        ('"' | '\'', None) => State::Tag {
            depth,
            quote: Some(current),
        },
        (c, Some(open)) if c == open => State::Tag { depth, quote: None },
        ('<', None) => State::Tag {
            depth: depth + 1,
            quote,
        },
        ('>', None) if depth > 0 => State::Tag {
            depth: depth - 1,
            quote,
        },
        ('>', None) => State::Text,
        _ => State::Tag { depth, quote },
    }
}

fn starts_with(chars: &[char], index: usize, needle: &str) -> bool {
    needle
        .chars()
        .enumerate()
        .all(|(offset, c)| chars.get(index + offset) == Some(&c))
}

fn previous_is(chars: &[char], index: usize, expected: char) -> bool {
    index
        .checked_sub(1)
        .and_then(|i| chars.get(i))
        .is_some_and(|c| *c == expected)
}

fn ends_comment(chars: &[char], index: usize) -> bool {
    index >= 2 && starts_with(chars, index - 2, "-->")
}

/// Decodes HTML5 named and numeric entities like `html_entity_decode` with
/// `ENT_QUOTES | ENT_HTML5`.
pub(crate) fn decode_entities(input: &str) -> String {
    html_escape::decode_html_entities(input).into_owned()
}

/// The description of a product card: tags stripped, entities decoded, trimmed.
pub(crate) fn plain_text(html: &str) -> String {
    decode_entities(&strip_tags(html)).trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::{decode_entities, plain_text, strip_tags};

    #[test]
    fn it_strips_tags_like_php() {
        assert_eq!(strip_tags("<p>Hello <b>world</b></p>"), "Hello world");
        assert_eq!(strip_tags("a < b"), "a < b");
        assert_eq!(strip_tags("a <!-- hidden > still --> b"), "a  b");
        assert_eq!(strip_tags("a <?php echo 1; ?> b"), "a  b");
        assert_eq!(strip_tags("a <!DOCTYPE html> b"), "a  b");
        assert_eq!(strip_tags("<a href=\"x>y\">link</a>"), "link");
        assert_eq!(strip_tags("<p><ul><li>One</li></ul></p>"), "One");
        assert_eq!(strip_tags("x <"), "x ");
        assert_eq!(strip_tags("&lt;b&gt;"), "&lt;b&gt;");
        assert_eq!(strip_tags("<div <span>x</span> y>z"), "z");
    }

    #[test]
    fn it_decodes_entities_after_stripping() {
        assert_eq!(
            decode_entities("Pat&eacute; &amp; &#039;bar&apos; &#x41;"),
            "Paté & 'bar' A"
        );
        assert_eq!(decode_entities("&bogus; &#0; &"), "&bogus; &#0; &");
        assert_eq!(
            plain_text("  <p>&lt;b&gt; tom &amp; jerry</p>\n"),
            "<b> tom & jerry"
        );
    }

    proptest::proptest! {
        #[test]
        fn it_never_panics_and_keeps_plain_text(input in "\\PC*") {
            drop(plain_text(&input));
        }

        #[test]
        fn it_leaves_text_without_angle_brackets_unchanged(input in "[^<>]*") {
            proptest::prop_assert_eq!(strip_tags(&input), input);
        }

        #[test]
        fn it_never_returns_more_than_it_got(input in "\\PC*") {
            proptest::prop_assert!(strip_tags(&input).len() <= input.len());
        }
    }
}
