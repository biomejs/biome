use crate::{
    JsRuleAction, ast_utils::keyword_directly_before, services::typed::Typed,
    utils::same_reference::string_value,
};
use biome_analyze::{
    FixKind, Rule, RuleDiagnostic, RuleDomain, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_factory::make;
use biome_js_semantic::SemanticModel;
use biome_js_syntax::{
    AnyJsCallArgument, AnyJsExpression, AnyJsLiteralExpression, AnyJsMemberExpression,
    AnyJsNamedImportSpecifier, AnyJsObjectMember, JsCallExpression, JsImport,
    JsParenthesizedExpression, JsStaticMemberExpression, T, binding_ext::AnyJsBindingDeclaration,
    inner_string_text, static_value::StaticValue,
};
use biome_rowan::{AstNode, AstSeparatedList, BatchMutationExt, Text, TextRange};
use biome_rule_options::use_uint8_array_base64::UseUint8ArrayBase64Options;
use enumflags2::{BitFlags, bitflags};

declare_lint_rule! {
    /// Prefer the built-in `Uint8Array` methods for Base64 encoding and decoding.
    ///
    /// `atob()` and `btoa()` treat each character as a byte, which can cause errors with Unicode text.
    /// `Uint8Array.fromBase64()` and `bytes.toBase64()` work directly with bytes and don't require the Node.js `Buffer` API.
    /// For UTF-8 text, use `TextEncoder` before encoding and `TextDecoder` after decoding.
    ///
    /// Enable this rule if your runtime supports these methods. It checks the following conversions.
    ///
    /// - Global `atob()` and `btoa()` calls.
    /// - `Buffer.from()` with a string input and a `base64` or `base64url` encoding.
    /// - `Buffer.fromBase64()`, which returns a plain `Uint8Array`.
    /// - Consecutive replacements after `toBase64()` that remove padding or change both `+` and `/` to their URL-safe forms.
    ///   Calls that already pass options are skipped.
    ///
    /// Biome checks `Buffer.from()` only when it can tell that the input is a string.
    ///
    /// The unsafe fix replaces `Buffer` decoding calls or passes options to `toBase64()`.
    /// Check that you can use a plain `Uint8Array` in place of a `Buffer` and that the decoder accepts your input.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// const bytes = atob(encoded);
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// const encoded = btoa(text);
    /// ```
    ///
    /// ```js,expect_diagnostic,file=decode.js
    /// const bytes = Buffer.from("Zm9v", "base64");
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// const url = bytes.toBase64().replaceAll("+", "-").replaceAll("/", "_").replace(/=+$/, "");
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js
    /// const bytes = Uint8Array.fromBase64(encoded);
    /// const text = new TextDecoder().decode(bytes);
    /// const result = new TextEncoder().encode(text).toBase64();
    /// const url = bytes.toBase64({ alphabet: "base64url", omitPadding: true });
    /// ```
    ///
    /// ## Options
    ///
    /// ### `checkBufferDecoding`
    ///
    /// Type: `boolean`
    ///
    /// Default: `true`
    ///
    /// Set this to `false` to allow `Buffer.from()` when you need a Node.js `Buffer`.
    ///
    /// ```json,options
    /// {
    ///     "options": {
    ///         "checkBufferDecoding": false
    ///     }
    /// }
    /// ```
    ///
    /// #### Invalid
    ///
    /// ```js,use_options,expect_diagnostic
    /// Buffer.fromBase64(encoded);
    /// ```
    ///
    /// #### Valid
    ///
    /// ```js,use_options,file=allowed.js
    /// Buffer.from("Zm9v", "base64");
    /// ```
    ///
    pub UseUint8ArrayBase64 {
        version: "next",
        name: "useUint8ArrayBase64",
        language: "js",
        sources: &[RuleSource::EslintUnicorn("prefer-uint8array-base64").inspired()],
        domains: &[RuleDomain::Types],
        recommended: false,
        severity: Severity::Warning,
        fix_kind: FixKind::Unsafe,
    }
}

pub enum Conversion {
    Atob,
    Btoa,
    Decode {
        input: AnyJsExpression,
        url: bool,
        optional: bool,
    },
    InheritedDecoder(AnyJsExpression),
    Options {
        outer: JsCallExpression,
        url: bool,
        omit_padding: bool,
    },
}

impl Rule for UseUint8ArrayBase64 {
    type Query = Typed<JsCallExpression>;
    type State = Conversion;
    type Signals = Option<Self::State>;
    type Options = UseUint8ArrayBase64Options;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let call = ctx.query();
        let callee = call.callee().ok()?.omit_type_wrappers()?;
        let model = ctx.model()?;
        if let Some(member) = callee.as_js_computed_member_expression() {
            let name = static_string(&member.member().ok()?)?;
            return global_conversion(&callee, &name, model);
        }
        let name = callee.get_callee_member_name()?;
        match name.text_trimmed() {
            "atob" | "btoa" => global_conversion(&callee, name.text_trimmed(), model),
            "from" if ctx.options().check_buffer_decoding() => {
                let member = callee.as_js_static_member_expression()?;
                let [input, encoding] = two_arguments(call)?;
                let url = is_url_encoding(&encoding)?;
                if !is_buffer(&member.object().ok()?, model)
                    || !ctx.type_of_expression(&input)?.is_all_string_like()
                {
                    return None;
                }
                Some(Conversion::Decode {
                    input,
                    url,
                    optional: member.is_optional() || call.is_optional(),
                })
            }
            "fromBase64" => {
                let member = callee.as_js_static_member_expression()?;
                if member.is_optional() || call.is_optional() {
                    return None;
                }
                let object = member.object().ok()?;
                is_buffer(&object, model).then_some(Conversion::InheritedDecoder(object))
            }
            "toBase64" => {
                let member = callee.as_js_static_member_expression()?;
                if member.is_optional()
                    || call.is_optional()
                    || !call.arguments().ok()?.args().is_empty()
                {
                    return None;
                }
                native_options(call)
            }
            _ => None,
        }
    }

    fn diagnostic(ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        let range = match state {
            Conversion::Options { outer, .. } => outer.range(),
            _ => ctx.query().callee().ok()?.range(),
        };
        let diagnostic = RuleDiagnostic::new(
            rule_category!(),
            range,
            match state {
                Conversion::Atob => {
                    markup! { <Emphasis>"atob()"</Emphasis>" decodes Base64 into a binary string." }
                }
                Conversion::Btoa => {
                    markup! { <Emphasis>"btoa()"</Emphasis>" expects a binary string." }
                }
                Conversion::Decode { .. } => {
                    markup! { "This Base64 decoder uses the Node.js "<Emphasis>"Buffer"</Emphasis>" API." }
                }
                Conversion::InheritedDecoder(_) => {
                    markup! { <Emphasis>"Buffer.fromBase64()"</Emphasis>" returns a plain "<Emphasis>"Uint8Array"</Emphasis>"." }
                }
                Conversion::Options { .. } => {
                    markup! { "These replacements manually change the Base64 output." }
                }
            },
        );
        Some(match state {
            Conversion::Atob => diagnostic.note(markup! {
                "Each character represents a byte. Use "<Emphasis>"Uint8Array.fromBase64()"</Emphasis>" to get bytes, then "<Emphasis>"TextDecoder"</Emphasis>" if you need text."
            }),
            Conversion::Btoa => diagnostic.note(markup! {
                "Characters outside the byte range cause an error. Use "<Emphasis>"toBase64()"</Emphasis>" on bytes and encode text first with "<Emphasis>"TextEncoder"</Emphasis>"."
            }),
            Conversion::Decode { .. } => diagnostic.note(markup! {
                <Emphasis>"Uint8Array.fromBase64()"</Emphasis>" works across runtimes. Check that your code accepts a plain "<Emphasis>"Uint8Array"</Emphasis>" and that your input passes its validation."
            }),
            Conversion::InheritedDecoder(_) => diagnostic.note(markup! {
                "Call "<Emphasis>"Uint8Array.fromBase64()"</Emphasis>" directly to make the return type clear."
            }),
            Conversion::Options { .. } => diagnostic.note(markup! {
                "The "<Emphasis>"alphabet"</Emphasis>" and "<Emphasis>"omitPadding"</Emphasis>" options of "<Emphasis>"toBase64()"</Emphasis>" can produce the result in one step."
            }),
        })
    }

    fn action(ctx: &RuleContext<Self>, state: &Self::State) -> Option<JsRuleAction> {
        let call = ctx.query();
        let mut mutation = ctx.root().begin();
        match state {
            Conversion::Options {
                outer,
                url,
                omit_padding,
            } => {
                let options = options_object(*url, *omit_padding);
                let args = call
                    .arguments()
                    .ok()?
                    .with_args(make::js_call_argument_list([options], []));
                let mut replacement = AnyJsExpression::from(call.clone().with_arguments(args));
                let mut kept = call.range();
                for parens in call
                    .syntax()
                    .ancestors()
                    .skip(1)
                    .map_while(JsParenthesizedExpression::cast)
                {
                    kept = parens.range();
                    replacement = parens.with_expression(replacement).into();
                }
                if drops_comments(outer, kept) {
                    return None;
                }
                // Parentheses around a removed replacement may separate the receiver from a keyword.
                if kept.start() != outer.range().start() {
                    replacement = make::parenthesized(replacement.trim_trivia()?).into();
                }
                mutation.replace_node(AnyJsExpression::from(outer.clone()), replacement);
                return Some(JsRuleAction::new(
                    ctx.metadata().action_category(ctx.category(), ctx.group()),
                    ctx.metadata().applicability(),
                    markup! { "Pass the encoding options to "<Emphasis>"toBase64()"</Emphasis>"." },
                    mutation,
                ));
            }
            Conversion::Atob | Conversion::Btoa => return None,
            _ => {}
        }
        if ctx
            .model()?
            .scope(call.syntax())
            .ancestors()
            .any(|scope| scope.get_binding("Uint8Array").is_some())
        {
            return None;
        }
        let array = make::js_identifier_expression(make::js_reference_identifier(make::ident(
            "Uint8Array",
        )));
        let target = match state {
            Conversion::InheritedDecoder(object) => {
                if object.syntax().has_inner_comments() {
                    return None;
                }
                mutation.replace_node(object.clone(), array.into());
                object.clone()
            }
            Conversion::Decode {
                input,
                url,
                optional: false,
            } => {
                if is_chained(call) || drops_comments(call, input.range()) {
                    return None;
                }
                let callee = call.callee().ok()?;
                let replacement = make::js_static_member_expression(
                    array.into(),
                    make::token(T![.]),
                    make::js_name(make::ident("fromBase64")).into(),
                );
                mutation.replace_node(callee.clone(), replacement.into());
                let args = if *url {
                    make::js_call_argument_list(
                        [
                            AnyJsCallArgument::AnyJsExpression(input.clone()),
                            options_object(true, false),
                        ],
                        [make::token_with_trailing_space(T![,])],
                    )
                } else {
                    make::js_call_argument_list(
                        [AnyJsCallArgument::AnyJsExpression(input.clone())],
                        [],
                    )
                };
                mutation.replace_node_discard_trivia(call.arguments().ok()?.args(), args);
                callee
            }
            _ => return None,
        };
        if let Some(keyword) = keyword_directly_before(&target) {
            mutation.replace_token_discard_trivia(keyword.clone(), keyword.with_trailing_space());
        }
        Some(JsRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            ctx.metadata().applicability(),
            markup! { "Decode with "<Emphasis>"Uint8Array.fromBase64()"</Emphasis>"." },
            mutation,
        ))
    }
}

fn two_arguments(call: &JsCallExpression) -> Option<[AnyJsExpression; 2]> {
    let args = call.arguments().ok()?.args();
    if args.len() != 2 {
        return None;
    }
    let mut args = args.into_iter();
    let AnyJsCallArgument::AnyJsExpression(first) = args.next()?.ok()? else {
        return None;
    };
    let AnyJsCallArgument::AnyJsExpression(second) = args.next()?.ok()? else {
        return None;
    };
    Some([first, second])
}

fn static_string(value: &AnyJsExpression) -> Option<Text> {
    let value = value.clone().omit_parentheses();
    if value
        .as_js_template_expression()
        .is_some_and(|template| template.tag().is_some())
    {
        return None;
    }
    match value.as_static_value()? {
        StaticValue::String(token) => string_value(inner_string_text(&token)),
        StaticValue::EmptyString(_) => Some(Text::new_static("")),
        _ => None,
    }
}

/// Returns whether the encoding uses the URL-safe alphabet, or `None` for other encodings.
fn is_url_encoding(value: &AnyJsExpression) -> Option<bool> {
    let encoding = static_string(value)?;
    if encoding.eq_ignore_ascii_case("base64url") {
        Some(true)
    } else {
        encoding.eq_ignore_ascii_case("base64").then_some(false)
    }
}

fn global_conversion(
    callee: &AnyJsExpression,
    name: &str,
    model: &SemanticModel,
) -> Option<Conversion> {
    let conversion = match name {
        "atob" => Conversion::Atob,
        "btoa" => Conversion::Btoa,
        _ => return None,
    };
    is_global(callee, model).then_some(conversion)
}

fn is_global(expression: &AnyJsExpression, model: &SemanticModel) -> bool {
    if let Some(reference) = expression.as_js_reference_identifier() {
        return model.binding(&reference).is_none();
    }
    AnyJsMemberExpression::cast_ref(expression.syntax())
        .and_then(|member| {
            member
                .object()
                .ok()?
                .omit_type_wrappers()?
                .as_js_reference_identifier()
        })
        .is_some_and(|reference| {
            reference.value_token().is_ok_and(|name| {
                matches!(
                    name.text_trimmed(),
                    "window" | "self" | "global" | "globalThis"
                )
            }) && model.binding(&reference).is_none()
        })
}

fn is_buffer(value: &AnyJsExpression, model: &SemanticModel) -> bool {
    let Some(value) = value.clone().omit_type_wrappers() else {
        return false;
    };
    let Some(name) = value.get_callee_member_name() else {
        return false;
    };
    if name.text_trimmed() == "Buffer" && is_global(&value, model) {
        return true;
    }
    let reference = match &value {
        AnyJsExpression::JsIdentifierExpression(identifier) => identifier.name().ok(),
        AnyJsExpression::JsStaticMemberExpression(member) if name.text_trimmed() == "Buffer" => {
            member
                .object()
                .ok()
                .and_then(|object| object.omit_type_wrappers()?.as_js_reference_identifier())
        }
        _ => None,
    };
    let Some(binding) = reference.and_then(|reference| model.binding(&reference)) else {
        return false;
    };
    let Some(declaration) = binding.tree().declaration() else {
        return false;
    };
    if value.as_js_identifier_expression().is_some() {
        is_named_buffer_import(&declaration)
    } else {
        matches!(
            declaration,
            AnyJsBindingDeclaration::JsDefaultImportSpecifier(_)
                | AnyJsBindingDeclaration::JsNamespaceImportSpecifier(_)
        ) && is_buffer_module(&declaration)
    }
}

fn is_named_buffer_import(declaration: &AnyJsBindingDeclaration) -> bool {
    AnyJsNamedImportSpecifier::cast_ref(declaration.syntax())
        .and_then(|specifier| specifier.imported_name())
        .is_some_and(|name| name.text_trimmed() == "Buffer")
        && is_buffer_module(declaration)
}

fn is_buffer_module(declaration: &AnyJsBindingDeclaration) -> bool {
    declaration
        .syntax()
        .ancestors()
        .skip(1)
        .find_map(|node| JsImport::cast(node)?.source_text().ok())
        .is_some_and(|source| matches!(source.text(), "buffer" | "node:buffer"))
}

#[bitflags]
#[repr(u8)]
#[derive(Clone, Copy)]
enum Replacement {
    Plus = 1 << 0,
    Slash = 1 << 1,
    Padding = 1 << 2,
}

fn transformation(call: &JsCallExpression) -> Option<Replacement> {
    let callee = call.callee().ok()?.omit_parentheses();
    let member = callee.as_js_static_member_expression()?;
    if call.is_optional() || member.is_optional() {
        return None;
    }
    let all = match callee.get_callee_member_name()?.text_trimmed() {
        "replaceAll" => true,
        "replace" => false,
        _ => return None,
    };
    let [search, replacement] = two_arguments(call)?;
    let replacement = static_string(&replacement)?;
    let search = search.omit_parentheses();
    if let AnyJsExpression::AnyJsLiteralExpression(
        AnyJsLiteralExpression::JsRegexLiteralExpression(regex),
    ) = search
    {
        let (pattern, flags) = regex.decompose().ok()?;
        let global = flags.contains('g');
        if flags.contains('y') || (all && !global) {
            return None;
        }
        return match (pattern.text(), &*replacement) {
            (r"\+", "-") if global => Some(Replacement::Plus),
            (r"\/", "_") if global => Some(Replacement::Slash),
            ("=+$", "") => Some(Replacement::Padding),
            _ => None,
        };
    }
    if !all {
        return None;
    }
    match (&*static_string(&search)?, &*replacement) {
        ("+", "-") => Some(Replacement::Plus),
        ("/", "_") => Some(Replacement::Slash),
        ("=", "") => Some(Replacement::Padding),
        _ => None,
    }
}

fn native_options(call: &JsCallExpression) -> Option<Conversion> {
    let mut seen = BitFlags::empty();
    let mut outer = call.clone();
    while let Some(next) = chained_call(&outer)
        && let Some(change) = transformation(&next)
    {
        if seen.contains(change) {
            return None;
        }
        seen.insert(change);
        outer = next;
    }
    // The URL-safe alphabet always changes both characters.
    let url = seen.contains(Replacement::Plus);
    if seen.is_empty() || url != seen.contains(Replacement::Slash) {
        return None;
    }
    Some(Conversion::Options {
        outer,
        url,
        omit_padding: seen.contains(Replacement::Padding),
    })
}

fn chained_call(call: &JsCallExpression) -> Option<JsCallExpression> {
    let member = call
        .syntax()
        .ancestors()
        .skip(1)
        .find(|node| !JsParenthesizedExpression::can_cast(node.kind()))?;
    let member = JsStaticMemberExpression::cast(member)?;
    let next = member
        .syntax()
        .ancestors()
        .skip(1)
        .find(|node| !JsParenthesizedExpression::can_cast(node.kind()))?;
    JsCallExpression::cast(next)
}

/// A member access on the result may need Buffer-specific behavior, even through a fallback
/// such as `(Buffer.from(input, "base64") ?? fallback).toString()`.
fn is_chained(call: &JsCallExpression) -> bool {
    let mut value = AnyJsExpression::from(call.clone());
    while let Some(outer) = value.outer_expression() {
        let Some(parent) = outer.parent::<AnyJsExpression>() else {
            break;
        };
        match &parent {
            AnyJsExpression::JsAwaitExpression(_) | AnyJsExpression::JsLogicalExpression(_) => {}
            AnyJsExpression::JsConditionalExpression(condition)
                if condition.test().ok().as_ref() != Some(&outer) => {}
            AnyJsExpression::JsAssignmentExpression(assignment)
                if assignment.right().ok().as_ref() == Some(&outer) => {}
            _ => {
                return AnyJsMemberExpression::cast(parent.into_syntax())
                    .is_some_and(|member| member.object().ok().as_ref() == Some(&outer));
            }
        }
        value = parent;
    }
    false
}

fn drops_comments(call: &JsCallExpression, kept: TextRange) -> bool {
    let range = call.range();
    call.syntax().borrowed_tokens_with_comments().any(|token| {
        token
            .leading_trivia_pieces()
            .chain(token.trailing_trivia_pieces())
            .any(|piece| {
                piece.kind().is_comment()
                    && range.contains_range(piece.text_range())
                    && !kept.contains_range(piece.text_range())
            })
    })
}

fn options_object(url: bool, omit_padding: bool) -> AnyJsCallArgument {
    let mut properties = Vec::with_capacity(2);
    if url {
        properties.push(AnyJsObjectMember::JsPropertyObjectMember(
            make::js_property_object_member(
                make::js_literal_member_name(make::ident("alphabet")).into(),
                make::token_with_trailing_space(T![:]),
                AnyJsExpression::AnyJsLiteralExpression(
                    make::js_string_literal_expression(make::js_string_literal("base64url")).into(),
                ),
            ),
        ));
    }
    if omit_padding {
        properties.push(AnyJsObjectMember::JsPropertyObjectMember(
            make::js_property_object_member(
                make::js_literal_member_name(make::ident("omitPadding")).into(),
                make::token_with_trailing_space(T![:]),
                AnyJsExpression::AnyJsLiteralExpression(
                    make::js_boolean_literal_expression(make::token(T![true])).into(),
                ),
            ),
        ));
    }
    let comma = (properties.len() == 2).then(|| make::token_with_trailing_space(T![,]));
    AnyJsCallArgument::AnyJsExpression(
        make::js_object_expression(
            make::token_with_trailing_space(T!['{']),
            make::js_object_member_list(properties, comma),
            make::token_with_leading_space(T!['}']),
        )
        .into(),
    )
}
