use crate::file_handlers::CompleteParams;
use crate::workspace::{CompletionCandidate, CompletionsResult};
use biome_db::Source;
use biome_js_semantic::{Scope, SemanticModel, semantic_model_from_source};
use biome_js_syntax::JsSyntaxKind::*;
use biome_js_syntax::{
    AnyJsClass, AnyJsExpression, AnyJsModuleItem, AnyJsRoot, JsDirectiveList, JsFunctionBody,
    JsIdentifierAssignment, JsParameters, JsReturnStatement, JsSwitchStatement, JsSyntaxToken, T,
    unescape_js_identifier,
};
use biome_languages::LanguageDb;
use biome_parser::db::{AnalyzedSource, SourceExt};
use biome_parser::diagnostic::ParseDiagnostic;
use biome_rowan::{AstNode, AstNodeList, AstSeparatedList, TextRange, TextSize};
use rustc_hash::FxHashSet;
use tracing::debug;

#[tracing::instrument(level = "debug", skip_all, fields(offset = ?params.offset))]
pub(crate) fn complete(params: CompleteParams) -> Option<CompletionsResult> {
    // The Workspace requests completion only for whole documents, not for the
    // snippets embedded in them.
    let AnalyzedSource::Source(source) = params.parsed_source else {
        return None;
    };
    let db = &params.workspace_db;
    let position = CompletionPosition::new(db, source, u32::from(params.offset));
    completions_at(db, position).clone()
}

/// A cursor position in a JavaScript or TypeScript source.
#[salsa::interned]
#[derive(Debug)]
struct CompletionPosition {
    #[returns(copy)]
    source: Source,
    /// The byte offset of the cursor in the text of the source.
    #[returns(copy)]
    offset: u32,
}

/// Returns the completions at `position`, or `None` when the cursor isn't in
/// a position that completes. The result is computed once for each parse of
/// the source.
// An editor requests a new position on almost every keystroke, so only the
// results of the most recent positions are kept.
#[salsa::tracked(lru = 200)]
fn completions_at(
    db: &dyn LanguageDb,
    position: CompletionPosition<'_>,
) -> Option<CompletionsResult> {
    debug!("Computing the completions");
    let source = position.source(db);
    let offset = TextSize::from(position.offset(db));
    let model = semantic_model_from_source(db, source);
    let parse = source.parsed(db);
    let diagnostics = parse.diagnostics();
    let root: AnyJsRoot = parse.tree();

    let (range, referents) = match CursorPosition::new(&root, offset)? {
        CursorPosition::Name(name) => {
            let parent = name.parent()?;
            // The node that holds the name. In `typeof col.dark`, the `typeof`
            // type holds the qualified name `col.dark`, which holds `col`.
            let holder = parent
                .ancestors()
                .skip(1)
                .find(|node| node.kind() != TS_QUALIFIED_NAME)?;
            let referents = match (parent.kind(), holder.kind()) {
                // `col<|>` used as an expression, in the shorthand property
                // `{ col<|> }`, or after `typeof` in a type, as in
                // `typeof col<|>` and `typeof col<|>.dark`.
                (
                    JS_REFERENCE_IDENTIFIER,
                    JS_IDENTIFIER_EXPRESSION | JS_SHORTHAND_PROPERTY_OBJECT_MEMBER | TS_TYPEOF_TYPE,
                )
                | (
                    // `col<|> = 1`, `col<|> += 1`, `[col<|>] = list`: the
                    // target of an assignment.
                    JS_IDENTIFIER_ASSIGNMENT
                    // `<Pal<|>`, `</Pal<|>>` and `<Pal<|>.Swatch />`: a
                    // component, which is a value. The grammar uses a JSX
                    // reference only in these tag names. A lowercase name
                    // such as `div` names an intrinsic element, which isn't a
                    // reference.
                    | JSX_REFERENCE_IDENTIFIER,
                    _,
                ) => Referents::Values(model.scope(&parent)),
                // `export { pai<|> }`, `export { pai<|> as paint }`
                (
                    JS_REFERENCE_IDENTIFIER,
                    JS_EXPORT_NAMED_SHORTHAND_SPECIFIER | JS_EXPORT_NAMED_SPECIFIER,
                ) => Referents::ValuesAndTypes(model.scope(&parent)),
                // `col<|> is Theme`, `asserts col<|>`: the subject of a type
                // predicate, which is the return type of a function. The
                // parameters of the function are next to its return type.
                (JS_REFERENCE_IDENTIFIER, TS_PREDICATE_RETURN_TYPE | TS_ASSERTS_RETURN_TYPE) => {
                    Referents::Parameters(
                        holder
                            .ancestors()
                            .find_map(|node| node.children().find_map(JsParameters::cast))?,
                    )
                }
                // `let theme: Pal<|>`, `Array<Pal<|>>`, `T extends Pal<|>`,
                // `A | Pal<|>`, `implements Pal<|>` and `Pal<|>.Swatch`: a
                // type, or a namespace that holds one.
                (JS_REFERENCE_IDENTIFIER, TS_REFERENCE_TYPE) => {
                    Referents::Types(model.scope(&parent))
                }
                _ => return None,
            };
            (name.text_trimmed_range(), referents)
        }
        CursorPosition::Gap(previous) => (
            TextRange::empty(offset),
            referents_after(model, diagnostics, previous.as_ref(), offset)?,
        ),
        // The keyword is replaced like a name, where a name can start in its
        // place.
        CursorPosition::Keyword(keyword) => {
            if keyword.kind() == T![return]
                && keyword
                    .parent()
                    .and_then(JsReturnStatement::cast)
                    .is_some_and(|statement| statement.argument().is_some())
            {
                return None;
            }
            let range = keyword.text_trimmed_range();
            let referents = referents_after(
                model,
                diagnostics,
                keyword.prev_token().as_ref(),
                range.start(),
            )?;
            (range, referents)
        }
    };

    let tokens: Vec<_> = match referents {
        Referents::Values(scope) => {
            // A type declaration doesn't hide a value of the same name further out.
            let declared = scope
                .ancestors()
                // The switch scope spans the entire statement, but its bindings
                // aren't visible while evaluating the discriminant.
                .filter(|scope| {
                    scope.is_global_scope()
                        || scope.syntax_kind() != JS_SWITCH_STATEMENT
                        || JsSwitchStatement::unwrap_cast(scope.syntax())
                            .l_curly_token()
                            .is_ok_and(|brace| brace.text_trimmed_range().start() < offset)
                })
                .flat_map(|scope| scope.bindings())
                .filter(|binding| binding.declaration_kind().declares_value())
                .filter_map(|binding| binding.tree().name_token().ok());
            // An unresolved assignment can create a global only in a non-strict
            // script. The name being written at the cursor isn't a candidate.
            let assigned = root
                .as_js_script()
                .filter(|script| !has_use_strict_directive(&script.directives()))
                .into_iter()
                .flat_map(|_| model.all_unresolved_references())
                .filter_map(|reference| {
                    let assignment = JsIdentifierAssignment::cast(reference.syntax())?;
                    if is_in_strict_function_or_class(&assignment) {
                        return None;
                    }
                    assignment.name_token().ok()
                })
                .filter(|name| name.text_trimmed_range() != range);
            declared.chain(assigned).collect()
        }
        // A module exports only what it declares, so a name that the file
        // assigns without declaring it isn't a candidate.
        Referents::ValuesAndTypes(scope) => scope
            .ancestors()
            .flat_map(|scope| scope.bindings())
            .filter_map(|binding| binding.tree().name_token().ok())
            .collect(),
        // A type parameter shadows a type of the same name declared further
        // out, because the innermost declaration of a name is the one kept. A
        // declaration of a value, such as a `const`, doesn't hide a type.
        Referents::Types(scope) => scope
            .ancestors()
            .flat_map(|scope| scope.bindings())
            .filter(|binding| {
                let kind = binding.declaration_kind();
                kind.declares_type() || kind.declares_namespace()
            })
            .filter_map(|binding| binding.tree().name_token().ok())
            .collect(),
        // A type predicate can't refer to a rest parameter, or to a parameter
        // that destructures its argument.
        Referents::Parameters(parameters) => parameters
            .items()
            .iter()
            .filter_map(|parameter| {
                parameter
                    .ok()?
                    .as_any_js_formal_parameter()?
                    .as_js_formal_parameter()?
                    .binding()
                    .ok()?
                    .as_any_js_binding()?
                    .as_js_identifier_binding()?
                    .name_token()
                    .ok()
            })
            .collect(),
    };

    let names: FxHashSet<_> = tokens
        .into_iter()
        .map(|name| unescape_js_identifier(name.text_trimmed()).into_owned())
        .collect();
    let candidates = names
        .into_iter()
        .map(|name| CompletionCandidate { name })
        .collect();

    Some(CompletionsResult { range, candidates })
}

/// The declarations that a name written at the cursor can refer to.
enum Referents {
    /// The values visible in a scope, for a name in an expression.
    Values(Scope),
    /// The values and types visible in a scope, for a name in an export
    /// specifier.
    ValuesAndTypes(Scope),
    /// The parameters of a function, for the subject of a type predicate.
    Parameters(JsParameters),
    /// The types visible in a scope, and the namespaces that hold types, for a
    /// name in a type.
    Types(Scope),
}

enum CursorPosition {
    /// The cursor is inside an identifier, including a JSX one such as the tag
    /// name in `<Palette`, or right before or after it.
    Name(JsSyntaxToken),
    /// The cursor is inside a keyword or right after it. The keyword can be
    /// the start of a name, such as `in` for `index`.
    Keyword(JsSyntaxToken),
    /// The cursor is between tokens, after the given token, or before the
    /// first token of the document.
    Gap(Option<JsSyntaxToken>),
}

impl CursorPosition {
    /// Returns `None` when the cursor is outside the document, inside a token
    /// that is neither an identifier nor a keyword, such as a string, or inside
    /// a comment. Also returns `None` when the cursor is right before a keyword
    /// or touches a literal, because a name written there would join it into
    /// a different word.
    fn new(root: &AnyJsRoot, offset: TextSize) -> Option<Self> {
        if offset > root.syntax().text_range_with_trivia().end() {
            return None;
        }
        let tokens = root.syntax().token_at_offset(offset);
        if let Some(name) = tokens.clone().find(|token| {
            matches!(token.kind(), IDENT | JSX_IDENT)
                && token.text_trimmed_range().contains_inclusive(offset)
        }) {
            return Some(Self::Name(name));
        }
        if let Some(keyword) = tokens.clone().find(|token| {
            let text = token.text_trimmed_range();
            token.kind().is_keyword() && text.start() < offset && offset <= text.end()
        }) {
            return Some(Self::Keyword(keyword));
        }

        let mut previous = None;
        for token in tokens {
            let text = token.text_trimmed_range();
            if text.start() < offset && offset < text.end() {
                return None;
            }
            if is_in_comment(&token, offset) {
                return None;
            }
            let kind = token.kind();
            if (kind.is_keyword() || kind.is_literal())
                && (text.start() == offset || text.end() == offset)
            {
                return None;
            }
            if kind != EOF && text.end() <= offset {
                previous = Some(token);
            } else if previous.is_none() {
                previous = token.prev_token();
            }
        }
        Some(Self::Gap(previous))
    }
}

fn is_in_comment(token: &JsSyntaxToken, offset: TextSize) -> bool {
    token
        .leading_trivia()
        .pieces()
        .chain(token.trailing_trivia().pieces())
        .filter(|piece| piece.is_comments())
        .any(|comment| {
            let range = comment.text_range();
            if offset <= range.start() || offset > range.end() {
                return false;
            }
            // The lexer gives a block comment without line breaks the same
            // trivia kind as a line comment. Only a closed block comment
            // allows inserting code immediately after it.
            offset < range.end()
                || !comment
                    .text()
                    .strip_prefix("/*")
                    .is_some_and(|body| body.ends_with("*/"))
        })
}

fn is_in_strict_function_or_class(assignment: &JsIdentifierAssignment) -> bool {
    assignment.syntax().ancestors().skip(1).any(|node| {
        AnyJsClass::can_cast(node.kind())
            || JsFunctionBody::cast_ref(&node)
                .is_some_and(|body| has_use_strict_directive(&body.directives()))
    })
}

fn has_use_strict_directive(directives: &JsDirectiveList) -> bool {
    directives.iter().any(|directive| {
        directive
            .inner_string_text()
            .is_ok_and(|text| text == "use strict")
    })
}

/// Returns the declarations that a name written at `offset`, in a gap right
/// after the token `previous`, can refer to, or `None` when no name that
/// refers to a declaration can be written there. `previous` is `None` at the
/// start of the document. `diagnostics` are the errors of the parse that
/// `previous` belongs to.
fn referents_after(
    model: &SemanticModel,
    diagnostics: &[ParseDiagnostic],
    previous: Option<&JsSyntaxToken>,
    offset: TextSize,
) -> Option<Referents> {
    // `<|>` at the start of the document, where a statement can start.
    let Some(previous) = previous else {
        return Some(Referents::Values(model.global_scope()));
    };
    // In incomplete code the parser still builds the node that holds the
    // missing expression or type and leaves its slot empty, with `previous` as
    // a child of that node. In `const a = `, `previous` is `=` and its parent
    // is the initializer clause. Each arm pairs a node with a token after
    // which its grammar places an expression, a statement, which can start
    // with an expression, or a type. The node matters because the same token
    // can lead to something else, such as a type after the `=` of `type A = `
    // or a parameter after the `,` of `function f(a, `.
    let parent = previous.parent()?;
    match (parent.kind(), previous.kind()) {
        // `a + <|>`, `a && <|>`, `a = <|>`, `a in <|>`, `a instanceof <|>`,
        // `!<|>`, `await <|>`, `...<|>`, `++<|>`, `new <|>`, `yield <|>` and
        // `class A extends <|>`. An operand follows each token of these nodes.
        (
            JS_BINARY_EXPRESSION
            | JS_LOGICAL_EXPRESSION
            | JS_ASSIGNMENT_EXPRESSION
            | JS_IN_EXPRESSION
            | JS_INSTANCEOF_EXPRESSION
            | JS_UNARY_EXPRESSION
            | JS_AWAIT_EXPRESSION
            | JS_SPREAD
            | JS_PRE_UPDATE_EXPRESSION
            | JS_NEW_EXPRESSION
            | JS_YIELD_EXPRESSION
            | JS_EXTENDS_CLAUSE,
            _,
        )
        // `const a = <|>`
        | (JS_INITIALIZER_CLAUSE, T![=])
        // `return <|>`, `throw <|>`, `case <|>`
        | (JS_RETURN_STATEMENT, T![return])
        | (JS_THROW_STATEMENT, T![throw])
        | (JS_CASE_CLAUSE, T![case])
        // `() => <|>`
        | (JS_ARROW_FUNCTION_EXPRESSION, T![=>])
        // `{ key: <|> }`, and `label: <|>`, `case a: <|>` and `default: <|>`,
        // where a statement can start.
        | (
            JS_PROPERTY_OBJECT_MEMBER | JS_LABELED_STATEMENT | JS_CASE_CLAUSE | JS_DEFAULT_CLAUSE,
            T![:],
        )
        // `test ? <|>`, `test ? a : <|>`
        | (JS_CONDITIONAL_EXPRESSION, T![?] | T![:])
        // `for (x of <|>`, `for (x in <|>`
        | (JS_FOR_OF_STATEMENT, T![of])
        | (JS_FOR_IN_STATEMENT, T![in])
        // `for (a; <|>`, `for (a; b; <|>`
        | (JS_FOR_STATEMENT, T![;])
        // `${<|>}`
        | (JS_TEMPLATE_ELEMENT, DOLLAR_CURLY)
        // `<div {...<|>} />`, `<div>{...<|>}</div>`
        | (JSX_SPREAD_ATTRIBUTE | JSX_SPREAD_CHILD, T![...])
        | (
            // `<div>{<|>}</div>`, `<div title={<|>} />`
            JSX_EXPRESSION_CHILD
            | JSX_EXPRESSION_ATTRIBUTE_VALUE
            // `const a = { <|> }`, where a shorthand property can start.
            | JS_OBJECT_EXPRESSION
            // `if (a) {<|>`, `function f() {<|>`, where a statement can start.
            | JS_BLOCK_STATEMENT
            | JS_FUNCTION_BODY,
            T!['{'],
        )
        | (
            // `call(<|>`, `(<|>`
            JS_CALL_ARGUMENTS
            | JS_PARENTHESIZED_EXPRESSION
            // `if (<|>`, `while (<|>`, `switch (<|>`, `do {} while (<|>`
            | JS_IF_STATEMENT
            | JS_WHILE_STATEMENT
            | JS_SWITCH_STATEMENT
            | JS_DO_WHILE_STATEMENT,
            T!['('],
        )
        // `[<|>`, `list[<|>`
        | (JS_ARRAY_EXPRESSION | JS_COMPUTED_MEMBER_EXPRESSION, T!['['])
        // `call(a, <|>`, `[a, <|>`, `{ a, <|> }` and `a, <|>`. In a list, the
        // comma is a child of the list.
        | (
            JS_CALL_ARGUMENT_LIST
            | JS_ARRAY_ELEMENT_LIST
            | JS_OBJECT_MEMBER_LIST
            | JS_SEQUENCE_EXPRESSION,
            T![,],
        )
        // `if (a) <|>`, `while (a) <|>`, `for (;;) <|>`, `else <|>` and
        // `do <|>`, where a statement can start.
        | (
            JS_IF_STATEMENT
            | JS_WHILE_STATEMENT
            | JS_FOR_STATEMENT
            | JS_FOR_OF_STATEMENT
            | JS_FOR_IN_STATEMENT,
            T![')'],
        )
        | (JS_ELSE_CLAUSE, T![else])
        | (JS_DO_WHILE_STATEMENT, T![do]) => Some(Referents::Values(model.scope(&parent))),

        // `let a: <|>`, `function f(): <|>`, `type A = <|>`, `<T = <|>>`,
        // `Array<<|>`, `Map<A, <|>`, `implements A, <|>`, `<T extends <|>>`,
        // `interface A extends <|>`, `implements <|>`, `A | <|>` and `A & <|>`,
        // where a type can start.
        (TS_TYPE_ANNOTATION | TS_RETURN_TYPE_ANNOTATION, T![:])
        | (TS_TYPE_ALIAS_DECLARATION | TS_DEFAULT_TYPE_CLAUSE, T![=])
        | (TS_TYPE_ARGUMENTS, T![<])
        | (TS_TYPE_ARGUMENT_LIST | TS_TYPE_LIST, T![,])
        | (TS_TYPE_CONSTRAINT_CLAUSE | TS_EXTENDS_CLAUSE, T![extends])
        | (TS_IMPLEMENTS_CLAUSE, T![implements])
        | (TS_UNION_TYPE_VARIANT_LIST, T![|])
        | (TS_INTERSECTION_TYPE_ELEMENT_LIST, T![&]) => Some(Referents::Types(model.scope(&parent))),

        // Without an expression the parser recovers `export default` as a
        // bogus statement, not a default export clause.
        (JS_BOGUS_STATEMENT | JS_EXPORT_DEFAULT_EXPRESSION_CLAUSE, T![default])
            if previous.prev_token().is_some_and(|token| token.kind() == T![export]) =>
        {
            Some(Referents::Values(model.scope(&parent)))
        }

        // `a;<|>`, `if (a) {}<|>`, `a\n<|>`: a statement can start after a
        // complete statement.
        //
        // The scope is the one of the list holding the statement. In
        // `function f(a) {}<|>`, the scope of the function would offer `a`.
        _ => {
            // Only a node that ends where `previous` ends can be a statement
            // that `previous` completes.
            let end = previous.text_trimmed_range().end();
            let statement = parent
                .ancestors()
                .take_while(|node| node.text_trimmed_range().end() == end)
                .filter(|node| AnyJsModuleItem::can_cast(node.kind()))
                .last()?;
            let is_on_a_later_line = previous.trivia_after().any(|piece| {
                (piece.is_newline() || piece.kind().is_multiline_comment())
                    && piece.text_range().end() <= offset
            });
            let brace_ends_statement = previous.kind() == T!['}']
                && !parent
                    .ancestors()
                    .take_while(|node| node != &statement)
                    .any(|node| AnyJsExpression::can_cast(node.kind()));
            // Automatic semicolon insertion lets a name start a new
            // statement in `a\n<|>` but not in `a <|>`. A closing brace can
            // end a statement on its own, but not when it ends an expression
            // such as the object literal in `const a = {} <|>`.
            if previous.kind() != T![;] && !brace_ends_statement && !is_on_a_later_line {
                return None;
            }
            // A statement that misses a part its grammar requires continues
            // after `previous`, even when it ends there. The parser reports the
            // missing part between `previous` and the next token, such as the
            // name in `const\n<|>` or the body in `class A extends B\n<|>`.
            let next_start = previous
                .next_token()
                .map_or(offset, |next| next.text_trimmed_range().start());
            let is_incomplete = diagnostics.iter().any(|diagnostic| {
                diagnostic.is_error()
                    && diagnostic
                        .span()
                        .is_some_and(|span| end <= span.start() && span.start() <= next_start)
            });
            if is_incomplete {
                return None;
            }
            Some(Referents::Values(model.scope(&statement.parent()?)))
        }
    }
}
