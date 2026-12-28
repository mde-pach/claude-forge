//! XML read as the tree a JSON document is (spec 03 `config-formats`): the root under its name; an element holds its
//! attributes (`@name`), its own text (`#text`) and, under each name its children have, the list of those. Names are
//! without their prefix.

use roxmltree::{Document, Node, ParsingOptions};
use serde_json::{Map, Value};

use crate::keypath::Segments;

/// What the key of an attribute starts with.
const ATTRIBUTE: char = '@';
/// The key of an element's text.
const TEXT: &str = "#text";

fn document(text: &str) -> Result<Document<'_>, roxmltree::Error> {
    // a report or a project file may declare its document type; nothing outside the text is ever read
    Document::parse_with_options(text, ParsingOptions { allow_dtd: true, ..ParsingOptions::default() })
}

/// How deep elements may be in one another: as deep as a JSON document is read.
const DEPTH: usize = 128;

/// The encoding `text` declares when it is not the one it was read in, UTF-8.
fn other_encoding(text: &str) -> Option<&str> {
    let declared = text.trim_start_matches('\u{feff}').strip_prefix("<?xml")?.split_once("?>")?.0;
    let named = declared.split_once("encoding")?.1.split(['"', '\'']).nth(1)?;
    (!["utf-8", "utf8"].iter().any(|utf_8| named.eq_ignore_ascii_case(utf_8))).then_some(named)
}

/// The tree of `text`; the error says why it is not XML, and where.
pub fn parse(text: &str) -> Result<Value, String> {
    if let Some(encoding) = other_encoding(text).filter(|_| text.contains(char::REPLACEMENT_CHARACTER)) {
        return Err(format!("it is written in {encoding}, and only UTF-8 is read"));
    }
    let doc = document(text).map_err(|e| e.to_string())?;
    let root = doc.root_element();
    Ok(Value::Object(Map::from_iter([(root.tag_name().name().to_owned(), element(root, 1)?)])))
}

fn element(node: Node<'_, '_>, depth: usize) -> Result<Value, String> {
    if depth > DEPTH {
        return Err(format!("its elements are more than {DEPTH} deep"));
    }
    let attributes = node.attributes().map(|a| (format!("{ATTRIBUTE}{}", a.name()), Value::from(a.value())));
    let mut out: Map<String, Value> = attributes.collect();
    let said: String = node.children().filter(Node::is_text).filter_map(|t| t.text()).collect();
    if !said.trim().is_empty() {
        out.insert(TEXT.to_owned(), Value::from(said.trim()));
    }
    for child in node.children().filter(Node::is_element) {
        let of_its_name = out.entry(child.tag_name().name()).or_insert_with(|| Value::Array(Vec::new()));
        if let Value::Array(list) = of_its_name {
            list.push(element(child, depth + 1)?);
        }
    }
    Ok(Value::Object(out))
}

/// The line of what is at `path` in the tree of `text`: of an element, a text or an attribute.
pub fn line_of(text: &str, path: &Segments) -> Option<u32> {
    let doc = document(text).ok()?;
    let mut keys = path.segments().iter();
    let mut node = Some(doc.root_element()).filter(|root| keys.next().is_some_and(|k| root.tag_name().name() == k))?;
    let mut at = node.range().start;
    while let Some(key) = keys.next() {
        if let Some(name) = key.strip_prefix(ATTRIBUTE) {
            at = node.attributes().find(|a| a.name() == name)?.range().start;
        } else if key == TEXT {
            at = node.children().find(|c| c.is_text() && c.text().is_some_and(|t| !t.trim().is_empty()))?.range().start;
        } else {
            // the list of the children of a name is where its first one is
            let index = keys.next().map_or(Ok(0), |i| i.parse()).ok()?;
            node = node.children().filter(|c| c.is_element() && c.tag_name().name() == key).nth(index)?;
            at = node.range().start;
        }
    }
    Some(crate::lines::at_offset(text, at))
}
