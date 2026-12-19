//! Parsed YML that remembers where each value is in the file.
use std::collections::HashMap;

use saphyr_parser::{Event, Parser, ScalarStyle, ScanError};
use serde_yaml_ng::Value;

/// Where a value starts and ends: lines and columns, both starting at 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: (usize, usize),
    pub end: (usize, usize),
}

impl Span {
    /// The start of the file.
    pub const FILE_START: Span = Span {
        start: (1, 1),
        end: (1, 1),
    };
}

impl From<saphyr_parser::Span> for Span {
    fn from(span: saphyr_parser::Span) -> Self {
        // The parser counts lines from 1 and columns from 0.
        Self {
            start: (span.start.line(), span.start.col() + 1),
            end: (span.end.line(), span.end.col() + 1),
        }
    }
}

/// A value and its place in the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub content: Content,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    /// No value, such as after `title:`.
    Null,
    Text(String),
    /// A number, `true` or `false`, as written in the file.
    NotText(String),
    List(Vec<Node>),
    /// In file order. Unlike in valid YML, keys can be repeated, so that each
    /// repeat can be reported.
    Map(Vec<(Node, Node)>),
}

impl Node {
    /// The value as written in the file, for use as a key or in a message.
    pub fn as_written(&self) -> &str {
        match &self.content {
            Content::Null => "",
            Content::Text(text) | Content::NotText(text) => text,
            Content::List(_) => "[list]",
            Content::Map(_) => "{map}",
        }
    }
}

/// Why text is not valid YML, and where.
#[derive(Debug, PartialEq, Eq)]
pub struct ParseError {
    pub message: String,
    pub span: Span,
}

impl From<ScanError> for ParseError {
    fn from(e: ScanError) -> Self {
        Self {
            message: e.info().to_string(),
            span: saphyr_parser::Span::empty(*e.marker()).into(),
        }
    }
}

/// Parse a file's text. Empty text gives a null node.
pub fn parse(text: &str) -> Result<Node, ParseError> {
    let mut root = None;
    // The lists and maps that are still open, innermost last, each with its
    // anchor and the items read so far. A map's items are its keys and values
    // in turn.
    let mut open: Vec<(usize, Span, Vec<Node>)> = Vec::new();
    let mut anchors: HashMap<usize, Node> = HashMap::new();

    for event in Parser::new_from_str(text) {
        let (event, span) = event?;
        let span = Span::from(span);
        let fail = |message: &str| ParseError {
            message: message.into(),
            span,
        };
        let (anchor, node) = match event {
            Event::SequenceStart(anchor, _) | Event::MappingStart(anchor, _) => {
                open.push((anchor, span, Vec::new()));
                continue;
            }
            Event::SequenceEnd => {
                let (anchor, span, items) = open.pop().expect("a list was opened");
                (
                    anchor,
                    Node {
                        content: Content::List(items),
                        span,
                    },
                )
            }
            Event::MappingEnd => {
                let (anchor, span, items) = open.pop().expect("a map was opened");
                let mut items = items.into_iter();
                let mut entries = Vec::new();
                while let (Some(key), Some(value)) = (items.next(), items.next()) {
                    entries.push((key, value));
                }
                (
                    anchor,
                    Node {
                        content: Content::Map(entries),
                        span,
                    },
                )
            }
            Event::Scalar(text, style, anchor, tag) => {
                let plain = style == ScalarStyle::Plain && tag.is_none();
                let content = if plain {
                    plain_content(&text)
                } else {
                    Content::Text(text.into())
                };
                (anchor, Node { content, span })
            }
            Event::Alias(anchor) => {
                let content = match anchors.get(&anchor) {
                    Some(node) => node.content.clone(),
                    None => return Err(fail("an alias cannot refer to itself")),
                };
                (0, Node { content, span })
            }
            Event::DocumentStart(_) if root.is_some() => {
                return Err(fail("only one document is allowed in a file"));
            }
            _ => continue,
        };
        if anchor != 0 {
            anchors.insert(anchor, node.clone());
        }
        match open.last_mut() {
            Some((_, _, items)) => items.push(node),
            None => root = Some(node),
        }
    }
    Ok(root.unwrap_or(Node {
        content: Content::Null,
        span: Span::FILE_START,
    }))
}

/// Text without quotes can also mean nothing, a number, `true` or `false`.
/// Decided by the library that writes the files, so both agree.
fn plain_content(text: &str) -> Content {
    match serde_yaml_ng::from_str(text) {
        Ok(Value::Null) => Content::Null,
        Ok(Value::Bool(_) | Value::Number(_)) => Content::NotText(text.into()),
        _ => Content::Text(text.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(node: &Node) -> &str {
        match &node.content {
            Content::Text(text) => text,
            other => panic!("expected text, found {other:?}"),
        }
    }

    #[test]
    fn remembers_where_values_are() {
        let Content::Map(entries) = parse("a: one\nbcd:\n- x\n").unwrap().content else {
            panic!("expected a map");
        };
        assert_eq!(
            entries[1].0.span,
            Span {
                start: (2, 1),
                end: (2, 4)
            }
        );
        let Content::List(items) = &entries[1].1.content else {
            panic!("expected a list")
        };
        assert_eq!(
            items[0].span,
            Span {
                start: (3, 3),
                end: (3, 4)
            }
        );
    }

    #[test]
    fn tells_text_from_other_values() {
        for (written, content) in [
            ("", Content::Null),
            ("~", Content::Null),
            ("# comment", Content::Null),
            ("5", Content::NotText("5".into())),
            ("true", Content::NotText("true".into())),
            ("'5'", Content::Text("5".into())),
            ("''", Content::Text("".into())),
            ("one\n  two", Content::Text("one two".into())),
        ] {
            assert_eq!(parse(written).unwrap().content, content, "{written:?}");
        }
    }

    #[test]
    fn keeps_repeated_keys_and_follows_aliases() {
        let Content::Map(entries) = parse("a: &x one\na: *x\n").unwrap().content else {
            panic!("expected a map");
        };
        assert_eq!(entries.len(), 2);
        assert_eq!(text(&entries[1].1), "one");
    }

    #[test]
    fn reports_where_parsing_failed() {
        assert_eq!(parse("a: b\n c: d").unwrap_err().span.start, (2, 3));
        assert_eq!(parse("a: b\n---\nc: d").unwrap_err().span.start, (2, 1));
        assert!(parse("&x [*x]").is_err());
    }
}
