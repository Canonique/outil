// SPDX-FileCopyrightText: 2026 Progmasoft <support@progmasoft.com>
// SPDX-FileCopyrightText: 2026 Canonique <contact@canonique.co>
// SPDX-License-Identifier: EPL-2.0

//! `Outil.yml`: its YAML, read by fyamloxide and turned into the values of an
//! Outil file.
//!
//! Scalars are typed by the core schema of YAML 1.2: a plain scalar may be
//! null, a bool or a number, and a quoted or block scalar is a string. Aliases
//! are refused, so that no file can make Outil expand a value again and
//! again; a key written twice is refused with both of its lines.

use fyamloxide::{Content, Node, ParseOptions, Scalar, Schema, Style};

use crate::value::Value;

/// The tag of a string, the only one an Outil file may have.
const STRING_TAG: &str = "tag:yaml.org,2002:str";

/// A message with the place of a node.
fn at(node: &Node, message: impl std::fmt::Display) -> String {
    match node.position() {
        Some(position) => format!("{position}: {message}"),
        None => message.to_string(),
    }
}

/// The line of a node.
fn line(node: &Node) -> usize {
    node.position().map_or(0, |position| position.line)
}

/// Whether a text is written as an integer of the core schema:
/// `[-+]?[0-9]+`, `0o[0-7]+` or `0x[0-9a-fA-F]+`.
fn is_integer(text: &str) -> bool {
    let all = |body: &str, valid: fn(char) -> bool| !body.is_empty() && body.chars().all(valid);
    if let Some(body) = text.strip_prefix("0o") {
        all(body, |c| ('0'..='7').contains(&c))
    } else if let Some(body) = text.strip_prefix("0x") {
        all(body, |c| c.is_ascii_hexdigit())
    } else {
        all(text.strip_prefix(['-', '+']).unwrap_or(text), |c| {
            c.is_ascii_digit()
        })
    }
}

/// Whether a scalar is written without quotes and not as a block, so that the
/// schema types it.
fn is_plain(node: &Node) -> bool {
    !matches!(
        node.style(),
        Style::SingleQuoted | Style::DoubleQuoted | Style::Literal | Style::Folded
    )
}

fn scalar(node: &Node) -> Result<Value, String> {
    if let Some(tag) = node.tag().filter(|tag| *tag != STRING_TAG) {
        return Err(at(
            node,
            format!("the tag {tag} is not part of an Outil file"),
        ));
    }
    let text = node.text().unwrap_or_default();
    let too_large = || Err(at(node, format!("{text} is too large")));
    match node
        .resolve(Schema::Core)
        .map_err(|error| error.to_string())?
    {
        Scalar::Null => Ok(Value::Null),
        Scalar::Bool(value) => Ok(Value::Bool(value)),
        Scalar::Int(value) => {
            i64::try_from(value).map_or_else(|_| too_large(), |value| Ok(Value::Integer(value)))
        }
        Scalar::Float(value) if value.is_finite() => Ok(Value::Float(value)),
        // `1e999` is written as a number, `.inf` is not.
        Scalar::Float(_) if text.contains(|c: char| c.is_ascii_digit()) => too_large(),
        Scalar::Float(_) => Err(at(
            node,
            "infinities and NaN are not values of an Outil file",
        )),
        // fyamloxide gives an integer that fits no type as its text.
        Scalar::Str(value) if is_plain(node) && node.tag().is_none() && is_integer(value) => {
            too_large()
        }
        Scalar::Str(value) => Ok(Value::String(value.to_owned())),
    }
}

fn key_of(node: &Node) -> Result<String, String> {
    match node.content() {
        Content::Scalar(_) => match scalar(node)? {
            Value::Null => Err(at(node, "a key is empty")),
            value => Ok(value.to_text()),
        },
        Content::Alias(name) => Err(alias(node, name)),
        _ => Err(at(node, "a key is a scalar, not a list or a map")),
    }
}

fn alias(node: &Node, name: &str) -> String {
    at(
        node,
        format!("the alias *{name} is not part of an Outil file; write the value out"),
    )
}

fn mapping(pairs: &[(Node, Node)]) -> Result<Value, String> {
    let mut entries: Vec<(String, Value)> = Vec::new();
    let mut lines: Vec<(String, usize)> = Vec::new();
    for (key, value) in pairs {
        let name = key_of(key)?;
        if let Some((_, first)) = lines.iter().find(|(known, _)| *known == name) {
            return Err(format!(
                "the key `{name}` is written twice in one map, on lines {first} and {}",
                line(key)
            ));
        }
        lines.push((name.clone(), line(key)));
        let value = convert(value)?;
        // null stands for a key that is left out.
        if value != Value::Null {
            entries.push((name, value));
        }
    }
    Ok(Value::Object(entries))
}

/// The value of a node. fyamloxide bounds the depth of a document, and so of
/// this recursion.
fn convert(node: &Node) -> Result<Value, String> {
    match node.content() {
        Content::Scalar(_) => scalar(node),
        Content::Sequence(items) => items
            .iter()
            .map(|item| match convert(item)? {
                Value::Null => Err(at(item, "a null item of a list is an error")),
                value => Ok(value),
            })
            .collect::<Result<_, _>>()
            .map(Value::Array),
        Content::Mapping(pairs) => mapping(pairs),
        Content::Alias(name) => Err(alias(node, name)),
    }
}

/// Reads the text of an `Outil.yml`. An empty file is an empty map.
///
/// # Errors
///
/// The YAML is malformed, or has an alias, a tag, a key written twice, a key
/// that is not a scalar, or a value no Outil file has.
pub fn parse_yaml(text: &str) -> Result<Value, String> {
    // Aliases and repeated keys are refused here, with messages of Outil's.
    let document = ParseOptions::new()
        .duplicate_keys(true)
        .comments(false)
        .parse(text)
        .map_err(|error| error.to_string())?;
    let root = document.root();
    if root.text() == Some("") && is_plain(root) && root.tag().is_none() {
        return Ok(Value::Object(Vec::new()));
    }
    convert(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_plain_scalars_by_the_core_schema() {
        let value = parse_yaml(
            "a: true\nb: 8\nc: 0x1F\nd: 0.5\ne: 1e3\nf: hello\ng: '8'\nh: \"true\"\ni: ~\nj: -3\nk: 0o17\n",
        )
        .unwrap();
        assert_eq!(value.get("a"), Some(&Value::Bool(true)));
        assert_eq!(value.get("b"), Some(&Value::Integer(8)));
        assert_eq!(value.get("c"), Some(&Value::Integer(31)));
        assert_eq!(value.get("d"), Some(&Value::Float(0.5)));
        assert_eq!(value.get("e"), Some(&Value::Float(1000.0)));
        assert_eq!(value.get("f"), Some(&Value::String("hello".into())));
        assert_eq!(value.get("g"), Some(&Value::String("8".into())));
        assert_eq!(value.get("h"), Some(&Value::String("true".into())));
        assert_eq!(value.get("i"), None);
        assert_eq!(value.get("j"), Some(&Value::Integer(-3)));
        assert_eq!(value.get("k"), Some(&Value::Integer(15)));
    }

    #[test]
    fn keeps_the_order_and_blocks() {
        let value = parse_yaml("z: 1\na: |\n  line one\n  line two\n").unwrap();
        let Value::Object(entries) = &value else {
            panic!()
        };
        assert_eq!(entries[0].0, "z");
        assert_eq!(
            value.get("a"),
            Some(&Value::String("line one\nline two\n".into()))
        );
    }

    #[test]
    fn refuses_what_an_outil_file_does_not_have() {
        let cases = [
            ("a: &x [1]\nb: *x\n", "the alias *x"),
            (
                "a: 1\nb: 2\na: 3\n",
                "`a` is written twice in one map, on lines 1 and 3",
            ),
            ("a: .inf\n", "infinities"),
            ("a: !!binary eA==\n", "the tag"),
            ("[1]: x\n", "a key is a scalar"),
            ("a: [1, ~]\n", "a null item"),
            ("a: 99999999999999999999\n", "too large"),
            ("a: [1\n", "line"),
        ];
        for (text, expected) in cases {
            let error = parse_yaml(text).unwrap_err();
            assert!(error.contains(expected), "{text:?}: {error}");
        }
    }

    #[test]
    fn a_tag_of_str_keeps_the_text() {
        assert_eq!(
            parse_yaml("a: !!str 5\n").unwrap().get("a"),
            Some(&Value::String("5".into()))
        );
    }

    #[test]
    fn an_empty_file_is_an_empty_map() {
        for text in ["", "\u{feff}", "# nothing\n", "---\n"] {
            assert_eq!(parse_yaml(text), Ok(Value::Object(Vec::new())), "{text:?}");
        }
    }

    #[test]
    fn skips_a_byte_order_mark() {
        let value = parse_yaml("\u{feff}a: 1\n").unwrap();
        assert_eq!(value.get("a"), Some(&Value::Integer(1)));
    }

    #[test]
    fn names_the_place_of_what_it_refuses() {
        let cases = [
            ("a: 1\nb: *x\n", "line 2 column 4: the alias *x"),
            ("a: 1\n*x : 2\n", "line 2 column 1: the alias *x"),
            ("a:\n  - 1e999\n", "line 2 column 5: 1e999 is too large"),
            ("a: -9223372036854775809\n", "line 1 column 4: -9"),
            // More digits than any integer type has.
            (
                "a: 0xFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF\n",
                "too large",
            ),
            ("a: -.INF\n", "line 1 column 4: infinities"),
            ("a: !!int 5\n", "the tag"),
            ("? ~\n: 1\n", "a key is empty"),
            ("a: 1\n---\nb: 2\n", "line 2"),
        ];
        for (text, expected) in cases {
            let error = parse_yaml(text).unwrap_err();
            assert!(error.contains(expected), "{text:?}: {error}");
        }
    }

    #[test]
    fn a_quoted_or_block_scalar_is_never_a_number() {
        let digits = "9".repeat(50);
        let text =
            format!("a: '{digits}'\nb: \"{digits}\"\nc: |-\n  {digits}\nd: >-\n  {digits}\n");
        let value = parse_yaml(&text).unwrap();
        for key in ["a", "b", "c", "d"] {
            assert_eq!(
                value.get(key),
                Some(&Value::String(digits.clone())),
                "{key}"
            );
        }
    }
}
