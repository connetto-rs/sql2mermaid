//! Syntax highlighting for the Mermaid entity diagrams sql2mermaid writes.
//! Neither dioxus-code nor arborium ships a Mermaid grammar, so this lexer
//! tags the tokens with the dioxus-code highlight tags the page's theme colours.

/// Words that open a statement.
const KEYWORDS: &[&str] =
    &["erDiagram", "direction", "class", "classDef", "style", "click", "href"];

/// Splits `mermaid` into consecutive pieces, each with the dioxus-code
/// highlight tag it is drawn in, or `None` for plain text.
#[must_use]
pub fn mermaid_segments(mermaid: &str) -> Vec<(&str, Option<&'static str>)> {
    let mut segments = Vec::new();
    let mut in_front_matter = false;
    let mut in_entity = false;
    for line in mermaid.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        let statement = body.trim();
        if statement == "---" {
            in_front_matter = !in_front_matter;
            push_line(&mut segments, line, body, Some("pd"));
        } else if in_front_matter {
            front_matter_line(&mut segments, line, body);
        } else if statement.starts_with("%%") {
            push_line(&mut segments, line, body, Some("c"));
        } else if in_entity && statement == "}" {
            in_entity = false;
            push_line(&mut segments, line, body, Some("pb"));
        } else {
            let attribute = in_entity;
            in_entity |= statement.ends_with('{');
            statement_line(&mut segments, line, attribute);
        }
    }
    segments
}

/// Pushes `line` with its text `body` drawn as `tag`, its indentation and
/// line break plain.
fn push_line<'text>(
    segments: &mut Vec<(&'text str, Option<&'static str>)>,
    line: &'text str,
    body: &'text str,
    tag: Option<&'static str>,
) {
    let start = body.len() - body.trim_start().len();
    let end = body.trim_end().len();
    segments.extend(
        [(&line[..start], None), (&line[start..end], tag), (&line[end..], None)]
            .into_iter()
            .filter(|(piece, _)| !piece.is_empty()),
    );
}

/// Pushes a front matter line, its key a property.
fn front_matter_line<'text>(
    segments: &mut Vec<(&'text str, Option<&'static str>)>,
    line: &'text str,
    body: &'text str,
) {
    let Some(colon) = body.find(':') else {
        segments.push((line, None));
        return;
    };
    let start = body.len() - body.trim_start().len();
    segments.extend(
        [
            (&line[..start], None),
            (&line[start..colon], Some("pr")),
            (&line[colon..=colon], Some("pd")),
            (&line[colon + 1..], None),
        ]
        .into_iter()
        .filter(|(piece, _)| !piece.is_empty()),
    );
}

/// Pushes the tokens of one statement. `attribute` tells an attribute line
/// inside an entity block, whose first word is a type and second a name.
fn statement_line<'text>(
    segments: &mut Vec<(&'text str, Option<&'static str>)>,
    line: &'text str,
    attribute: bool,
) {
    let mut head = "";
    let mut position = 0;
    let mut after_cardinality = false;
    let mut rest = line;
    while let Some(first) = rest.chars().next() {
        let length = match first {
            '"' => rest[1..].find('"').map_or(rest.len(), |end| end + 2),
            '|' | '}' if cardinality_length(rest) > 0 => cardinality_length(rest),
            character if character.is_whitespace() => {
                rest.find(|other: char| !other.is_whitespace()).unwrap_or(rest.len())
            }
            character if is_word(character) => {
                rest.find(|other| !is_word(other)).unwrap_or(rest.len())
            }
            character => character.len_utf8(),
        };
        let (token, remainder) = rest.split_at(length);
        rest = remainder;
        let tag = match first {
            character if character.is_whitespace() => None,
            '"' => Some("s"),
            '[' | ']' | '{' | '}' if length == 1 => Some("pb"),
            '|' | '}' => {
                after_cardinality = true;
                Some("o")
            }
            ',' | ':' | ';' => Some("pd"),
            character if is_word(character) => {
                position += 1;
                if position == 1 {
                    head = token;
                }
                let tag = if attribute {
                    attribute_word_tag(token, position)
                } else {
                    statement_word_tag(token, head, position, after_cardinality)
                };
                after_cardinality = false;
                Some(tag)
            }
            _ => None,
        };
        segments.push((token, tag));
    }
}

/// Returns the byte length of the relationship cardinality `text` opens with,
/// such as `}o--||`, or zero when it opens with none.
fn cardinality_length(text: &str) -> usize {
    let length = text.find(|character| !"|}{o.-".contains(character)).unwrap_or(text.len());
    let run = &text[..length];
    if length >= 4 && (run.contains("--") || run.contains("..")) { length } else { 0 }
}

/// Tells whether `character` belongs to a word: a name, a type, a key or a
/// style value.
fn is_word(character: char) -> bool {
    character.is_alphanumeric() || matches!(character, '_' | '-' | '#' | '.')
}

/// Returns the tag of the `position`th word of an attribute line.
fn attribute_word_tag(word: &str, position: usize) -> &'static str {
    match (position, word) {
        (1, _) => "t",
        (2, _) => "pr",
        (_, "PK" | "FK" | "UK") => "at",
        _ => "v",
    }
}

/// Returns the tag of the `position`th word of a statement opened by `head`,
/// `after_cardinality` telling a word right after a relationship cardinality.
fn statement_word_tag(
    word: &str,
    head: &str,
    position: usize,
    after_cardinality: bool,
) -> &'static str {
    match (head, position) {
        (_, 1) if KEYWORDS.contains(&word) => "k",
        (_, 1) | ("class" | "style" | "click", 2) => "v",
        ("direction", _) => "co",
        ("classDef", 2) | ("class", 3) => "l",
        ("click", _) if word == "href" => "k",
        _ if after_cardinality => "v",
        _ => "pr",
    }
}

#[cfg(test)]
mod tests {
    use super::mermaid_segments;

    const DIAGRAM: &str = r#"erDiagram
  direction LR
  v0["likes"] {
      int post_id PK, FK "who liked it"
  }
  v1["users"]
  v0 }o--|| v1 : "user_id"
  v0 }o..o{ v1
  %% a remark
  classDef stub fill: #ffffff,stroke-dasharray: 4 4
  class v1 stub
"#;

    /// Returns the tag of the first piece whose text is `text`.
    fn tag_of(text: &str) -> Option<&'static str> {
        match mermaid_segments(DIAGRAM).into_iter().find(|(piece, _)| *piece == text) {
            Some((_, tag)) => tag,
            None => panic!("no piece reads {text:?}"),
        }
    }

    #[test]
    fn the_pieces_spell_the_whole_text() {
        let pieces: String =
            mermaid_segments(DIAGRAM).into_iter().map(|(piece, _)| piece).collect();
        assert_eq!(pieces, DIAGRAM);
    }

    #[test]
    fn each_token_carries_the_tag_of_what_it_is() {
        for (text, tag) in [
            ("erDiagram", "k"),
            ("direction", "k"),
            ("LR", "co"),
            ("v0", "v"),
            ("[", "pb"),
            ("\"likes\"", "s"),
            ("{", "pb"),
            ("int", "t"),
            ("post_id", "pr"),
            ("PK", "at"),
            (",", "pd"),
            ("FK", "at"),
            ("\"who liked it\"", "s"),
            ("}o--||", "o"),
            ("}o..o{", "o"),
            (":", "pd"),
            ("\"user_id\"", "s"),
            ("%% a remark", "c"),
            ("classDef", "k"),
            ("class", "k"),
            ("stub", "l"),
        ] {
            assert_eq!(tag_of(text), Some(tag), "{text:?}");
        }
    }

    #[test]
    fn a_block_closer_is_punctuation() {
        let closers: Vec<_> = mermaid_segments(DIAGRAM)
            .into_iter()
            .filter(|(piece, _)| *piece == "}")
            .map(|(_, tag)| tag)
            .collect();
        assert_eq!(closers, [Some("pb")]);
    }

    #[test]
    fn front_matter_keys_are_properties() {
        let segments = mermaid_segments("---\ntitle: Blog\n---\nerDiagram\n");
        assert!(segments.contains(&("title", Some("pr"))), "{segments:?}");
        assert!(segments.contains(&("erDiagram", Some("k"))), "{segments:?}");
    }
}
