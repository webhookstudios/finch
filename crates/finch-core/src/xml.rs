//! A tiny forgiving XML tree, enough for podcast feeds and OPML files. Element names are
//! stored as `{namespace}local` when the prefix is declared, so lookups don't depend on which
//! prefix a feed chose.

use std::collections::HashMap;

use quick_xml::events::{BytesStart, Event};
use quick_xml::reader::Reader;

#[derive(Debug, Default)]
pub struct Node {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
    pub text: String,
}

impl Node {
    pub fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|c| c.name == name)
    }

    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> + 'a {
        self.children.iter().filter(move |c| c.name == name)
    }

    pub fn attr(&self, name: &str) -> &str {
        self.attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str()).unwrap_or("")
    }

    /// Trimmed text of a child found by a `/`-separated path.
    pub fn text_at(&self, path: &str) -> String {
        let mut node = self;
        // Split on '/' outside {namespace} braces (namespace addresses contain slashes).
        let mut parts = Vec::new();
        let (mut depth, mut start) = (0, 0);
        for (i, c) in path.char_indices() {
            match c {
                '{' => depth += 1,
                '}' => depth -= 1,
                '/' if depth == 0 => {
                    parts.push(&path[start..i]);
                    start = i + 1;
                }
                _ => {}
            }
        }
        parts.push(&path[start..]);
        for part in parts {
            match node.child(part) {
                Some(n) => node = n,
                None => return String::new(),
            }
        }
        node.text.trim().to_string()
    }

    pub fn walk<'a>(&'a self, out: &mut Vec<&'a Node>) {
        out.push(self);
        for c in &self.children {
            c.walk(out);
        }
    }
}

fn resolve(raw: &str, scopes: &[HashMap<String, String>]) -> String {
    let (prefix, local) = match raw.split_once(':') {
        Some((p, l)) => (p, l),
        None => ("", raw),
    };
    for scope in scopes.iter().rev() {
        if let Some(ns) = scope.get(prefix) {
            return if ns.is_empty() { local.to_string() } else { format!("{{{ns}}}{local}") };
        }
    }
    raw.to_string()
}

fn open(e: &BytesStart<'_>, scopes: &mut Vec<HashMap<String, String>>) -> Node {
    let mut scope = HashMap::new();
    let mut attrs = Vec::new();
    for a in e.attributes().with_checks(false).flatten() {
        let key = String::from_utf8_lossy(a.key.as_ref()).to_string();
        let value = a.normalized_value(quick_xml::XmlVersion::Implicit1_0).map(|v| v.to_string()).unwrap_or_else(|_| String::from_utf8_lossy(&a.value).to_string());
        if key == "xmlns" {
            // The default namespace: RSS feeds have none; Atom's is recorded as plain names.
            scope.insert(String::new(), if value.contains("Atom") || value.contains("opml") { String::new() } else { value.clone() });
        } else if let Some(p) = key.strip_prefix("xmlns:") {
            scope.insert(p.to_string(), value.clone());
        }
        attrs.push((key, value));
    }
    scopes.push(scope);
    let raw = String::from_utf8_lossy(e.name().as_ref()).to_string();
    let name = if raw.contains(':') { resolve(&raw, scopes) } else { raw };
    Node { name, attrs, ..Default::default() }
}

fn entity(name: &str) -> Option<&'static str> {
    Some(match name {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        _ => return None,
    })
}

pub fn parse(data: &[u8]) -> Result<Node, String> {
    let mut reader = Reader::from_reader(data);
    reader.config_mut().check_end_names = false;
    let mut buf = Vec::new();
    let mut stack: Vec<Node> = vec![Node::default()];
    let mut scopes: Vec<HashMap<String, String>> = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let n = open(&e, &mut scopes);
                stack.push(n);
            }
            Ok(Event::Empty(e)) => {
                let n = open(&e, &mut scopes);
                scopes.pop();
                stack.last_mut().unwrap().children.push(n);
            }
            Ok(Event::End(_)) => {
                if stack.len() > 1 {
                    let n = stack.pop().unwrap();
                    scopes.pop();
                    stack.last_mut().unwrap().children.push(n);
                }
            }
            Ok(Event::Text(t)) => {
                if let Ok(s) = t.decode() {
                    stack.last_mut().unwrap().text.push_str(&s);
                }
            }
            Ok(Event::CData(t)) => {
                stack.last_mut().unwrap().text.push_str(&String::from_utf8_lossy(&t.into_inner()));
            }
            Ok(Event::GeneralRef(r)) => {
                let top = stack.last_mut().unwrap();
                if let Ok(Some(c)) = r.resolve_char_ref() {
                    top.text.push(c);
                } else if let Ok(name) = r.decode() {
                    match entity(&name) {
                        Some(s) => top.text.push_str(s),
                        None => {
                            top.text.push('&');
                            top.text.push_str(&name);
                            top.text.push(';');
                        }
                    }
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(e) => {
                // Keep what was read if the document at least got going.
                if stack.len() > 1 || !stack[0].children.is_empty() {
                    break;
                }
                return Err(e.to_string());
            }
        }
        buf.clear();
    }
    while stack.len() > 1 {
        let n = stack.pop().unwrap();
        stack.last_mut().unwrap().children.push(n);
    }
    let mut root = stack.pop().unwrap();
    root.children.pop().ok_or_else(|| "empty document".to_string())
}
