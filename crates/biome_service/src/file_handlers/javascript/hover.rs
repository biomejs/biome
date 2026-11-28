use crate::file_handlers::ResolveHoverParams;
use crate::workspace::HoverResult;
use biome_db::Source;
use biome_js_semantic::semantic_model_from_source;
use biome_js_syntax::JsSyntaxKind::*;
use biome_js_syntax::{
    AnyJsIdentifierReference, AnyJsRoot, JsForVariableDeclaration, JsFormalParameter,
    JsRestParameter, JsVariableDeclaration, JsVariableDeclarator,
};
use biome_languages::LanguageDb;
use biome_parser::db::{AnalyzedSource, SourceExt};
use biome_rowan::{AstNode, TextSize};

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
    let declaration = binding.parent()?;
    let signature = match declaration.kind() {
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
            let annotation = declarator
                .variable_annotation()
                .map(|annotation| annotation.syntax().text_trimmed().to_string())
                .unwrap_or_default();
            format!(
                "{} {}{annotation}",
                kind.text_trimmed(),
                binding.text_trimmed()
            )
        }
        // `function paint(color)`: the function as written before its body.
        JS_FUNCTION_DECLARATION
        | JS_FUNCTION_EXPORT_DEFAULT_DECLARATION
        | JS_FUNCTION_EXPRESSION
        | TS_DECLARE_FUNCTION_DECLARATION => {
            let start = declaration.text_trimmed_range().start();
            // A function declared without a body ends with its last node,
            // which leaves out the semicolon after it.
            let end = match declaration
                .children()
                .find(|child| child.kind() == JS_FUNCTION_BODY)
            {
                Some(body) => body.text_trimmed_range().start(),
                None => declaration.children().last()?.text_trimmed_range().end(),
            };
            let text = declaration.text_trimmed().to_string();
            text[..usize::from(end - start)].trim_end().to_string()
        }
        // `(parameter) size?: number`, without the default value.
        JS_FORMAL_PARAMETER => {
            let parameter = JsFormalParameter::cast(declaration)?;
            let optional = if parameter.question_mark_token().is_some() {
                "?"
            } else {
                ""
            };
            let annotation = parameter
                .type_annotation()
                .map(|annotation| annotation.syntax().text_trimmed().to_string())
                .unwrap_or_default();
            format!(
                "(parameter) {}{optional}{annotation}",
                binding.text_trimmed()
            )
        }
        // `(parameter) ...rest: string[]`
        JS_REST_PARAMETER => {
            let annotation = JsRestParameter::cast(declaration)?
                .type_annotation()
                .map(|annotation| annotation.syntax().text_trimmed().to_string())
                .unwrap_or_default();
            format!("(parameter) ...{}{annotation}", binding.text_trimmed())
        }
        // `color => color`, where the only parameter has no parentheses.
        JS_ARROW_FUNCTION_EXPRESSION => format!("(parameter) {}", binding.text_trimmed()),
        _ => return None,
    };

    Some(HoverResult {
        range: name.text_trimmed_range(),
        signature,
    })
}
