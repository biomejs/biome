use crate::services::typed::Typed;
use biome_analyze::{
    Rule, RuleDiagnostic, RuleDomain, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_js_syntax::{
    AnyJsExpression, JsAssignmentExpression, JsAssignmentOperator, JsBinaryExpression,
    JsBinaryOperator, JsParenthesizedExpression,
};
use biome_rowan::{AstNode, TextRange, declare_node_union};
use biome_rule_options::no_unsafe_plus_operands::NoUnsafePlusOperandsOptions;

declare_lint_rule! {
    /// Disallow `+` operations with operands that are known to be unsafe.
    ///
    /// This rule uses type information to report `+` and `+=` operations that are
    /// very likely mistakes at runtime, such as mixing `number` with `bigint` or
    /// using object-like, `symbol`, `unknown`, or `never` values as operands.
    ///
    /// This port intentionally does not support the original rule's options.
    /// It keeps the upstream default behavior for no-option usage and always checks
    /// compound `+=` assignments.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```ts,expect_diagnostic,file=invalid-bigint-plus-number.ts
    /// const value = 1n + 1;
    /// ```
    ///
    /// ```ts,expect_diagnostic,file=invalid-number-plus-bigint.ts
    /// const value = 1 + 1n;
    /// ```
    ///
    /// ```ts,expect_diagnostic,file=invalid-bigint-add-assign.ts
    /// declare let count: number;
    /// count += 1n;
    /// ```
    ///
    /// ### Valid
    ///
    /// ```ts,file=valid-number-plus-number.ts
    /// const sum = 1 + 2;
    /// ```
    ///
    /// ```ts,file=valid-string-plus-number.ts
    /// const message = "value: " + 1;
    /// ```
    ///
    /// ```ts,file=valid-bigint-add-assign.ts
    /// let total = 1n;
    /// total += 2n;
    /// ```
    pub NoUnsafePlusOperands {
        version: "2.4.10",
        name: "noUnsafePlusOperands",
        language: "js",
        sources: &[RuleSource::EslintTypeScript("restrict-plus-operands").same()],
        recommended: false,
        domains: &[RuleDomain::Types],
    }
}

declare_node_union! {
    pub AnyNoUnsafePlusOperandsQuery = JsBinaryExpression | JsAssignmentExpression
}

pub enum NoUnsafePlusOperandsState {
    /// An operand that is unsafe whatever the other operands are.
    InvalidOperand {
        range: TextRange,
        /// The name of the operand's type.
        description: &'static str,
    },
    /// A `number` operand and a `bigint` operand in the same operation.
    MixedBigIntAndNumber {
        /// The names of the two operand types, in the order that the
        /// diagnostic lists them.
        descriptions: (&'static str, &'static str),
    },
}

impl Rule for NoUnsafePlusOperands {
    type Query = Typed<AnyNoUnsafePlusOperandsQuery>;
    type State = NoUnsafePlusOperandsState;
    type Signals = Option<Self::State>;
    type Options = NoUnsafePlusOperandsOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        match ctx.query() {
            AnyNoUnsafePlusOperandsQuery::JsBinaryExpression(binary) => run_binary(ctx, binary),
            AnyNoUnsafePlusOperandsQuery::JsAssignmentExpression(assignment) => {
                run_assignment(ctx, assignment)
            }
        }
    }

    fn diagnostic(ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        let node = ctx.query();

        match state {
            NoUnsafePlusOperandsState::InvalidOperand { range, description } => {
                Some(
                RuleDiagnostic::new(
                    rule_category!(),
                    range,
                    markup! {
                        "Invalid operand for a "<Emphasis>"+"</Emphasis>" operation: "<Emphasis>{description}</Emphasis>"."
                    },
                )
                .detail(node.range(), markup! {
                    "This operation uses a value whose type is not safely supported here."
                })
                .note(markup! {
                    "Avoid object-like, "<Emphasis>"symbol"</Emphasis>", "<Emphasis>"unknown"</Emphasis>", and "<Emphasis>"never"</Emphasis>" operands when using "<Emphasis>"+"</Emphasis>" or "<Emphasis>"+="</Emphasis>"."
                }),
            )
            }
            NoUnsafePlusOperandsState::MixedBigIntAndNumber {
                descriptions: (left, right),
            } => {
                Some(
                RuleDiagnostic::new(
                    rule_category!(),
                    node.range(),
                    markup! {
                        "Numeric "<Emphasis>"+"</Emphasis>" operations must use either two "<Emphasis>"bigint"</Emphasis>" values or two "<Emphasis>"number"</Emphasis>" values."
                    },
                )
                .detail(node.range(), markup! {
                    "This operation mixes "<Emphasis>{left}</Emphasis>" with "<Emphasis>{right}</Emphasis>"."
                })
                .note(markup! {
                    "Convert one side so both operands use the same numeric type before applying "<Emphasis>"+"</Emphasis>" or "<Emphasis>"+="</Emphasis>"."
                }),
            )
            }
        }
    }
}

/// Checks the operands of a chain of `+` operations, such as `a + b + c`.
///
/// Returns the first unsafe operand. When no operand is unsafe, returns the
/// type names of the first `number` and `bigint` operands if the chain has
/// both.
///
/// Returns `None` for an operation that is nested in another `+` operation,
/// because the outermost one checks the whole chain. Also returns `None` on
/// reaching an operand whose type can't be inferred.
fn run_binary(
    ctx: &RuleContext<NoUnsafePlusOperands>,
    binary: &JsBinaryExpression,
) -> Option<NoUnsafePlusOperandsState> {
    if binary.operator() != Ok(JsBinaryOperator::Plus) || has_parent_plus_expression(binary) {
        return None;
    }

    let mut first_number = None;
    let mut first_bigint = None;
    // The last expression is checked first, so the left operand goes last.
    let mut pending = vec![binary.right().ok()?, binary.left().ok()?];

    while let Some(expression) = pending.pop() {
        let expression = expression.omit_parentheses();

        if let AnyJsExpression::JsBinaryExpression(binary) = &expression
            && binary.operator().ok()? == JsBinaryOperator::Plus
        {
            pending.push(binary.right().ok()?);
            pending.push(binary.left().ok()?);
            continue;
        }

        let ty = ctx.type_of_expression(&expression)?;

        if ty.has_invalid_plus_operand_variant() {
            return Some(NoUnsafePlusOperandsState::InvalidOperand {
                range: expression.range(),
                description: ty.plus_operand_description(),
            });
        }

        if first_number.is_none() && ty.has_number_like_variant() {
            first_number = Some(ty);
        }
        if first_bigint.is_none() && ty.has_bigint_like_variant() {
            first_bigint = Some(ty);
        }
    }

    let (number, bigint) = first_number.zip(first_bigint)?;

    Some(NoUnsafePlusOperandsState::MixedBigIntAndNumber {
        descriptions: (
            number.plus_operand_description(),
            bigint.plus_operand_description(),
        ),
    })
}

/// Checks both sides of a `+=` assignment whose target is a variable.
///
/// Returns `None` when the type of either side can't be inferred.
fn run_assignment(
    ctx: &RuleContext<NoUnsafePlusOperands>,
    assignment: &JsAssignmentExpression,
) -> Option<NoUnsafePlusOperandsState> {
    if assignment.operator() != Ok(JsAssignmentOperator::AddAssign) {
        return None;
    }

    let left = assignment.left().ok()?;
    let right = assignment.right().ok()?;
    let target = left.as_any_js_assignment()?.clone().omit_type_wrappers()?;
    let name = target.as_js_identifier_assignment()?.name_token().ok()?;
    let left_ty = ctx.type_of_named_value(assignment.range(), name.text_trimmed())?;
    let right_ty = ctx.type_of_expression(&right)?;

    if left_ty.has_invalid_plus_operand_variant() {
        return Some(NoUnsafePlusOperandsState::InvalidOperand {
            range: left.range(),
            description: left_ty.plus_operand_description(),
        });
    }

    if right_ty.has_invalid_plus_operand_variant() {
        return Some(NoUnsafePlusOperandsState::InvalidOperand {
            range: right.range(),
            description: right_ty.plus_operand_description(),
        });
    }

    let is_mixed = (left_ty.has_number_like_variant() && right_ty.has_bigint_like_variant())
        || (left_ty.has_bigint_like_variant() && right_ty.has_number_like_variant());

    is_mixed.then(|| NoUnsafePlusOperandsState::MixedBigIntAndNumber {
        descriptions: (
            left_ty.plus_operand_description(),
            right_ty.plus_operand_description(),
        ),
    })
}

fn has_parent_plus_expression(node: &JsBinaryExpression) -> bool {
    node.syntax()
        .ancestors()
        .skip(1)
        .find(|ancestor| !JsParenthesizedExpression::can_cast(ancestor.kind()))
        .and_then(JsBinaryExpression::cast)
        .is_some_and(|parent| parent.operator() == Ok(JsBinaryOperator::Plus))
}
