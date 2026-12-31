use biome_analyze::{
    FixKind, Rule, RuleDiagnostic, RuleDomain, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_factory::make;
use biome_js_semantic::SemanticModel;
use biome_js_syntax::{
    AnyJsArrowFunctionParameters, AnyJsCallArgument, AnyJsExpression, AnyJsFunction,
    AnyJsMemberExpression, AnyJsNamedImportSpecifier, JsBinaryOperator, JsCallArgumentList,
    JsCallExpression, JsExpressionStatement, JsImport, JsLogicalOperator, JsNewOrCallExpression,
    JsReferenceIdentifier, JsUnaryOperator, T, assign_ext::AnyJsMemberAssignment,
    binding_ext::AnyJsBindingDeclaration, expression_left_side::AnyJsExpressionLeftSide,
    inner_string_text, static_value::StaticValue,
};
use biome_js_type_info::InferredType;
use biome_rowan::{AstNode, AstSeparatedList, BatchMutationExt, Text, TokenText, TriviaPieceKind};
use biome_rule_options::use_uint8_array_hex::UseUint8ArrayHexOptions;

use crate::{
    JsRuleAction,
    ast_utils::{
        ASI_HAZARD_KINDS, is_in_new_callee, keyword_directly_before, needs_parentheses_as_object,
        replace_with_preceding_semicolon, starts_unterminated_statement,
    },
    services::typed::Typed,
    utils::same_reference::string_value,
};

declare_lint_rule! {
    /// Prefer `toHex()` and `Uint8Array.fromHex()` for converting between bytes and hexadecimal strings.
    ///
    /// These methods express the conversion directly and work outside Node.js.
    /// Enable this rule only if your runtime supports both methods or you provide a polyfill.
    ///
    /// The rule checks the following conversions.
    ///
    /// - Mapping bytes to two hex digits each and joining them into a string.
    /// - Parsing pairs of hex digits with `parseInt()` to build a `Uint8Array`.
    /// - Calling `buffer.toString("hex")`, `Buffer.from(text, "hex")`, or `Buffer.fromHex(text)`.
    ///
    /// It skips optional calls, computed method names, and conversions of only part of a buffer.
    /// The fix is unsafe because the input may lack `toHex()`, and `Uint8Array.fromHex()` rejects
    /// invalid hex digits and odd lengths. It also returns a `Uint8Array` even if the original
    /// code created a `Buffer`.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// const hex = [...bytes].map(b => b.toString(16).padStart(2, "0")).join("");
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// const bytes = Uint8Array.from(text.match(/../g), pair => parseInt(pair, 16));
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// const bytes = Buffer.from(text, "hex");
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js
    /// const bytes = Uint8Array.fromHex(text);
    /// const hex = bytes.toHex();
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
    /// Set this to `false` to allow `Buffer.from(text, "hex")` when you need a Node.js `Buffer`.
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
    /// const bytes = Buffer.fromHex(text);
    /// ```
    ///
    /// #### Valid
    ///
    /// ```js,use_options
    /// const bytes = Buffer.from(text, "hex");
    /// ```
    pub UseUint8ArrayHex {
        version: "next",
        name: "useUint8ArrayHex",
        language: "js",
        sources: &[RuleSource::EslintUnicorn("prefer-uint8array-hex").same()],
        recommended: false,
        domains: &[RuleDomain::Types],
        severity: Severity::Information,
        fix_kind: FixKind::Unsafe,
    }
}

pub enum HexConversion {
    Encode(AnyJsExpression),
    Decode(AnyJsExpression),
    BufferDecode(AnyJsExpression),
    InheritedDecoder(AnyJsExpression),
}

impl Rule for UseUint8ArrayHex {
    type Query = Typed<JsNewOrCallExpression>;
    type State = HexConversion;
    type Signals = Option<Self::State>;
    type Options = UseUint8ArrayHexOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let model = ctx.model()?;
        let conversion = match ctx.query() {
            JsNewOrCallExpression::JsNewExpression(new) => {
                if !is_global(&new.callee().ok()?, "Uint8Array", model) {
                    return None;
                }
                let mapped = single_argument(&new.arguments()?.args())?;
                decode_mapped(mapped, model)?
            }
            JsNewOrCallExpression::JsCallExpression(call) => {
                let method = Method::from_call(call)?;
                match method.name.text() {
                    "join" => {
                        let separator = single_argument(&method.args)?;
                        if !string(separator)?.is_empty() {
                            return None;
                        }
                        let input = encoding_input(method.object, model)?;
                        if ctx
                            .type_of_expression(&input)?
                            .all_variants_satisfy(|ty| !is_byte_array(ty))
                            == Some(true)
                        {
                            return None;
                        }
                        HexConversion::Encode(input)
                    }
                    "toString" => {
                        let encoding = single_argument(&method.args)?;
                        if !is_hex(encoding)
                            || ctx
                                .type_of_expression(&method.object)?
                                .all_variants_satisfy(|ty| !is_buffer_type(ty))
                                == Some(true)
                        {
                            return None;
                        }
                        let bytes = copied_bytes(ctx, &method.object).unwrap_or(method.object);
                        HexConversion::Encode(bytes)
                    }
                    "fromHex" if is_buffer(&method.object, model) => {
                        HexConversion::InheritedDecoder(method.object)
                    }
                    "from" if is_global(&method.object, "Uint8Array", model) => {
                        if method.args.len() == 1 {
                            let mapped = single_argument(&method.args)?;
                            decode_mapped(mapped, model)?
                        } else {
                            let (pairs, callback) = two_arguments(&method.args)?;
                            decode(pairs, callback, model)?
                        }
                    }
                    "from" if ctx.options().check_buffer_decoding() => {
                        let (input, encoding) = two_arguments(&method.args)?;
                        if !is_hex(encoding)
                            || !is_buffer(&method.object, model)
                            || ctx
                                .type_of_expression(&input)?
                                .all_variants_satisfy(|ty| !ty.has_string_like_variant())
                                == Some(true)
                        {
                            return None;
                        }
                        HexConversion::BufferDecode(input)
                    }
                    _ => return None,
                }
            }
        };
        let input = match &conversion {
            HexConversion::Encode(input)
            | HexConversion::Decode(input)
            | HexConversion::BufferDecode(input)
            | HexConversion::InheritedDecoder(input) => input.clone().omit_type_wrappers()?,
        };
        if input.as_js_super_expression().is_some()
            || input.is_optional_chain()
            || (!matches!(conversion, HexConversion::InheritedDecoder(_))
                && is_buffer(&input, model))
        {
            return None;
        }
        Some(conversion)
    }

    fn diagnostic(ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        Some(RuleDiagnostic::new(
            rule_category!(),
            ctx.query().range(),
            match state {
                HexConversion::Encode(_) => markup! { "This code converts bytes to hex without using "<Emphasis>"toHex()"</Emphasis>"." },
                HexConversion::Decode(_) => markup! { "This code parses hex digits in pairs." },
                HexConversion::BufferDecode(_) => markup! { "This code uses a Node.js "<Emphasis>"Buffer"</Emphasis>" to decode hex." },
                HexConversion::InheritedDecoder(_) => markup! { <Emphasis>"Buffer.fromHex()"</Emphasis>" returns a "<Emphasis>"Uint8Array"</Emphasis>"." },
            },
        ).note(match state {
            HexConversion::Encode(_) => markup! { "Use "<Emphasis>"toHex()"</Emphasis>" to encode a byte array directly without relying on Node.js or formatting each byte separately." },
            HexConversion::Decode(_) => markup! { <Emphasis>"Uint8Array.fromHex()"</Emphasis>" decodes the whole string and rejects invalid digits and odd lengths." },
            HexConversion::BufferDecode(_) => markup! { "If you don't need a "<Emphasis>"Buffer"</Emphasis>", use "<Emphasis>"Uint8Array.fromHex()"</Emphasis>". It rejects invalid digits and odd lengths instead of truncating the input." },
            HexConversion::InheritedDecoder(_) => markup! { "Call "<Emphasis>"Uint8Array.fromHex()"</Emphasis>" directly to make the return type clear." },
        }))
    }

    fn action(ctx: &RuleContext<Self>, state: &Self::State) -> Option<JsRuleAction> {
        let node = AnyJsExpression::from(ctx.query().clone());
        let mut mutation = ctx.root().begin();
        let uint8_array = || {
            make::js_identifier_expression(make::js_reference_identifier(make::ident("Uint8Array")))
                .into()
        };
        if !matches!(state, HexConversion::Encode(_))
            && ctx
                .model()?
                .scope_for_range(node.range())
                .ancestors()
                .any(|scope| scope.get_binding("Uint8Array").is_some())
        {
            return None;
        }
        let (target, replacement) = match state {
            HexConversion::InheritedDecoder(receiver) => {
                if receiver.syntax().has_inner_comments() {
                    return None;
                }
                (receiver.clone(), uint8_array())
            }
            HexConversion::Encode(bytes) => {
                let mut object = retained_input(&node, bytes)?;
                if receiver_needs_parentheses(&object) {
                    object = make::parenthesized(object).into();
                }
                (node, method_call(object, "toHex", None))
            }
            HexConversion::Decode(text) | HexConversion::BufferDecode(text) => {
                // The member may be specific to Buffer, as in Buffer.from(text, "hex").readUInt32LE().
                if matches!(state, HexConversion::BufferDecode(_)) {
                    let outer = node.outer_expression()?;
                    let object = outer
                        .parent::<AnyJsMemberExpression>()
                        .and_then(|member| member.object().ok())
                        .or_else(|| outer.parent::<AnyJsMemberAssignment>()?.object().ok());
                    if object.as_ref() == Some(&outer) {
                        return None;
                    }
                }
                let input = retained_input(&node, text)?;
                let mut call = method_call(uint8_array(), "fromHex", Some(input));
                if let Some(new) = node.as_js_new_expression()
                    && is_in_new_callee(new)
                {
                    call = make::parenthesized(call).into();
                }
                (node, call)
            }
        };
        let first = replacement.syntax().first_token()?.kind();
        if ASI_HAZARD_KINDS.contains(first) && starts_unterminated_statement(&target) {
            replace_with_preceding_semicolon(
                &mut mutation,
                &target.parent::<JsExpressionStatement>()?,
                &target,
                replacement,
            )?;
        } else {
            if !first.is_punct()
                && let Some(keyword) = keyword_directly_before(&target)
            {
                mutation.replace_token_discard_trivia(
                    keyword.clone(),
                    keyword.with_trailing_trivia([(TriviaPieceKind::Whitespace, " ")]),
                );
            }
            mutation.replace_node(target, replacement);
        }
        Some(JsRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            ctx.metadata().applicability(),
            if matches!(state, HexConversion::Encode(_)) {
                markup! { "Use "<Emphasis>"toHex()"</Emphasis>"." }
            } else {
                markup! { "Use "<Emphasis>"Uint8Array.fromHex()"</Emphasis>"." }
            },
            mutation,
        ))
    }
}

struct Method {
    object: AnyJsExpression,
    name: TokenText,
    args: JsCallArgumentList,
}

impl Method {
    fn from_call(call: &JsCallExpression) -> Option<Self> {
        if call.is_optional() {
            return None;
        }
        let callee = call.callee().ok()?.omit_parentheses();
        let member = callee.as_js_static_member_expression()?;
        if member.is_optional() {
            return None;
        }
        Some(Self {
            object: member.object().ok()?,
            name: member
                .member()
                .ok()?
                .as_js_name()?
                .value_token()
                .ok()?
                .token_text_trimmed(),
            args: call.arguments().ok()?.args(),
        })
    }

    fn from_expression(expression: AnyJsExpression) -> Option<Self> {
        Self::from_call(expression.omit_type_wrappers()?.as_js_call_expression()?)
    }
}

fn single_argument(args: &JsCallArgumentList) -> Option<AnyJsExpression> {
    if args.len() != 1 {
        return None;
    }
    args.first()?.ok()?.as_any_js_expression().cloned()
}

fn two_arguments(args: &JsCallArgumentList) -> Option<(AnyJsExpression, AnyJsExpression)> {
    if args.len() != 2 {
        return None;
    }
    Some((
        args.first()?.ok()?.as_any_js_expression()?.clone(),
        args.last()?.ok()?.as_any_js_expression()?.clone(),
    ))
}

fn string(expression: AnyJsExpression) -> Option<Text> {
    let expression = expression.omit_parentheses();
    if expression
        .as_js_template_expression()
        .is_some_and(|template| template.tag().is_some())
    {
        return None;
    }
    match expression.as_static_value()? {
        StaticValue::String(token) => string_value(inner_string_text(&token)),
        StaticValue::EmptyString(_) => Some(Text::new_static("")),
        _ => None,
    }
}

fn is_hex(expression: AnyJsExpression) -> bool {
    string(expression).is_some_and(|encoding| encoding.eq_ignore_ascii_case("hex"))
}

fn number(expression: AnyJsExpression) -> Option<f64> {
    expression
        .omit_parentheses()
        .as_any_js_literal_expression()?
        .as_js_number_literal_expression()?
        .as_number()
}

fn callback(expression: AnyJsExpression) -> Option<(TokenText, AnyJsExpression)> {
    let function = AnyJsFunction::cast(expression.omit_type_wrappers()?.into_syntax())?;
    if function.is_async() || function.is_generator() {
        return None;
    }
    let binding = match function.parameters().ok()? {
        AnyJsArrowFunctionParameters::AnyJsBinding(binding) => binding,
        AnyJsArrowFunctionParameters::JsParameters(parameters) => {
            let items = parameters.items();
            if items.len() != 1 {
                return None;
            }
            let item = items.first()?.ok()?;
            let parameter = item
                .as_any_js_formal_parameter()?
                .as_js_formal_parameter()?;
            if parameter.initializer().is_some() {
                return None;
            }
            parameter.binding().ok()?.as_any_js_binding()?.clone()
        }
    };
    Some((
        binding
            .as_js_identifier_binding()?
            .name_token()
            .ok()?
            .token_text_trimmed(),
        function.single_return_expression()?.omit_type_wrappers()?,
    ))
}

fn encoding_input(mapped: AnyJsExpression, model: &SemanticModel) -> Option<AnyJsExpression> {
    let method = Method::from_expression(mapped)?;
    let (input, mapper) = match method.name.text() {
        "from" if is_global(&method.object, "Array", model) => two_arguments(&method.args)?,
        "call" if is_array_map(&method.object, model) => two_arguments(&method.args)?,
        "map" => {
            let mapper = single_argument(&method.args)?;
            let copied = method.object.omit_type_wrappers()?;
            let input = if let Some(array) = copied.as_js_array_expression() {
                let elements = array.elements();
                if elements.len() != 1 {
                    return None;
                }
                elements.first()?.ok()?.as_js_spread()?.argument().ok()?
            } else {
                let from = Method::from_expression(copied)?;
                if from.name.text() != "from" || !is_global(&from.object, "Array", model) {
                    return None;
                }
                single_argument(&from.args)?
            };
            (input, mapper)
        }
        _ => return None,
    };
    let (parameter, result) = callback(mapper)?;
    let padding = Method::from_expression(result)?;
    let digits = match padding.name.text() {
        "padStart" => {
            let (width, fill) = two_arguments(&padding.args)?;
            if number(width)? != 2.0 || &*string(fill)? != "0" {
                return None;
            }
            padding.object
        }
        "slice" => {
            let index = single_argument(&padding.args)?.omit_parentheses();
            let unary = index.as_js_unary_expression()?;
            if unary.operator().ok()? != JsUnaryOperator::Minus
                || number(unary.argument().ok()?)? != 2.0
            {
                return None;
            }
            zero_prefixed(padding.object)?
        }
        _ => return None,
    };
    let digits = Method::from_expression(digits)?;
    (digits.name.text() == "toString"
        && number(single_argument(&digits.args)?)? == 16.0
        && digits
            .object
            .omit_parentheses()
            .as_js_reference_identifier()?
            .has_name(&parameter))
    .then_some(input)
}

fn zero_prefixed(expression: AnyJsExpression) -> Option<AnyJsExpression> {
    let (prefix, digits) = match expression.omit_parentheses() {
        AnyJsExpression::JsBinaryExpression(binary)
            if binary.operator().ok()? == JsBinaryOperator::Plus =>
        {
            (string(binary.left().ok()?)?, binary.right().ok()?)
        }
        AnyJsExpression::JsTemplateExpression(template) if template.tag().is_none() => {
            let mut elements = template.elements().into_iter();
            let prefix = elements
                .next()?
                .as_js_template_chunk_element()?
                .template_chunk_token()
                .ok()?;
            let digits = elements
                .next()?
                .as_js_template_element()?
                .expression()
                .ok()?;
            if elements.next().is_some() {
                return None;
            }
            (string_value(prefix.token_text_trimmed())?, digits)
        }
        _ => return None,
    };
    matches!(&*prefix, "0" | "00").then_some(digits)
}

fn static_object(expression: &AnyJsExpression, name: &str) -> Option<AnyJsExpression> {
    let expression = expression.clone().omit_parentheses();
    let member = expression.as_js_static_member_expression()?;
    if member.is_optional()
        || member
            .member()
            .ok()?
            .as_js_name()?
            .value_token()
            .ok()?
            .text_trimmed()
            != name
    {
        return None;
    }
    member.object().ok()?.omit_type_wrappers()
}

fn is_array_map(expression: &AnyJsExpression, model: &SemanticModel) -> bool {
    let Some(object) = static_object(expression, "map") else {
        return false;
    };
    is_empty_array(&object)
        || static_object(&object, "prototype")
            .is_some_and(|array| is_global(&array, "Array", model))
}

fn is_empty_array(expression: &AnyJsExpression) -> bool {
    expression
        .as_js_array_expression()
        .is_some_and(|array| array.elements().is_empty())
}

fn decode_mapped(mapped: AnyJsExpression, model: &SemanticModel) -> Option<HexConversion> {
    let method = Method::from_expression(mapped)?;
    if method.name.text() != "map" {
        return None;
    }
    decode(method.object, single_argument(&method.args)?, model)
}

fn decode(
    pairs: AnyJsExpression,
    mapper: AnyJsExpression,
    model: &SemanticModel,
) -> Option<HexConversion> {
    let pairs = pairs.omit_type_wrappers()?;
    let pairs = if let Some(logical) = pairs.as_js_logical_expression() {
        if logical.operator().ok()? == JsLogicalOperator::LogicalAnd
            || !is_empty_array(&logical.right().ok()?.omit_parentheses())
        {
            return None;
        }
        logical.left().ok()?
    } else {
        pairs
    };
    let method = Method::from_expression(pairs)?;
    if method.name.text() != "match" {
        return None;
    }
    let pattern = single_argument(&method.args)?.omit_parentheses();
    let (pattern, flags) = pattern
        .as_any_js_literal_expression()?
        .as_js_regex_literal_expression()?
        .decompose()
        .ok()?;
    if !matches!(
        pattern.text(),
        ".." | ".{2}" | ".{1,2}" | "[0-9a-f]{2}" | r"[\da-f]{2}"
    ) || !flags.contains('g')
        || !flags
            .chars()
            .all(|flag| matches!(flag, 'g' | 'i' | 's' | 'u' | 'v'))
    {
        return None;
    }
    let (parameter, result) = callback(mapper)?;
    let call = result.as_js_call_expression()?;
    let callee = call.callee().ok()?;
    if call.is_optional()
        || !(is_global(&callee, "parseInt", model)
            || static_object(&callee, "parseInt")
                .is_some_and(|object| is_global(&object, "Number", model)))
    {
        return None;
    }
    let (pair, radix) = two_arguments(&call.arguments().ok()?.args())?;
    (pair
        .omit_parentheses()
        .as_js_reference_identifier()?
        .has_name(&parameter)
        && number(radix)? == 16.0)
        .then_some(HexConversion::Decode(method.object))
}

fn is_global(expression: &AnyJsExpression, name: &str, model: &SemanticModel) -> bool {
    expression
        .clone()
        .omit_parentheses()
        .as_js_reference_identifier()
        .is_some_and(|reference| reference.has_name(name) && model.binding(&reference).is_none())
}

fn is_buffer(expression: &AnyJsExpression, model: &SemanticModel) -> bool {
    let Some(expression) = expression.clone().omit_type_wrappers() else {
        return false;
    };
    if let Some(reference) = expression.as_js_reference_identifier() {
        return is_buffer_name(&reference, model);
    }
    let Some(reference) =
        static_object(&expression, "Buffer").and_then(|object| object.as_js_reference_identifier())
    else {
        return false;
    };
    is_buffer_namespace(&reference, model)
}

fn is_buffer_namespace(reference: &JsReferenceIdentifier, model: &SemanticModel) -> bool {
    let Some(binding) = model.binding(reference) else {
        return is_global_object(reference);
    };
    matches!(
        binding.tree().declaration(),
        Some(
            AnyJsBindingDeclaration::JsNamespaceImportSpecifier(_)
                | AnyJsBindingDeclaration::JsDefaultImportSpecifier(_)
        )
    ) && binding
        .syntax()
        .ancestors()
        .find_map(|ancestor| JsImport::cast(ancestor)?.source_text().ok())
        .is_some_and(|source| matches!(source.text(), "buffer" | "node:buffer"))
}

fn is_global_object(reference: &JsReferenceIdentifier) -> bool {
    reference
        .name()
        .is_ok_and(|name| matches!(name.text(), "globalThis" | "global" | "window" | "self"))
}

fn is_buffer_name(reference: &JsReferenceIdentifier, model: &SemanticModel) -> bool {
    let Some(binding) = model.binding(reference) else {
        return reference.has_name("Buffer");
    };
    let Some(specifier) = binding
        .tree()
        .declaration()
        .and_then(|declaration| AnyJsNamedImportSpecifier::cast(declaration.into_syntax()))
    else {
        return false;
    };
    specifier
        .imported_name()
        .is_some_and(|name| name.text_trimmed() == "Buffer")
        && specifier
            .import_clause()
            .and_then(|clause| clause.source().ok()?.inner_string_text().ok())
            .is_some_and(|source| matches!(source.text(), "buffer" | "node:buffer"))
}

fn is_buffer_type(ty: InferredType) -> bool {
    ty.is_interface_extending_builtin("Buffer", "Uint8Array")
}

fn is_byte_array(ty: InferredType) -> bool {
    ty.is_builtin_instance("Uint8Array") || is_buffer_type(ty)
}

/// Only a copy of an existing byte array can be removed. Other overloads encode text,
/// convert numbers to bytes, or select a range of an array buffer.
fn copied_bytes(
    ctx: &RuleContext<UseUint8ArrayHex>,
    expression: &AnyJsExpression,
) -> Option<AnyJsExpression> {
    let method = Method::from_expression(expression.clone())?;
    if method.name.text() != "from" || !is_buffer(&method.object, ctx.model()?) {
        return None;
    }
    let input = single_argument(&method.args)?;
    let ty = ctx.type_of_expression(&input)?;
    ty.all_variants_satisfy(is_byte_array)?.then_some(input)
}

/// Don't offer a replacement that would lose a comment outside the retained expression.
fn retained_input(node: &AnyJsExpression, input: &AnyJsExpression) -> Option<AnyJsExpression> {
    let range = node.range();
    let kept = input.range();
    if node.syntax().has_comments_descendants()
        && node.syntax().borrowed_tokens().any(|token| {
            token
                .leading_trivia_pieces()
                .chain(token.trailing_trivia_pieces())
                .any(|piece| {
                    piece.kind().is_comment()
                        && range.contains_range(piece.text_range())
                        && !kept.contains_range(piece.text_range())
                })
        })
    {
        return None;
    }
    input.clone().trim_trivia()
}

fn receiver_needs_parentheses(object: &AnyJsExpression) -> bool {
    match object {
        // Moving a call or property access out of a function argument can expose an
        // object literal or declaration at the start of a statement or arrow body.
        AnyJsExpression::JsCallExpression(_)
        | AnyJsExpression::JsStaticMemberExpression(_)
        | AnyJsExpression::JsComputedMemberExpression(_)
        | AnyJsExpression::TsNonNullAssertionExpression(_) => matches!(
            AnyJsExpressionLeftSide::leftmost(object.clone()),
            AnyJsExpressionLeftSide::AnyJsExpression(
                AnyJsExpression::JsObjectExpression(_)
                    | AnyJsExpression::JsFunctionExpression(_)
                    | AnyJsExpression::JsClassExpression(_)
            )
        ),
        AnyJsExpression::JsThisExpression(_) => false,
        _ => needs_parentheses_as_object(object),
    }
}

fn method_call(
    object: AnyJsExpression,
    method: &str,
    input: Option<AnyJsExpression>,
) -> AnyJsExpression {
    make::js_call_expression(
        make::js_static_member_expression(
            object,
            make::token(T![.]),
            make::js_name(make::ident(method)).into(),
        )
        .into(),
        make::js_call_arguments(
            make::token(T!['(']),
            make::js_call_argument_list(input.map(AnyJsCallArgument::AnyJsExpression), []),
            make::token(T![')']),
        ),
    )
    .build()
    .into()
}
