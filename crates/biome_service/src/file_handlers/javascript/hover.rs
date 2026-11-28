use crate::file_handlers::ResolveHoverParams;
use crate::workspace::{HoverDeclaration, HoverResult};
use biome_db::Source;
use biome_js_semantic::semantic_model_from_source;
use biome_js_syntax::JsSyntaxKind::*;
use biome_js_syntax::{
    AnyJsClassMember, AnyJsFunction, AnyJsIdentifierReference, AnyJsModuleItem, AnyJsObjectMember,
    AnyJsRoot, AnyTsVariableAnnotation, JsForVariableDeclaration, JsFormalParameter,
    JsRestParameter, JsSyntaxNode, JsVariableDeclaration, JsVariableDeclarator,
    TsDeclareFunctionDeclaration,
};
use biome_jsdoc_comment::JsdocComment;
use biome_languages::LanguageDb;
use biome_parser::db::{AnalyzedSource, SourceExt};
use biome_rowan::{AstNode, AstSeparatedList, TextSize};
use tracing::debug;

#[tracing::instrument(level = "debug", skip_all, fields(offset = ?params.offset))]
pub(crate) fn hover(params: ResolveHoverParams) -> Option<HoverResult> {
    // The Workspace requests hover only for whole documents, not for the
    // snippets embedded in them.
    let AnalyzedSource::Source(source) = params.parsed_source else {
        return None;
    };
    let db = &params.workspace_db;
    let position = HoverPosition::new(db, source, u32::from(params.offset));
    hover_at(db, position)
}

/// A cursor position in a JavaScript or TypeScript source.
#[salsa::interned]
#[derive(Debug)]
struct HoverPosition {
    #[returns(copy)]
    source: Source,
    /// The byte offset of the cursor in the text of the source.
    #[returns(copy)]
    offset: u32,
}

/// Returns the written declaration of the name at `position`, or `None` when
/// the cursor isn't on a name whose declaration is described. The result is
/// computed once for each parse of the source.
// A pointer moving over the code requests a new position often, so only the
// results of the most recent positions are kept.
#[salsa::tracked(lru = 200, returns(clone))]
fn hover_at(db: &dyn LanguageDb, position: HoverPosition<'_>) -> Option<HoverResult> {
    debug!("Computing the hover");
    let source = position.source(db);
    let offset = TextSize::from(position.offset(db));
    let root: AnyJsRoot = source.parsed(db).tree();
    let name = root.syntax().token_at_offset(offset).find(|token| {
        matches!(token.kind(), IDENT | JSX_IDENT)
            && token.text_trimmed_range().contains_inclusive(offset)
    })?;
    let parent = name.parent()?;
    // A use of a name is described by its declaration. The name written in a
    // declaration is the binding itself.
    let binding = match AnyJsIdentifierReference::cast(parent.clone()) {
        Some(reference) => semantic_model_from_source(db, source)
            .binding(&reference)?
            .syntax(),
        None => parent,
    };
    let binding_name = binding.text_trimmed().to_string();
    let declaration = binding.parent()?;
    let (declaration, documentation) = match declaration.kind() {
        // `const colors: Palette`, `let copy`, and `const color` in
        // `for (const color of colors)`. A name in a destructuring pattern
        // isn't described.
        JS_VARIABLE_DECLARATOR => {
            let declarator = JsVariableDeclarator::cast(declaration)?;
            let list_or_for = declarator.syntax().parent()?;
            let kind = match JsForVariableDeclaration::cast_ref(&list_or_for) {
                Some(for_declaration) => for_declaration.kind_token().ok()?,
                None => JsVariableDeclaration::cast(list_or_for.parent()?)?
                    .kind()
                    .ok()?,
            };
            // `let ready!: boolean` marks the name as assigned before use.
            let (name, type_annotation) = match declarator.variable_annotation() {
                Some(AnyTsVariableAnnotation::TsDefiniteVariableAnnotation(definite)) => (
                    format!("{binding_name}!"),
                    definite.type_annotation().ok()?.ty().ok().map(text_of),
                ),
                Some(AnyTsVariableAnnotation::TsTypeAnnotation(annotation)) => {
                    (binding_name, annotation.ty().ok().map(text_of))
                }
                None => (binding_name, None),
            };
            (
                HoverDeclaration {
                    keywords: vec![kind.text_trimmed().to_string()],
                    name,
                    type_parameters: Vec::new(),
                    parameters: None,
                    type_annotation,
                },
                documentation_of(declarator.syntax()),
            )
        }
        // `function paint(color)`: the function as written before its body.
        JS_FUNCTION_DECLARATION
        | JS_FUNCTION_EXPORT_DEFAULT_DECLARATION
        | JS_FUNCTION_EXPRESSION
        | TS_DECLARE_FUNCTION_DECLARATION => {
            let (async_token, star_token, type_parameters, parameters, return_type) =
                match AnyJsFunction::cast(declaration.clone()) {
                    Some(function) => (
                        function.async_token(),
                        function.star_token(),
                        function.type_parameters(),
                        function.parenthesized_parameters()?,
                        function.return_type_annotation(),
                    ),
                    None => {
                        let function = TsDeclareFunctionDeclaration::cast(declaration.clone())?;
                        (
                            function.async_token(),
                            None,
                            function.type_parameters(),
                            function.parameters().ok()?,
                            function.return_type_annotation(),
                        )
                    }
                };
            let function_keyword = if star_token.is_some() {
                "function*"
            } else {
                "function"
            };
            (
                HoverDeclaration {
                    keywords: async_token
                        .map(|token| token.text_trimmed().to_string())
                        .into_iter()
                        .chain([function_keyword.to_string()])
                        .collect(),
                    name: binding_name,
                    type_parameters: type_parameters.map_or_default(|type_parameters| {
                        type_parameters
                            .items()
                            .iter()
                            .filter_map(|parameter| parameter.ok().map(text_of))
                            .collect()
                    }),
                    parameters: Some(
                        parameters
                            .items()
                            .iter()
                            .filter_map(|parameter| parameter.ok().map(text_of))
                            .collect(),
                    ),
                    type_annotation: return_type
                        .and_then(|return_type| return_type.ty().ok())
                        .map(text_of),
                },
                documentation_of(&declaration),
            )
        }
        // `(parameter) size?: number` and `(parameter) ...rest: string[]`,
        // without the default value.
        JS_FORMAL_PARAMETER | JS_REST_PARAMETER | JS_ARROW_FUNCTION_EXPRESSION => {
            let (name, type_annotation) = match declaration.kind() {
                JS_FORMAL_PARAMETER => {
                    let parameter = JsFormalParameter::cast(declaration.clone())?;
                    let optional = if parameter.question_mark_token().is_some() {
                        "?"
                    } else {
                        ""
                    };
                    (
                        format!("{binding_name}{optional}"),
                        parameter
                            .type_annotation()
                            .and_then(|a| a.ty().ok())
                            .map(text_of),
                    )
                }
                JS_REST_PARAMETER => (
                    format!("...{binding_name}"),
                    JsRestParameter::cast(declaration.clone())?
                        .type_annotation()
                        .and_then(|annotation| annotation.ty().ok())
                        .map(text_of),
                ),
                // `color => color`, where the only parameter has no
                // parentheses.
                _ => (binding_name.clone(), None),
            };
            // The documentation of a parameter is in the documentation of its
            // function, which holds the parameters or, for `color => color`,
            // is the declaration itself.
            let function = match declaration.kind() {
                JS_ARROW_FUNCTION_EXPRESSION => Some(declaration.clone()),
                _ => declaration
                    .ancestors()
                    .find(|node| matches!(node.kind(), JS_PARAMETERS | JS_CONSTRUCTOR_PARAMETERS))
                    .and_then(|parameters| parameters.parent()),
            };
            let documentation = function
                .as_ref()
                .and_then(documentation_of)
                .and_then(|documentation| parameter_description(&documentation, &binding_name));
            (
                HoverDeclaration {
                    keywords: vec![String::from("(parameter)")],
                    name,
                    type_parameters: Vec::new(),
                    parameters: None,
                    type_annotation,
                },
                documentation,
            )
        }
        _ => return None,
    };

    Some(HoverResult {
        range: name.text_trimmed_range(),
        declaration,
        documentation,
    })
}

/// Returns the text of `node` as written, without the trivia around it.
fn text_of(node: impl AstNode) -> String {
    node.syntax().text_trimmed().to_string()
}

/// Returns the documentation comment written before `node`, or before the
/// statement, export or member that holds it. The comment before
/// `export const paint = (color) => color;` documents the arrow function.
fn documentation_of(node: &JsSyntaxNode) -> Option<String> {
    for ancestor in node.ancestors() {
        if let Ok(comment) = JsdocComment::try_from(&ancestor) {
            return Some(comment.to_string());
        }
        // A statement or member ends the search, after the export that holds
        // it: the comment of `export function paint() {}` is before `export`.
        if AnyJsModuleItem::can_cast(ancestor.kind())
            || AnyJsClassMember::can_cast(ancestor.kind())
            || AnyJsObjectMember::can_cast(ancestor.kind())
        {
            return ancestor
                .parent()
                .filter(|parent| parent.kind() == JS_EXPORT)
                .and_then(|export| JsdocComment::try_from(&export).ok())
                .map(|comment| comment.to_string());
        }
    }
    None
}

/// Returns the description that the `@param` tag of `name` gives in
/// `documentation`, with the lines it spans joined by line breaks, or `None`
/// when no tag describes `name`.
///
/// The tag can give a type and mark the parameter optional, as in
/// `@param {string} [color="red"] - The color.`
fn parameter_description(documentation: &str, name: &str) -> Option<String> {
    let mut lines = documentation.lines();
    while let Some(line) = lines.next() {
        let Some(tag) = line.strip_prefix("@param") else {
            continue;
        };
        let mut rest = tag.trim_start();
        if let Some(typed) = rest.strip_prefix('{') {
            // A type can hold braces of its own, as in `{{ dark: boolean }}`.
            let mut depth = 1;
            let (end, _) = typed.char_indices().find(|(_, character)| {
                match character {
                    '{' => depth += 1,
                    '}' => depth -= 1,
                    _ => {}
                }
                depth == 0
            })?;
            rest = typed[end + 1..].trim_start();
        }
        let (tag_name, after_name) = match rest.strip_prefix('[') {
            Some(optional) => {
                let end = optional.find(']')?;
                let name = optional[..end].split('=').next().unwrap_or_default();
                (name.trim(), &optional[end + 1..])
            }
            None => rest.split_at(rest.find(char::is_whitespace).unwrap_or(rest.len())),
        };
        if tag_name != name {
            continue;
        }
        let first_line = after_name.trim_start();
        let first_line = first_line
            .strip_prefix('-')
            .unwrap_or(first_line)
            .trim_start();
        let continuation = lines.by_ref().take_while(|line| !line.starts_with('@'));
        let lines: Vec<_> = std::iter::once(first_line).chain(continuation).collect();
        let description = lines.join("\n");
        let description = description.trim();
        return (!description.is_empty()).then(|| description.to_string());
    }
    None
}
