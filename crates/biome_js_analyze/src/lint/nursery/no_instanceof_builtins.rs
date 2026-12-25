use crate::{
    JsRuleAction,
    ast_utils::{
        keyword_directly_before, replace_with_preceding_semicolon, starts_unterminated_statement,
    },
    services::{embedded::EmbeddedService, semantic::Semantic},
};
use biome_analyze::{
    FixKind, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_factory::make;
use biome_js_syntax::{
    AnyJsCallArgument, AnyJsExpression, JsExpressionStatement, JsFunctionBody,
    JsInstanceofExpression, OperatorPrecedence, T, unescape_js_identifier,
};
use biome_languages::JsFileSource;
use biome_rowan::{AstNode, BatchMutationExt, TokenText, TriviaPieceKind};
use biome_rule_options::no_instanceof_builtins::{
    InstanceofBuiltinsStrategy, NoInstanceofBuiltinsOptions,
};

// TODO(v3): Consider combining this rule with useIsArray so only one rule reports arrays.
declare_lint_rule! {
    /// Disallow unreliable `instanceof` checks against built-in constructors.
    ///
    /// A primitive value like `"hello"` fails an `instanceof String` check.
    /// Objects from a different window or iframe can also fail an `instanceof`
    /// check because each window has its own constructors.
    ///
    /// By default, the rule checks `String`, `Number`, `Boolean`, `BigInt`, `Symbol`, and `Function`.
    /// It skips local variables and leaves `Array` to [`useIsArray`](https://biomejs.dev/linter/rules/use-is-array/).
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// const isText = value instanceof String;
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// const isCallback = callback instanceof globalThis.Function;
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js
    /// const isText = typeof value === "string";
    /// const isCallback = typeof callback === "function";
    /// const isDate = value instanceof Date;
    /// ```
    ///
    /// ## Options
    ///
    /// ### `strategy`
    ///
    /// Type: `"loose" | "strict"`
    ///
    /// Default: `"loose"`
    ///
    /// The `"loose"` strategy checks primitive wrappers and `Function`.
    /// The `"strict"` strategy also checks built-in errors, collections, typed arrays,
    /// buffers, `DataView`, `Date`, `FinalizationRegistry`, `Object`, `Promise`, `Proxy`, `RegExp`, and `WeakRef`.
    ///
    /// ```json,options
    /// { "options": { "strategy": "strict" } }
    /// ```
    ///
    /// #### Invalid
    ///
    /// ```js,use_options,expect_diagnostic
    /// value instanceof Map;
    /// ```
    ///
    /// #### Valid
    ///
    /// ```js,use_options
    /// value instanceof MyClass;
    /// ```
    ///
    /// ### `include`
    ///
    /// Type: `string[]`
    ///
    /// Default: `[]`
    ///
    /// Check additional global constructors. Listing `Array` has no effect.
    ///
    /// ```json,options
    /// { "options": { "include": ["HTMLElement"] } }
    /// ```
    ///
    /// #### Invalid
    ///
    /// ```js,use_options,expect_diagnostic
    /// element instanceof HTMLElement;
    /// ```
    ///
    /// #### Valid
    ///
    /// ```js,use_options
    /// element instanceof SVGElement;
    /// ```
    ///
    /// ### `exclude`
    ///
    /// Type: `string[]`
    ///
    /// Default: `[]`
    ///
    /// Skip these constructors even if another option includes them.
    ///
    /// ```json,options
    /// { "options": { "exclude": ["String"] } }
    /// ```
    ///
    /// #### Valid
    ///
    /// ```js,use_options
    /// value instanceof String;
    /// ```
    ///
    /// ### `useErrorIsError`
    ///
    /// Type: `boolean`
    ///
    /// Default: `false`
    ///
    /// Report `instanceof Error` in either strategy and offer a fix using `Error.isError()`.
    /// Enable this option only if your runtime supports the method.
    ///
    /// ```json,options
    /// { "options": { "useErrorIsError": true } }
    /// ```
    ///
    /// #### Invalid
    ///
    /// ```js,use_options,expect_diagnostic
    /// value instanceof Error;
    /// ```
    ///
    /// #### Valid
    ///
    /// ```js,use_options
    /// Error.isError(value);
    /// ```
    ///
    /// ## See Also
    ///
    /// - [`useIsArray`](https://biomejs.dev/linter/rules/use-is-array/) checks `instanceof Array`.
    pub NoInstanceofBuiltins {
        version: "next",
        name: "noInstanceofBuiltins",
        language: "js",
        sources: &[RuleSource::EslintUnicorn("no-instanceof-builtins").inspired()],
        recommended: false,
        severity: Severity::Warning,
        fix_kind: FixKind::Unsafe,
    }
}

impl Rule for NoInstanceofBuiltins {
    type Query = Semantic<JsInstanceofExpression>;
    type State = RuleState;
    type Signals = Option<Self::State>;
    type Options = NoInstanceofBuiltinsOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let constructor = ctx.query().right().ok()?.omit_parentheses();
        let (reference, name) = match &constructor {
            AnyJsExpression::JsIdentifierExpression(id) => {
                let reference = id.name().ok()?;
                let name = reference.name().ok()?;
                (reference, name)
            }
            AnyJsExpression::JsStaticMemberExpression(member) if !member.is_optional() => {
                let object = member
                    .object()
                    .ok()?
                    .omit_parentheses()
                    .as_js_reference_identifier()?;
                if !matches!(
                    unescape_js_identifier(object.name().ok()?.text()).as_ref(),
                    "globalThis" | "window" | "self" | "global"
                ) {
                    return None;
                }
                let name = member
                    .member()
                    .ok()?
                    .as_js_name()?
                    .value_token()
                    .ok()?
                    .token_text_trimmed();
                (object, name)
            }
            _ => return None,
        };

        let options = ctx.options();
        let decoded = unescape_js_identifier(name.text());
        if decoded == "Array"
            || options
                .exclude
                .as_ref()
                .is_some_and(|names| names.contains(decoded.as_ref()))
        {
            return None;
        }

        let constructor = match decoded.as_ref() {
            "BigInt" => Constructor::BigInt,
            "Boolean" => Constructor::Boolean,
            "Function" => Constructor::Function,
            "Number" => Constructor::Number,
            "String" => Constructor::String,
            "Symbol" => Constructor::Symbol,
            "Error" if options.use_error_is_error() => Constructor::Error(constructor),
            name if (options.strategy() == InstanceofBuiltinsStrategy::Strict
                && STRICT_CONSTRUCTORS.binary_search(&name).is_ok())
                || options
                    .include
                    .as_ref()
                    .is_some_and(|names| names.contains(name)) =>
            {
                Constructor::Other
            }
            _ => return None,
        };

        if ctx.model().binding(&reference).is_some() {
            return None;
        }
        let source = ctx.source_type::<JsFileSource>();
        if source.is_embedded()
            && !source.is_embedded_source()
            && let Some(embedded) = ctx.get_service::<EmbeddedService>()
            && embedded
                .contains_binding_text(&unescape_js_identifier(reference.name().ok()?.text()))
        {
            return None;
        }
        Some(RuleState { name, constructor })
    }

    fn diagnostic(ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        let node = ctx.query();
        let diagnostic = RuleDiagnostic::new(
            rule_category!(),
            node.instanceof_token()
                .ok()?
                .text_trimmed_range()
                .cover(node.right().ok()?.range()),
            markup! { "This "<Emphasis>"instanceof"</Emphasis>" check against "<Emphasis>{state.name.text()}</Emphasis>" can give misleading results." },
        );
        let typeof_value = state.constructor.typeof_value();
        let diagnostic = diagnostic.note(match typeof_value {
            None | Some("function") => markup! {
                "Each window has its own constructors, so this check can fail for values from another window."
            },
            Some(_) => markup! { "Primitive values always fail this check." },
        });
        Some(if let Some(kind) = typeof_value {
            diagnostic.note(markup! {
                "Use "<Emphasis>"typeof"</Emphasis>" to check whether the type is "<Emphasis>{kind}</Emphasis>"."
            })
        } else if matches!(state.constructor, Constructor::Error(_)) {
            diagnostic.note(markup! {
                "Use "<Emphasis>"Error.isError()"</Emphasis>" to check for an error."
            })
        } else {
            diagnostic.note(markup! {
                "Check for the specific properties or methods you need."
            })
        })
    }

    fn action(ctx: &RuleContext<Self>, state: &Self::State) -> Option<JsRuleAction> {
        if matches!(state.constructor, Constructor::Other) {
            return None;
        }
        let node = ctx.query();
        let left = node.left().ok()?;
        let right = node.right().ok()?;
        let operator = node.instanceof_token().ok()?;
        if left.syntax().has_trailing_comments()
            || operator.has_leading_comments()
            || operator.has_trailing_comments()
            || right.syntax().has_leading_comments()
            || right.syntax().has_inner_comments()
        {
            return None;
        }

        let original = AnyJsExpression::from(node.clone());
        let left = left.trim_comments_and_trivia()?;
        let expression = if let Constructor::Error(constructor) = &state.constructor {
            let callee = make::js_static_member_expression(
                constructor.clone().trim_comments_and_trivia()?,
                make::token(T![.]),
                make::js_name(make::ident("isError")).into(),
            );
            let arguments = make::js_call_arguments(
                make::token(T!['(']),
                make::js_call_argument_list([AnyJsCallArgument::AnyJsExpression(left)], []),
                make::token(T![')']),
            );
            make::js_call_expression(callee.into(), arguments)
                .build()
                .into()
        } else {
            typeof_check(ctx, left, state.constructor.typeof_value()?)?
        };

        let mut mutation = ctx.root().begin();
        if expression.syntax().first_token()?.kind() == T!['(']
            && starts_unterminated_statement(&original)
        {
            let statement = node
                .syntax()
                .ancestors()
                .skip(1)
                .find_map(JsExpressionStatement::cast)?;
            replace_with_preceding_semicolon(&mut mutation, &statement, &original, expression)?;
        } else {
            if let Some(keyword) = keyword_directly_before(&original) {
                mutation.replace_token_discard_trivia(
                    keyword.clone(),
                    keyword.with_trailing_trivia([(TriviaPieceKind::Whitespace, " ")]),
                );
            }
            mutation.replace_node(original, expression);
        }
        Some(JsRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            ctx.metadata().applicability(),
            if matches!(state.constructor, Constructor::Error(_)) {
                markup! { "Use "<Emphasis>"Error.isError()"</Emphasis>" instead." }
            } else {
                markup! { "Use "<Emphasis>"typeof"</Emphasis>" instead." }
            },
            mutation,
        ))
    }
}

pub struct RuleState {
    name: TokenText,
    constructor: Constructor,
}

enum Constructor {
    BigInt,
    Boolean,
    Function,
    Number,
    String,
    Symbol,
    Error(AnyJsExpression),
    Other,
}

impl Constructor {
    fn typeof_value(&self) -> Option<&'static str> {
        match self {
            Self::BigInt => Some("bigint"),
            Self::Boolean => Some("boolean"),
            Self::Function => Some("function"),
            Self::Number => Some("number"),
            Self::String => Some("string"),
            Self::Symbol => Some("symbol"),
            Self::Error(_) | Self::Other => None,
        }
    }
}

fn typeof_check(
    ctx: &RuleContext<NoInstanceofBuiltins>,
    left: AnyJsExpression,
    kind: &str,
) -> Option<AnyJsExpression> {
    let source = ctx.source_type::<JsFileSource>();
    let in_template = source.as_embedding_kind().is_vue() && !source.is_embedded_source();
    let node = ctx.query();
    let group_comparison = match node.parent::<AnyJsExpression>() {
        Some(AnyJsExpression::JsBinaryExpression(binary)) => {
            let precedence = binary.operator().ok()?.precedence();
            precedence > OperatorPrecedence::Equality
                || (precedence == OperatorPrecedence::Equality
                    && binary.right().ok()?.syntax() == node.syntax())
        }
        Some(
            AnyJsExpression::JsInstanceofExpression(_)
            | AnyJsExpression::JsInExpression(_)
            | AnyJsExpression::TsAsExpression(_)
            | AnyJsExpression::TsSatisfiesExpression(_),
        ) => true,
        _ => false,
    };
    let group_operand = left.precedence().ok()? < OperatorPrecedence::Unary;
    if in_template
        && (group_operand || group_comparison)
        && (source.is_vue_event_handler()
            || node
                .syntax()
                .ancestors()
                .skip(1)
                .any(|ancestor| JsFunctionBody::can_cast(ancestor.kind())))
    {
        return None;
    }
    let left = if group_operand {
        make::parenthesized(left).into()
    } else {
        left
    };
    let literal = if in_template {
        // A backtick cannot close either kind of quoted directive value.
        make::js_template_expression(
            make::token(T!['`']),
            make::js_template_element_list([make::js_template_chunk_element(
                make::js_template_chunk(kind),
            )
            .into()]),
            make::token(T!['`']),
        )
        .build()
        .into()
    } else {
        let token = if ctx.preferred_quote().is_double() {
            make::js_string_literal(kind)
        } else {
            make::js_string_literal_single_quotes(kind)
        };
        AnyJsExpression::AnyJsLiteralExpression(make::js_string_literal_expression(token).into())
    };
    let check = make::js_binary_expression(
        make::js_unary_expression(make::token_with_trailing_space(T![typeof]), left).into(),
        make::token_decorated_with_space(T![===]),
        literal,
    );

    if group_comparison {
        return Some(make::parenthesized(check).into());
    }
    Some(check.into())
}

const STRICT_CONSTRUCTORS: &[&str] = &[
    "AggregateError",
    "ArrayBuffer",
    "BigInt64Array",
    "BigUint64Array",
    "DataView",
    "Date",
    "Error",
    "EvalError",
    "FinalizationRegistry",
    "Float16Array",
    "Float32Array",
    "Float64Array",
    "Int16Array",
    "Int32Array",
    "Int8Array",
    "Map",
    "Object",
    "Promise",
    "Proxy",
    "RangeError",
    "ReferenceError",
    "RegExp",
    "Set",
    "SharedArrayBuffer",
    "SuppressedError",
    "SyntaxError",
    "TypeError",
    "URIError",
    "Uint16Array",
    "Uint32Array",
    "Uint8Array",
    "Uint8ClampedArray",
    "WeakMap",
    "WeakRef",
    "WeakSet",
];

#[test]
fn strict_constructors_are_sorted() {
    for pair in STRICT_CONSTRUCTORS.windows(2) {
        assert!(pair[0] < pair[1], "{pair:?} is out of order");
    }
}
