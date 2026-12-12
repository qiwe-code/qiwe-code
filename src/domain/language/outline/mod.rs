//! Build a bounded, source-ordered outline from a draft without starting a server.
use super::{Language, Position};
use std::path::Path;
mod lines;
#[cfg(test)]
mod tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Type,
    Function,
    Field,
    Value,
    Tag,
    Section,
}

#[derive(Debug, Clone)]
pub(crate) struct Item {
    pub name: String,
    pub kind: Kind,
    pub position: Position,
    pub depth: usize,
}
const MAX_ITEMS: usize = 3000;

pub(crate) fn parse(path: &Path, text: &str) -> Vec<Item> {
    let language = Language::for_path(path);
    let grammar: tree_sitter::Language = match language {
        Some(Language::Rust) => tree_sitter_rust::LANGUAGE,
        Some(Language::Go) => tree_sitter_go::LANGUAGE,
        Some(Language::Php) => tree_sitter_php::LANGUAGE_PHP,
        Some(Language::Html) => tree_sitter_html::LANGUAGE,
        Some(Language::TypeScript) => tree_sitter_typescript::LANGUAGE_TYPESCRIPT,
        Some(
            Language::JavaScript
            | Language::JavaScriptReact
            | Language::TypeScriptReact
            | Language::Json
            | Language::JsonComments,
        ) => tree_sitter_typescript::LANGUAGE_TSX,
        _ => return lines::parse(path, language, text),
    }
    .into();
    let mut parser = tree_sitter::Parser::new();
    if parser.set_language(&grammar).is_err() {
        return Vec::new();
    }
    // Wrap object literals so that the expression grammar preserves JSON keys.
    let wrapped;
    let json = matches!(language, Some(Language::Json | Language::JsonComments));
    let source = if json {
        wrapped = format!("({text}\n)");
        wrapped.as_str()
    } else {
        text
    };
    let mut out = Vec::new();
    if let Some(tree) = parser.parse(source, None) {
        walk(tree.root_node(), source, 0, 0, &mut out);
    }
    if json {
        for item in &mut out {
            if item.position.line == 0 {
                item.position.character = item.position.character.saturating_sub(1);
            }
        }
    }
    out
}

fn walk(
    node: tree_sitter::Node<'_>,
    source: &str,
    depth: usize,
    level: usize,
    out: &mut Vec<Item>,
) {
    if level > 128 || out.len() >= MAX_ITEMS {
        return;
    }
    let mut next = depth;
    if let Some((name, kind)) = declaration(node) {
        let label = source[name.byte_range()].trim_matches(['"', '\'']);
        let start = name.start_position();
        let offset = name.start_byte() - start.column;
        out.push(Item {
            name: label.chars().take(150).collect(),
            kind,
            depth,
            position: Position {
                line: start.row as u32,
                character: source[offset..name.start_byte()].encode_utf16().count() as u32,
            },
        });
        next += 1;
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        if out.len() >= MAX_ITEMS {
            break;
        }
        walk(child, source, next, level + 1, out);
    }
}

fn declaration(node: tree_sitter::Node<'_>) -> Option<(tree_sitter::Node<'_>, Kind)> {
    use Kind::*;
    let field = |key| node.child_by_field_name(key);
    let kind = match node.kind() {
        "class_declaration"
        | "abstract_class_declaration"
        | "interface_declaration"
        | "trait_declaration"
        | "enum_declaration"
        | "type_alias_declaration"
        | "type_spec"
        | "struct_item"
        | "trait_item"
        | "type_item"
        | "enum_item"
        | "union_item"
        | "mod_item"
        | "namespace_definition"
        | "internal_module" => Type,
        "impl_item" => return Some((field("type")?, Type)),
        "function_item"
        | "function_signature_item"
        | "function_declaration"
        | "generator_function_declaration"
        | "method_declaration"
        | "method_definition"
        | "method_signature"
        | "function_definition"
        | "function_signature"
        | "macro_definition" => Function,
        "variable_declarator"
        | "const_item"
        | "static_item"
        | "const_spec"
        | "var_spec"
        | "let_declaration" => {
            if field("value").is_some_and(|v| {
                matches!(
                    v.kind(),
                    "arrow_function" | "function_expression" | "closure_expression"
                )
            }) {
                Function
            } else {
                Value
            }
        }
        "pair" => return Some((field("key")?, Field)),
        "field_declaration"
        | "public_field_definition"
        | "property_signature"
        | "property_element"
        | "enum_variant"
        | "enum_case" => Field,
        "jsx_element" => return Some((field("open_tag")?.child_by_field_name("name")?, Tag)),
        "jsx_self_closing_element" => Tag,
        "element" | "script_element" | "style_element" => {
            return Some((node.named_child(0)?.named_child(0)?, Tag));
        }
        _ => return None,
    };
    Some((field("name").or_else(|| field("pattern"))?, kind))
}
