use crate::services::typed::Typed;
use biome_analyze::{
    Rule, RuleDiagnostic, RuleDomain, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_js_syntax::{
    AnyJsAssignment, AnyJsExpression, JsAssignmentExpression, JsBinaryExpression,
    JsPostUpdateExpression, JsPreUpdateExpression, JsSyntaxKind, JsSyntaxToken, JsUnaryExpression,
    T, assign_ext::AnyJsMemberAssignment, inner_string_text,
    numbers::parse_js_number_with_single_rounding, static_value::StaticValue, unescape_js_string,
};
use biome_js_type_info::{AnyTypeKind, InferredType};
use biome_parser::{TokenSet, token_set};
use biome_rowan::{AstNode, TextRange, declare_node_union};
use biome_rule_options::no_unsafe_operand::NoUnsafeOperandOptions;

declare_lint_rule! {
    /// Disallow values of type `any` in arithmetic, bitwise, and relational operations.
    ///
    /// TypeScript can't check whether an operator accepts a value of type `any`.
    /// For example, multiplying a price by a quantity can produce `NaN` if the
    /// price contains a currency symbol, even when the result has type `number`.
    ///
    /// This rule checks the following operators and their compound assignments.
    ///
    /// - Arithmetic: `-`, `*`, `/`, `%`, `**`, unary `-`, `++`, and `--`
    /// - Bitwise: `&`, `|`, `^`, `<<`, `>>`, `>>>`, and `~`
    /// - Comparisons: `<`, `<=`, `>`, and `>=`
    ///
    /// The rule skips `+` and `+=`, which can join strings, and unary `+`, which
    /// explicitly converts a value to a number.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```ts,expect_diagnostic,file=invalid-price.ts
    /// declare const price: any;
    /// const total = price * 2;
    /// ```
    ///
    /// ```ts,expect_diagnostic,file=invalid-discount.ts
    /// declare const discount: any;
    /// let total = 100;
    /// total -= discount;
    /// ```
    ///
    /// ### Valid
    ///
    /// ```ts,file=valid.ts
    /// declare const price: number;
    /// declare const discount: unknown;
    /// let total = price * 2;
    /// if (typeof discount === "number") {
    ///     total -= discount;
    /// }
    /// ```
    ///
    /// ## See Also
    ///
    /// - [`noUnsafePlusOperands`](https://biomejs.dev/linter/rules/no-unsafe-plus-operands/) checks for incompatible types with `+` and `+=`.
    /// - [`noUnsafeUnaryMinus`](https://biomejs.dev/linter/rules/no-unsafe-unary-minus/) checks for nonnumeric values with unary `-`.
    pub NoUnsafeOperand {
        version: "next",
        name: "noUnsafeOperand",
        language: "ts",
        recommended: false,
        sources: &[RuleSource::EslintTypeScript("no-unsafe-operand").same()],
        domains: &[RuleDomain::Types],
    }
}

declare_node_union! {
    pub AnyJsOperation = JsBinaryExpression
        | JsAssignmentExpression
        | JsUnaryExpression
        | JsPreUpdateExpression
        | JsPostUpdateExpression
}

impl Rule for NoUnsafeOperand {
    type Query = Typed<AnyJsOperation>;
    type State = TextRange;
    type Signals = Box<[Self::State]>;
    type Options = NoUnsafeOperandOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let node = ctx.query();
        if !node
            .operator_token()
            .is_some_and(|token| CHECKED_OPERATORS.contains(token.kind()))
        {
            return Box::default();
        }

        let operands = match node {
            AnyJsOperation::JsBinaryExpression(binary) => [
                check_expression(ctx, binary.left().ok()),
                check_expression(ctx, binary.right().ok()),
            ],
            AnyJsOperation::JsAssignmentExpression(assignment) => [
                check_target(
                    ctx,
                    assignment
                        .left()
                        .ok()
                        .and_then(|left| AnyJsAssignment::cast(left.into_syntax())),
                ),
                check_expression(ctx, assignment.right().ok()),
            ],
            AnyJsOperation::JsUnaryExpression(unary) => {
                [check_expression(ctx, unary.argument().ok()), None]
            }
            AnyJsOperation::JsPreUpdateExpression(update) => {
                [check_target(ctx, update.operand().ok()), None]
            }
            AnyJsOperation::JsPostUpdateExpression(update) => {
                [check_target(ctx, update.operand().ok()), None]
            }
        };
        operands.into_iter().flatten().collect()
    }

    fn diagnostic(ctx: &RuleContext<Self>, range: &Self::State) -> Option<RuleDiagnostic> {
        let operator = ctx.query().operator_token()?;
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                range,
                markup! {
                    "This operand of "<Emphasis>{operator.text_trimmed()}</Emphasis>" has type "<Emphasis>"any"</Emphasis>"."
                },
            )
            .note(markup! {
                "TypeScript can't check whether the value is valid for this operation, so you may get an unexpected result at runtime."
            })
            .note(markup! {
                "Give the value a specific type or check its type before using it."
            }),
        )
    }
}

const CHECKED_OPERATORS: TokenSet<JsSyntaxKind> = token_set![
    T![-],
    T![*],
    T![/],
    T![%],
    T![**],
    T![++],
    T![--],
    T![&],
    T![|],
    T![^],
    T![<<],
    T![>>],
    T![>>>],
    T![~],
    T![-=],
    T![*=],
    T![/=],
    T![%=],
    T![**=],
    T![&=],
    T![|=],
    T![^=],
    T![<<=],
    T![>>=],
    T![>>>=],
    T![<],
    T![<=],
    T![>],
    T![>=],
];

impl AnyJsOperation {
    fn operator_token(&self) -> Option<JsSyntaxToken> {
        match self {
            Self::JsBinaryExpression(node) => node.operator_token(),
            Self::JsAssignmentExpression(node) => node.operator_token(),
            Self::JsUnaryExpression(node) => node.operator_token(),
            Self::JsPreUpdateExpression(node) => node.operator_token(),
            Self::JsPostUpdateExpression(node) => node.operator_token(),
        }
        .ok()
    }
}

fn check_expression(
    ctx: &RuleContext<NoUnsafeOperand>,
    expression: Option<AnyJsExpression>,
) -> Option<TextRange> {
    let expression = expression?.omit_parentheses();
    let ty = ctx.type_of_expression(&expression)?;
    (ty.any_type_kind() == Some(AnyTypeKind::Any)).then(|| expression.range())
}

fn check_target(
    ctx: &RuleContext<NoUnsafeOperand>,
    target: Option<AnyJsAssignment>,
) -> Option<TextRange> {
    let target = target?.omit_target_parentheses();
    let ty = if let AnyJsAssignment::JsIdentifierAssignment(identifier) = &target {
        ctx.type_of_named_value(target.range(), identifier.name_token().ok()?.text_trimmed())?
    } else {
        let member = AnyJsMemberAssignment::cast_ref(target.syntax())?;
        member_type(ctx, &member)?
    };
    (ty.any_type_kind() == Some(AnyTypeKind::Any)).then(|| target.range())
}

fn member_type<'a>(
    ctx: &'a RuleContext<NoUnsafeOperand>,
    member: &AnyJsMemberAssignment,
) -> Option<InferredType<'a>> {
    let object = ctx.type_of_expression(&member.object().ok()?)?;
    let AnyJsMemberAssignment::JsComputedMemberAssignment(computed) = member else {
        return object.required_property_type(member.member_name()?.text());
    };
    let key = computed.member().ok()?.omit_parentheses();
    // A tag can return a different key from the text inside the template.
    if key
        .as_js_template_expression()
        .is_some_and(|template| template.tag().is_some())
    {
        return None;
    }
    let mut buffer = ryu_js::Buffer::new();
    let decoded;
    let name = match key.as_static_value()? {
        StaticValue::Number(token) => {
            buffer.format(parse_js_number_with_single_rounding(token.text_trimmed())?)
        }
        StaticValue::String(token) => {
            decoded = unescape_js_string(inner_string_text(&token));
            &*decoded
        }
        StaticValue::EmptyString(_) => "",
        _ => return None,
    };
    object.required_property_type(name).or_else(|| {
        // Only canonical indices name tuple elements. For example, "00" differs from "0".
        if name.starts_with('+') || (name.starts_with('0') && name.len() > 1) {
            return None;
        }
        object.required_tuple_element_type(name.parse().ok()?)
    })
}
