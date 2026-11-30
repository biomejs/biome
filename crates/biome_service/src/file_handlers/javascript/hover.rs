use crate::file_handlers::ResolveHoverParams;
use crate::workspace::{HoverDeclaration, HoverResult};
use biome_db::Source;
use biome_js_semantic::semantic_model_from_source;
use biome_js_syntax::JsSyntaxKind::*;
use biome_js_syntax::{
    AnyJsClassMember, AnyJsFunction, AnyJsIdentifierReference, AnyJsModuleItem, AnyJsObjectMember,
    AnyJsRoot, AnyTsVariableAnnotation, JsForVariableDeclaration, JsFormalParameter, JsLanguage,
    JsRestParameter, JsSyntaxNode, JsVariableDeclaration, JsVariableDeclarator,
    TsDeclareFunctionDeclaration, TsInterfaceDeclaration, TsTypeAliasDeclaration, TsTypeParameters,
};
use biome_jsdoc_comment::{Jsdoc, jsdoc_comment_before};
use biome_languages::LanguageDb;
use biome_parser::db::{AnalyzedSource, SourceExt};
use biome_rowan::{AstNode, AstSeparatedList, SyntaxTriviaPiece, TextSize};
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
    let text = source.text(db);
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
                    value: None,
                },
                documentation_of(declarator.syntax()).and_then(|comment| markdown(&comment, text)),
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
                    type_parameters: texts_of_type_parameters(type_parameters),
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
                    value: None,
                },
                documentation_of(&declaration).and_then(|comment| markdown(&comment, text)),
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
                .and_then(|comment| {
                    Jsdoc::from_trivia(&comment)
                        .parameter(text, &binding_name)
                        .and_then(|tag| tag.description_to_markdown(text).ok())
                })
                .filter(|description| !description.is_empty());
            (
                HoverDeclaration {
                    keywords: vec![String::from("(parameter)")],
                    name,
                    type_parameters: Vec::new(),
                    parameters: None,
                    type_annotation,
                    value: None,
                },
                documentation,
            )
        }
        // `type Palette = Theme`, with the type the alias stands for.
        TS_TYPE_ALIAS_DECLARATION => {
            let alias = TsTypeAliasDeclaration::cast(declaration)?;
            (
                HoverDeclaration {
                    keywords: vec![String::from("type")],
                    name: binding_name,
                    type_parameters: texts_of_type_parameters(alias.type_parameters()),
                    parameters: None,
                    type_annotation: None,
                    value: alias.ty().ok().map(text_of),
                },
                documentation_of(alias.syntax()).and_then(|comment| markdown(&comment, text)),
            )
        }
        // `interface Swatch<T>`, without its `extends` clause and its body.
        TS_INTERFACE_DECLARATION => {
            let interface = TsInterfaceDeclaration::cast(declaration)?;
            (
                HoverDeclaration {
                    keywords: vec![String::from("interface")],
                    name: binding_name,
                    type_parameters: texts_of_type_parameters(interface.type_parameters()),
                    parameters: None,
                    type_annotation: None,
                    value: None,
                },
                documentation_of(interface.syntax()).and_then(|comment| markdown(&comment, text)),
            )
        }
        _ => return None,
    };

    Some(HoverResult {
        range: name.text_trimmed_range(),
        declaration,
        documentation,
        // The Workspace fills the destinations, which can be in other
        // modules, after this query.
        type_definition: None,
        declared_in: None,
    })
}

/// Returns the text of each type parameter as written, such as
/// `T extends string`, or no text when there are no type parameters.
fn texts_of_type_parameters(type_parameters: Option<TsTypeParameters>) -> Vec<String> {
    type_parameters.map_or_default(|type_parameters| {
        type_parameters
            .items()
            .iter()
            .filter_map(|parameter| parameter.ok().map(text_of))
            .collect()
    })
}

/// Returns the text of `node` as written, without the trivia around it.
fn text_of(node: impl AstNode) -> String {
    node.syntax().text_trimmed().to_string()
}

/// Returns the documentation comment written before `node`, or before the
/// statement, export or member that holds it. The comment before
/// `export const paint = (color) => color;` documents the arrow function.
fn documentation_of(node: &JsSyntaxNode) -> Option<SyntaxTriviaPiece<JsLanguage>> {
    for ancestor in node.ancestors() {
        if let Some(comment) = jsdoc_comment_before(&ancestor) {
            return Some(comment);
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
                .and_then(|export| jsdoc_comment_before(&export));
        }
    }
    None
}

/// Returns the JSDoc `comment` of the document `source` as Markdown, or
/// `None` for an empty comment such as `/** */`.
fn markdown(comment: &SyntaxTriviaPiece<JsLanguage>, source: &str) -> Option<String> {
    Jsdoc::from_trivia(comment)
        .to_markdown(source)
        .ok()
        .filter(|markdown| !markdown.is_empty())
}
