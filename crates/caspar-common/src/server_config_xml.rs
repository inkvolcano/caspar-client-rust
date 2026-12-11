//! `Common/ServerConfigXml.h`: `casparcg.config` as a tree the config editor
//! can change and write back without losing anything it does not understand.
//!
//! The server ignores unknown elements, so a config often carries settings of
//! a newer server, notes, whole commented-out channels. All of it is kept:
//! elements, attributes and comments in their order, including the comments
//! before and after `<configuration>`. Only whitespace is not: the file is
//! written back with four-space indents.
//!
//! The tree is shared and mutable with parent links, as the original's
//! `shared_ptr<Node>` with a raw parent pointer is: [`NodePtr`] is an
//! `Rc<RefCell<Node>>` and the parent a `Weak`. Functions that accept a null
//! `NodePtr` in the original take an `Option<&NodePtr>` here.

use crate::xml_stream::{Reader, Token};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// A shared, mutable node of the tree.
pub type NodePtr = Rc<RefCell<Node>>;

/// `ServerConfigXml::Node`.
#[derive(Debug, Default)]
pub struct Node {
    /// Whether this node is a comment.
    pub comment: bool,
    /// Element name (the local name, which lookups use); empty for a comment.
    pub name: String,
    /// The element's namespace prefix as written (`p` for `<p:name>`), or
    /// empty. Not in the original, which drops it; see DIFFERENCES.md.
    pub prefix: String,
    /// In file order. Namespace declarations are kept here too (the
    /// original drops them; see DIFFERENCES.md).
    pub attributes: Vec<(String, String)>,
    /// A leaf's text, or the comment's.
    pub text: String,
    /// Elements and comments, in file order.
    pub children: Vec<NodePtr>,
    /// Parent.
    pub parent: Weak<RefCell<Node>>,
}

/// `ServerConfigXml::Document`.
#[derive(Debug, Default)]
pub struct Document {
    /// Whether the file parsed.
    pub ok: bool,
    /// Error.
    pub error: String,
    /// Line of the parse error, when there is one.
    pub error_line: usize,
    /// Comments before the root element.
    pub before: Vec<NodePtr>,
    /// The root element.
    pub root: Option<NodePtr>,
    /// Comments after it.
    pub after: Vec<NodePtr>,
}

/// `ServerConfigXml::makeElement`.
pub fn make_element(name: &str, text: &str) -> NodePtr {
    Rc::new(RefCell::new(Node {
        name: name.to_string(),
        text: text.to_string(),
        ..Node::default()
    }))
}

fn make_comment(text: &str) -> NodePtr {
    Rc::new(RefCell::new(Node {
        comment: true,
        text: text.to_string(),
        ..Node::default()
    }))
}

/// `ServerConfigXml::appendChild`.
pub fn append_child(parent: &NodePtr, child: &NodePtr) {
    child.borrow_mut().parent = Rc::downgrade(parent);
    parent.borrow_mut().children.push(child.clone());
}

/// `ServerConfigXml::elements`: elements only, of one name unless `name` is
/// empty, in order.
pub fn elements(node: Option<&NodePtr>, name: &str) -> Vec<NodePtr> {
    let Some(node) = node else {
        return Vec::new();
    };
    node.borrow()
        .children
        .iter()
        .filter(|c| {
            let c = c.borrow();
            !c.comment && (name.is_empty() || c.name == name)
        })
        .cloned()
        .collect()
}

/// `ServerConfigXml::child`: the first element of that name, as the server's
/// `get()` finds it.
pub fn child(node: Option<&NodePtr>, name: &str) -> Option<NodePtr> {
    node?
        .borrow()
        .children
        .iter()
        .find(|c| {
            let c = c.borrow();
            !c.comment && c.name == name
        })
        .cloned()
}

/// `ServerConfigXml::find`: `a/b/c` from `node`; `None` when any step is
/// missing. An empty path is the node.
pub fn find(node: Option<&NodePtr>, path: &str) -> Option<NodePtr> {
    let mut current = node?.clone();
    for step in path.split('/').filter(|s| !s.is_empty()) {
        current = child(Some(&current), step)?;
    }
    Some(current)
}

/// `ServerConfigXml::ensure`: [`find`], creating every missing step.
pub fn ensure(node: &NodePtr, path: &str) -> NodePtr {
    let mut current = node.clone();
    for step in path.split('/').filter(|s| !s.is_empty()) {
        let next = match child(Some(&current), step) {
            Some(next) => next,
            None => {
                let next = make_element(step, "");
                append_child(&current, &next);
                next
            }
        };
        current = next;
    }
    current
}

fn attribute_index(node: &Node, name: &str) -> Option<usize> {
    node.attributes.iter().position(|(n, _)| n == name)
}

/// Whether `node` has an attribute `name`.
pub fn has_attribute(node: Option<&NodePtr>, name: &str) -> bool {
    node.is_some_and(|n| attribute_index(&n.borrow(), name).is_some())
}

/// The attribute's value; empty when it or the node is not there.
pub fn attribute(node: Option<&NodePtr>, name: &str) -> String {
    let Some(node) = node else {
        return String::new();
    };
    let node = node.borrow();
    attribute_index(&node, name).map_or_else(String::new, |i| node.attributes[i].1.clone())
}

/// Sets the attribute.
pub fn set_attribute(node: &NodePtr, name: &str, value: &str) {
    let mut node = node.borrow_mut();
    match attribute_index(&node, name) {
        Some(i) => node.attributes[i].1 = value.to_string(),
        None => node.attributes.push((name.to_string(), value.to_string())),
    }
}

/// Removes the attribute `name` from `node`, if it has one.
pub fn remove_attribute(node: &NodePtr, name: &str) {
    let mut node = node.borrow_mut();
    if let Some(i) = attribute_index(&node, name) {
        node.attributes.remove(i);
    }
}

/// Whether `node` has no children, no attributes and no text.
pub fn is_empty_element(node: &NodePtr) -> bool {
    let node = node.borrow();
    node.children.is_empty() && node.attributes.is_empty() && node.text.trim().is_empty()
}

fn remove_from(parent: &NodePtr, node: &Node) {
    let mut parent = parent.borrow_mut();
    if let Some(i) = parent
        .children
        .iter()
        .position(|c| std::ptr::eq(c.as_ptr(), node))
    {
        parent.children.remove(i);
    }
}

/// `ServerConfigXml::remove`: takes a node out of its parent.
pub fn remove(node: &NodePtr) {
    let Some(parent) = node.borrow().parent.upgrade() else {
        return;
    };
    remove_from(&parent, &node.borrow());
    node.borrow_mut().parent = Weak::new();
}

/// `ServerConfigXml::move`: moves an element among the elements of its parent
/// by `delta` places, carrying it past comments. Whether it moved.
pub fn move_element(node: &NodePtr, delta: i32) -> bool {
    let Some(parent) = node.borrow().parent.upgrade() else {
        return false;
    };
    if delta == 0 {
        return false;
    }
    let mut parent = parent.borrow_mut();
    let mut element_slots = Vec::new();
    let mut at = None;
    for (i, c) in parent.children.iter().enumerate() {
        if c.borrow().comment {
            continue;
        }
        if Rc::ptr_eq(c, node) {
            at = Some(element_slots.len());
        }
        element_slots.push(i);
    }
    let Some(at) = at else {
        return false;
    };
    let target = at as i64 + delta as i64;
    if target < 0 || target >= element_slots.len() as i64 {
        return false;
    }
    let from = element_slots[at];
    let to = element_slots[target as usize];
    // QList::move(from, to).
    let item = parent.children.remove(from);
    parent.children.insert(to, item);
    true
}

/// `ServerConfigXml::value` with `present`: a value by path from an owner
/// element, `None` when it is not there.
///
/// `a/b` is the text of element b, `a/@x` attribute x of element a, `@x` an
/// attribute of the owner, `.` its own text. Texts are trimmed.
pub fn lookup(owner: Option<&NodePtr>, path: &str) -> Option<String> {
    let owner = owner?;
    if path == "." {
        return Some(owner.borrow().text.trim().to_string());
    }
    if let Some(at) = path.rfind('@') {
        let element = find(Some(owner), &path[..at]);
        let name = &path[at + 1..];
        if !has_attribute(element.as_ref(), name) {
            return None;
        }
        return Some(attribute(element.as_ref(), name));
    }
    let element = find(Some(owner), path)?;
    let text = element.borrow().text.trim().to_string();
    Some(text)
}

/// `ServerConfigXml::value`: [`lookup`], empty when it is not there.
pub fn value(owner: Option<&NodePtr>, path: &str) -> String {
    lookup(owner, path).unwrap_or_default()
}

/// `ServerConfigXml::setValue`: sets a value by the same paths.
///
/// An empty value removes the element or attribute (the server reads an empty
/// element as an empty string rather than its default) and then the groups it
/// leaves empty, up to the owner. `keep_groups` leaves those groups alone: an
/// empty `<vanc/>` still turns VANC on.
pub fn set_value(owner: &NodePtr, path: &str, text: &str, keep_groups: bool) {
    let value = text.trim();

    if path == "." {
        owner.borrow_mut().text = value.to_string();
        return;
    }

    let leaf: NodePtr;
    if let Some(at) = path.rfind('@') {
        let element_path = &path[..at];
        let name = &path[at + 1..];
        if value.is_empty() {
            let Some(found) = find(Some(owner), element_path) else {
                return;
            };
            remove_attribute(&found, name);
            leaf = found;
        } else {
            set_attribute(&ensure(owner, element_path), name, value);
            return;
        }
    } else if !value.is_empty() {
        ensure(owner, path).borrow_mut().text = value.to_string();
        return;
    } else {
        let Some(found) = find(Some(owner), path) else {
            return;
        };
        let has_parent = found.borrow().parent.upgrade().is_some();
        if has_parent && !Rc::ptr_eq(&found, owner) {
            found.borrow_mut().text.clear();
            let bare = {
                let f = found.borrow();
                f.children.is_empty() && f.attributes.is_empty()
            };
            if bare {
                let mut parent = found.borrow().parent.upgrade();
                remove(&found);
                // Walk up through groups left empty.
                while let Some(p) = parent.clone() {
                    let up = p.borrow().parent.upgrade();
                    let empty = {
                        let n = p.borrow();
                        n.children.is_empty() && n.attributes.is_empty() && n.text.trim().is_empty()
                    };
                    if keep_groups || Rc::ptr_eq(&p, owner) || !empty || up.is_none() {
                        break;
                    }
                    let up = up.unwrap();
                    remove_from(&up, &p.borrow());
                    parent = Some(up);
                }
            }
        }
        return;
    }

    // An attribute was removed: drop its element if that left it empty and it
    // is not the owner.
    if !keep_groups && !Rc::ptr_eq(&leaf, owner) && is_empty_element(&leaf) {
        remove(&leaf);
    }
}

/// `ServerConfigXml::parse`.
pub fn parse(xml: &str) -> Document {
    let mut document = Document::default();
    let mut reader = Reader::new(xml);
    let mut stack: Vec<NodePtr> = Vec::new();

    loop {
        let token = match reader.next_token() {
            Ok(Some(token)) => token,
            Ok(None) => break,
            Err(error) => {
                document.error = error.message;
                document.error_line = error.line;
                return document;
            }
        };
        match token {
            Token::StartElement {
                name,
                qualified_name,
                all_attributes,
                ..
            } => {
                // Deliberate difference: the original takes `attributes()`,
                // which leaves out namespace declarations, and the local
                // `name()`, which leaves out the prefix. A config that used a
                // prefix was then written back unreadable ("Namespace prefix
                // 'p' not declared"). Both are kept here.
                let node = make_element(&name, "");
                if let Some((prefix, _)) = qualified_name.split_once(':') {
                    node.borrow_mut().prefix = prefix.to_string();
                }
                node.borrow_mut().attributes = all_attributes;
                match stack.last() {
                    None => {
                        // Unreachable with Qt's reader, which reports a second
                        // root as extra content first; kept as the original has it.
                        if document.root.is_some() {
                            document.error = "More than one root element.".into();
                            return document;
                        }
                        document.root = Some(node.clone());
                    }
                    Some(parent) => append_child(parent, &node),
                }
                stack.push(node);
            }
            Token::EndElement => {
                if let Some(node) = stack.pop() {
                    let trimmed = node.borrow().text.trim().to_string();
                    node.borrow_mut().text = trimmed;
                }
            }
            Token::Characters { text, whitespace } => {
                if let Some(node) = stack.last() {
                    if !whitespace {
                        node.borrow_mut().text.push_str(&text);
                    }
                }
            }
            Token::Comment(text) => {
                let node = make_comment(&text);
                match stack.last() {
                    Some(parent) => append_child(parent, &node),
                    None if document.root.is_none() => document.before.push(node),
                    None => document.after.push(node),
                }
            }
        }
    }

    if document.root.is_none() {
        document.error = "The file holds no XML element.".into();
        return document;
    }
    document.ok = true;
    document
}

/// `ServerConfigXml::escapeText`, plus `\r` as `&#13;`.
///
/// Deliberate difference: the original writes a carriage return as it is,
/// and an XML reader turns it into `\n`, so a value that held one (from
/// `&#13;` in the file) changes on every save. Found by the
/// `server_config_xml` fuzz target; see DIFFERENCES.md.
pub fn escape_text(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\r', "&#13;")
}

/// `ServerConfigXml::escapeAttribute`, plus tab, line feed and carriage
/// return as character references.
///
/// Deliberate difference: the original writes them as they are, and XML
/// attribute-value normalisation reads each back as a space, so an attribute
/// that held one (from `&#9;`, `&#10;` or `&#13;`) loses it on save. Found by
/// the `server_config_xml` fuzz target; see DIFFERENCES.md.
pub fn escape_attribute(text: &str) -> String {
    escape_text(text)
        .replace('"', "&quot;")
        .replace('\t', "&#9;")
        .replace('\n', "&#10;")
}

fn write_node(out: &mut String, node: &NodePtr, depth: usize) {
    let indent = " ".repeat(depth * 4);
    let node = node.borrow();

    if node.comment {
        out.push_str(&format!("{indent}<!--{}-->\n", node.text));
        return;
    }

    let name = if node.prefix.is_empty() {
        node.name.clone()
    } else {
        format!("{}:{}", node.prefix, node.name)
    };
    let mut open = format!("<{name}");
    for (name, value) in &node.attributes {
        open.push_str(&format!(" {}=\"{}\"", name, escape_attribute(value)));
    }

    if node.children.is_empty() {
        if node.text.is_empty() {
            out.push_str(&format!("{indent}{open} />\n"));
        } else {
            out.push_str(&format!(
                "{indent}{open}>{}</{}>\n",
                escape_text(&node.text),
                name
            ));
        }
        return;
    }

    out.push_str(&format!("{indent}{open}>\n"));
    if !node.text.is_empty() {
        out.push_str(&format!("{indent}    {}\n", escape_text(&node.text)));
    }
    for child in &node.children {
        write_node(out, child, depth + 1);
    }
    out.push_str(&format!("{indent}</{name}>\n"));
}

/// `ServerConfigXml::write`.
pub fn write(document: &Document) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
    for node in &document.before {
        write_node(&mut out, node, 0);
    }
    if let Some(root) = &document.root {
        write_node(&mut out, root, 0);
    }
    for node in &document.after {
        out.push('\n');
        write_node(&mut out, node, 0);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // difference: common/server-config-whitespace-values-survives-save
    /// Fuzz finding (server_config_xml): whitespace held in a value by a
    /// character reference must survive a save and a reload.
    #[test]
    fn character_references_survive_write() {
        let document = parse("<a b=\"x\ty\nz\r\nw &#9;&#10;&#13; &amp;\">t&#13;u</a>");
        assert!(document.ok);
        let root = document.root.clone().unwrap();
        assert_eq!(attribute(Some(&root), "b"), "x y z w \t\n\r &");
        assert_eq!(root.borrow().text, "t\ru");
        let written = write(&document);
        assert!(
            written.contains("b=\"x y z w &#9;&#10;&#13; &amp;\""),
            "{written}"
        );
        assert!(written.contains(">t&#13;u</a>"), "{written}");
        let again = parse(&written);
        assert_eq!(attribute(again.root.as_ref(), "b"), "x y z w \t\n\r &");
        assert_eq!(again.root.unwrap().borrow().text, "t\ru");
        assert_eq!(write(&parse(&written)), written);
    }

    // difference: common/server-config-namespaces-survive-save
    /// Fuzz finding (server_config_xml): a config using a namespace prefix
    /// must still read after a save.
    #[test]
    fn namespaces_survive_write() {
        let document = parse(r#"<a xmlns="u" xmlns:p="v" p:c="1" d="2"><p:e>x</p:e></a>"#);
        assert!(document.ok);
        let root = document.root.clone();
        assert_eq!(value(root.as_ref(), "e"), "x");
        assert_eq!(attribute(root.as_ref(), "p:c"), "1");
        let written = write(&document);
        assert!(
            written.contains(r#"<a xmlns="u" xmlns:p="v" p:c="1" d="2">"#),
            "{written}"
        );
        assert!(written.contains("<p:e>x</p:e>"), "{written}");
        let again = parse(&written);
        assert!(again.ok, "{}", again.error);
        assert_eq!(write(&again), written);
    }

    /// Fuzz finding (server_config_xml, CI 2026-12-10): `<:1nxml xmlns:="..."/>`
    /// parsed, and was written back as `<1nxml xmlns:="..." />`, which does
    /// not. Qt 6.4 refuses it, and every other name with an empty prefix or
    /// local part, with these messages (checked against QXmlStreamReader).
    #[test]
    fn names_with_an_empty_part_are_refused_as_qt_does() {
        let fuzz =
            String::from_utf8_lossy(b"<:1nxml\xef\xbf xmlns:=\"\xf6\x00\xf6\xeeio\xee\"\r/>");
        let cases: &[(&str, &str)] = &[
            (&fuzz, "Expected '?', '!', or '[a-zA-Z]', but got ':'."),
            ("<a><:b/></a>", "Unexpected ':'."),
            ("<a:/>", "Expected '>' or '/', but got ':'."),
            ("<a: />", "Expected '>' or '/', but got ':'."),
            (
                "<a:b:c xmlns:a=\"u\"/>",
                "Expected '>' or '/', but got ':'.",
            ),
            ("<a::b/>", "Invalid XML name."),
            ("<a xmlns:=\"u\"/>", "Expected '=', but got ':'."),
            ("<a x:=\"1\"/>", "Expected '=', but got ':'."),
            (
                "<a xmlns:b=\"u\" b::d=\"1\"/>",
                "Expected '=', but got ':'.",
            ),
            (
                "<a xmlns:b=\"u\"><b:c></b:c:></a>",
                "Expected '>', but got ':'.",
            ),
            ("<?a:b ?><r/>", "Expected ' ' or '?', but got ':'."),
            ("<r a=\"&ab:c;\"/>", "Expected ';', but got ':'."),
            ("<r>&-;</r>", "Expected '#' or '[a-zA-Z]', but got '-'."),
            (
                "<!DOCTYPE r [<!ENTITY a:b \"x\">]><r/>",
                "Expected ' ', but got ':'.",
            ),
            (
                "<!DOCTYPE r [<!ENTITY :b \"x\">]><r/>",
                "Expected '%' or '[a-zA-Z]', but got ':'.",
            ),
        ];
        for (xml, error) in cases {
            let document = parse(xml);
            assert!(!document.ok, "{xml}");
            assert_eq!(document.error, *error, "{xml}");
        }
        // Still read: one colon, and the attribute names Qt does not check.
        for xml in [
            "<a:é xmlns:a=\"u\"/>",
            "<a xmlns:b=\"u\" b:1=\"2\"/>",
            "<a xmlns:1=\"u\"/>",
            "<a xml:lang=\"en\"/>",
            "<xml:a/>",
        ] {
            let document = parse(xml);
            assert!(document.ok, "{xml}: {}", document.error);
            assert_eq!(write(&parse(&write(&document))), write(&document));
        }
    }

    /// Qt refuses a name past 4,096 UTF-16 units (Qt 6.4.2 as Debian and
    /// Ubuntu ship it), wherever it scans one.
    #[test]
    fn names_past_4096_units_are_refused() {
        let error = "Length of XML attribute name exceeds implemnetation limits (4KiB characters).";
        let long = |n| "a".repeat(n);
        assert!(parse(&format!("<{}/>", long(4096))).ok);
        assert_eq!(parse(&format!("<{}/>", long(4097))).error, error);
        assert!(parse(&format!("<a:{} xmlns:a=\"u\"/>", long(4094))).ok);
        assert_eq!(
            parse(&format!("<a:{} xmlns:a=\"u\"/>", long(4095))).error,
            error
        );
        assert_eq!(parse(&format!("<r {}=\"1\"/>", long(5000))).error, error);
        assert_eq!(parse(&format!("<?{} ?><r/>", long(5000))).error, error);
    }

    /// Namespace declarations as Qt's `QXmlStreamReader` takes them: not
    /// attributes (so repeating one is fine), some illegal, and attributes
    /// clash by local name and namespace URI. Found while checking the fuzz
    /// finding above; these used to differ from Qt.
    #[test]
    fn namespaces_are_resolved_as_qt_does() {
        let cases: &[(&str, &str)] = &[
            ("<a xmlns:a=\"u\" xmlns:a=\"v\"/>", ""),
            ("<a xmlns=\"u\" xmlns=\"v\"/>", ""),
            ("<a xmlns=\"\"/>", ""),
            ("<a xmlns:p=\"u\" p:x=\"1\" x=\"2\"/>", ""),
            ("<a p:x=\"1\" xmlns:p=\"u\"/>", ""),
            (
                "<a xmlns:xml=\"http://www.w3.org/XML/1998/namespace\"/>",
                "",
            ),
            (
                "<a xmlns:a=\"\" b:c=\"1\"/>",
                "Illegal namespace declaration.",
            ),
            ("<a xmlns:xml=\"u\"/>", "Illegal namespace declaration."),
            ("<a xmlns:xmlns=\"u\"/>", "Illegal namespace declaration."),
            (
                "<a xmlns=\"http://www.w3.org/2000/xmlns/\"/>",
                "Illegal namespace declaration.",
            ),
            (
                "<a xmlns:p=\"http://www.w3.org/XML/1998/namespace\"/>",
                "Illegal namespace declaration.",
            ),
            (
                "<a xmlns:p=\"u\" xmlns:q=\"u\" p:x=\"1\" q:x=\"2\" r:z=\"3\"/>",
                "Attribute 'q:x' redefined.",
            ),
            ("<a p:x=\"1\" x=\"2\"/>", "Attribute 'x' redefined."),
            (
                "<a xml:lang=\"en\" xml:lang=\"fr\"/>",
                "Attribute 'xml:lang' redefined.",
            ),
            // The last error found wins: attributes after the element.
            ("<b:a a:b=\"2\"/>", "Namespace prefix 'a' not declared"),
            (
                "<a p:x=\"1\" q:y=\"2\"/>",
                "Namespace prefix 'q' not declared",
            ),
            ("<xmlns:a/>", "Namespace prefix 'xmlns' not declared"),
            (
                "<a><b xmlns:p=\"u\"/><p:c/></a>",
                "Namespace prefix 'p' not declared",
            ),
        ];
        for (xml, error) in cases {
            let document = parse(xml);
            assert_eq!(document.error, *error, "{xml}");
            if document.ok {
                assert_eq!(write(&parse(&write(&document))), write(&document), "{xml}");
            }
        }
        // An illegal declaration stops the reader where it is.
        let document = parse("<a xmlns:p=\"\"\n\n  b=\"1\"/>");
        assert_eq!(document.error_line, 1);
        let document = parse("<a x=\"1\"\n\n x=\"2\"\n/>");
        assert_eq!(document.error_line, 4);
    }

    /// Fuzz finding (server_config_xml, crash-745f8944): `<:: xmlns:="…">`
    /// once parsed to an element with an empty name, written as `< xmlns:=…`
    /// and read back as `<:`, so every save changed the file. Qt's reader
    /// (6.4, checked) refuses it, as it refuses every name with an empty
    /// prefix or local part; the reader now scans qualified names with Qt's
    /// one-colon rule, and the messages below are Qt's.
    #[test]
    fn names_with_empty_parts_are_refused_like_qt() {
        let crash = String::from_utf8_lossy(b"<:: xmlns:=\x22\xf6\xee\x22\x0d\xcb\xcb\xcb\xcb\xcbQrsion\x0a=\x0a\x0d\x0a\x0d\x0a\x0d\x0d'\x00\x00\x0a\x0d\x09\x09\x09\x09\x09\x09\x09\x09\x09\x09:\xcb\xcb\x89=\x22\xf6\xeeio\xee\x22\x0d/>\x00\x00\x00\x00'\x0a\x0d\x0a \x0a\x0d\x0d\x0d\x0a\x0a \x0a\x0d\x09\x09\x09\x09\x09\x09\x09\x09\x09\x09:\xcb\xcb\x89=\x22\xf6\xeeio\xee\x22\x0d/>");
        let document = parse(&crash);
        assert!(!document.ok);
        assert_eq!(
            document.error,
            "Expected '?', '!', or '[a-zA-Z]', but got ':'."
        );

        for (xml, error) in [
            ("<:a/>", "Expected '?', '!', or '[a-zA-Z]', but got ':'."),
            ("<a:/>", "Expected '>' or '/', but got ':'."),
            ("<a:b:c/>", "Expected '>' or '/', but got ':'."),
            (
                r#"<a xmlns:p="u"><p:/></a>"#,
                "Expected '>' or '/', but got ':'.",
            ),
            (r#"<a :x="1"/>"#, "Expected '>' or '/', but got ':'."),
            (r#"<a xmlns:="u"/>"#, "Expected '=', but got ':'."),
            (r#"<a xmlns:="" :x="1"/>"#, "Expected '=', but got ':'."),
            (r#"<a x:="1"/>"#, "Expected '=', but got ':'."),
            (r#"<a b::c="1"/>"#, "Expected '=', but got ':'."),
            (r#"<a x:y:z="1"/>"#, "Expected '=', but got ':'."),
            (r#"<a xmlns:p="u" p:="1"/>"#, "Expected '=', but got ':'."),
            ("<a></a:>", "Expected '>', but got ':'."),
            ("<a></a::b>", "Expected '>', but got ':'."),
            ("<?a:b x?><r/>", "Expected ' ' or '?', but got ':'."),
        ] {
            let document = parse(xml);
            assert!(!document.ok, "{xml} parsed");
            assert_eq!(document.error, error, "{xml}");
        }

        for xml in [
            r#"<a:b xmlns:a="u"></a:b>"#,
            r#"<a xmlns:p="u" p:x="1"><p:b/></a>"#,
        ] {
            let document = parse(xml);
            assert!(document.ok, "{xml}: {}", document.error);
            let written = write(&document);
            assert_eq!(write(&parse(&written)), written, "{xml}");
        }
    }

    /// Deep review (PR #357): Qt checks element names against XML 1.0's
    /// tables per UTF-16 unit, and takes the XML declaration only at the very
    /// first character. Both used to read in the port and not in the C++
    /// config editor. Messages and lines are Qt 6.4.2's.
    #[test]
    fn names_and_declarations_are_checked_as_qt_does() {
        for (xml, error, line) in [
            ("<channel\u{85}s/>", "Invalid XML name.", 1),
            ("<a\u{a0}b/>", "Invalid XML name.", 1),
            ("<a\u{d7}b/>", "Invalid XML name.", 1),
            ("<a\u{1f600}/>", "Invalid XML name.", 1),
            (
                "\n<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<configuration/>",
                "XML declaration not at start of document.",
                2,
            ),
            (
                " <?xml version=\"1.0\"?><r/>",
                "XML declaration not at start of document.",
                1,
            ),
            (
                "<?xml version=\"1.0\"?>\n<?xml version=\"1.0\"?><r/>",
                "XML declaration not at start of document.",
                2,
            ),
            (
                "<r/><?XmL x?>",
                "XML declaration not at start of document.",
                1,
            ),
            ("<r><?xml?></r>", "Invalid processing instruction name.", 1),
            (
                "<r><?a\u{d7}b x\n\n?></r>",
                "a\u{d7}b is an invalid processing instruction name.",
                3,
            ),
        ] {
            let document = parse(xml);
            assert!(!document.ok, "{xml:?}");
            assert_eq!(
                (document.error.as_str(), document.error_line),
                (error, line),
                "{xml:?}"
            );
        }
        for xml in [
            "<?xml version=\"1.0\"?><a\u{e9}\u{b7}\u{300}/>",
            "<r><?xml-stylesheet href=\"a\"?></r>",
            "<r><?a\u{a0}b?></r>",
            "<\u{4e00}\u{3005}/>",
        ] {
            let document = parse(xml);
            assert!(document.ok, "{xml:?}: {}", document.error);
        }
    }
}
