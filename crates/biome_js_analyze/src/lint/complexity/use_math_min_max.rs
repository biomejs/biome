mod literal_path;
mod ts_types;
mod type_resolution;

use crate::{JsRuleAction, services::semantic::Semantic, utils::is_node_equal};
use biome_analyze::{
    FixKind, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_factory::{make, syntax::T};
use biome_js_semantic::SemanticModel;
use biome_js_syntax::{
    AnyJsArrayElement, AnyJsBinding, AnyJsBindingPattern, AnyJsCallArgument, AnyJsExpression,
    AnyJsFunction, AnyJsMemberExpression, AnyTsType, JsArrayExpression, JsBigintLiteralExpression,
    JsBinaryOperator, JsCallArgumentList, JsCallArguments, JsCallExpression,
    JsConditionalExpression, JsFormalParameter, JsIdentifierExpression, JsLanguage,
    JsParameterList, JsParameters, JsReferenceIdentifier, JsSyntaxKind, JsSyntaxNode,
    JsSyntaxToken, JsUnaryExpression, JsUnaryOperator, TsReferenceType, WalkEvent,
    binding_ext::AnyJsBindingDeclaration,
};
use biome_rowan::{
    AstNode, AstNodeList, AstSeparatedList, BatchMutationExt, SyntaxKindSet, SyntaxResult,
    SyntaxTriviaPiece,
};
use biome_rule_options::use_math_min_max::UseMathMinMaxOptions;

type Expr = AnyJsExpression;
type TriviaPieces = Vec<SyntaxTriviaPiece<JsLanguage>>;

/// Bounds recursive lookup across chained bindings, type aliases, heritage clauses,
/// and nested patterns so cyclic declarations terminate cleanly.
const MAX_RESOLUTION_DEPTH: u8 = 8;

/// Syntax kinds visited by [`MinMaxAnalyzer::contains_bigint`].
const BIGINT_SEARCH_KINDS: SyntaxKindSet<JsLanguage> = JsBigintLiteralExpression::KIND_SET
    .union(JsCallExpression::KIND_SET)
    .union(JsReferenceIdentifier::KIND_SET)
    .union(JsCallArguments::KIND_SET)
    .union(AnyJsFunction::KIND_SET);

declare_lint_rule! {
    /// Prefer `Math.min()` and `Math.max()` over ternaries for simple comparisons.
    ///
    /// Replacing ternary comparisons like `a > b ? b : a` with `Math.min(a, b)` makes the intent clearer and keeps equivalent min/max comparisons consistent across a codebase.
    ///
    /// This rule only targets straightforward min/max ternaries and ignores operands that are obviously not numeric, such as `bigint` and `Date` values.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// height > 50 ? 50 : height;
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// height < 50 ? 50 : height;
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js
    /// Math.min(height, 50);
    /// ```
    ///
    /// ```js
    /// Math.max(height, 50);
    /// ```
    ///
    /// ```js
    /// foo ? foo : bar;
    /// ```
    ///
    pub UseMathMinMax {
        version: "2.4.14",
        name: "useMathMinMax",
        language: "js",
        sources: &[RuleSource::EslintUnicorn("prefer-math-min-max").same()],
        recommended: true,
        severity: Severity::Warning,
        fix_kind: FixKind::Unsafe,
    }
}

impl Rule for UseMathMinMax {
    type Query = Semantic<JsConditionalExpression>;
    type State = UseMathMinMaxState;
    type Signals = Option<Self::State>;
    type Options = UseMathMinMaxOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let cond = ctx.query();
        let cmp = ComparisonOperands::extract(cond)?;
        let analyzer = MinMaxAnalyzer { model: ctx.model() };
        if analyzer.is_excluded_comparison(&cmp, cond) {
            return None;
        }
        Some(UseMathMinMaxState {
            can_fix: cmp.compute_fixability()?,
            preferred_method: cmp.classify_method(cond)?,
        })
    }

    fn diagnostic(ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        let op = match state.preferred_method {
            PreferredMathMethod::Min => "smaller",
            PreferredMathMethod::Max => "larger",
        };
        let method = state.preferred_method.as_str();
        let diag = RuleDiagnostic::new(
            rule_category!(),
            ctx.query().range(),
            markup! { "This ternary is selecting the "<Emphasis>{op}</Emphasis>" of the same two operands, which can be simplified." },
        )
        .note(markup! { "Dedicated min/max functions like "<Emphasis>"Math."{method}"()"</Emphasis>" are clearer and more concise for this purpose." });

        Some(if state.can_fix {
            diag
        } else {
            diag.note(markup! { "Consider using "<Emphasis>"Math."{method}"()"</Emphasis>" instead." })
                .note(markup! { "Biome could not provide a fix because it can't guarantee that both arguments don't have side effects." })
        })
    }

    fn action(ctx: &RuleContext<Self>, state: &Self::State) -> Option<JsRuleAction> {
        if !state.can_fix {
            return None;
        }
        let cond = ctx.query();
        let builder = ReplacementBuilder {
            cond,
            cmp: ComparisonOperands::extract(cond)?,
        };
        let replacement = builder.build_replacement(state.preferred_method)?;
        let mut mutation = ctx.root().begin();
        mutation
            .replace_node_discard_trivia(Expr::JsConditionalExpression(cond.clone()), replacement);
        Some(JsRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            ctx.metadata().applicability(),
            markup! { "Use "<Emphasis>"Math."{state.preferred_method.as_str()}"()"</Emphasis>" instead." }
                .to_owned(),
            mutation,
        ))
    }
}

#[derive(Debug, Clone, Copy)]
pub struct UseMathMinMaxState {
    preferred_method: PreferredMathMethod,
    can_fix: bool,
}

#[derive(Debug, Clone, Copy)]
pub enum PreferredMathMethod {
    Min,
    Max,
}

impl PreferredMathMethod {
    /// Returns the `Math` method name used in diagnostics and fixes.
    fn as_str(self) -> &'static str {
        match self {
            Self::Min => "min",
            Self::Max => "max",
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
enum OperandRepeatability {
    /// Safe to evaluate once inside `Math.min`/`Math.max` without altering behavior.
    Idempotent,
    /// May invoke getters or function calls; report the ternary without auto-fixing.
    MaybeNonIdempotent,
    /// Mutates state (assignment, update, `delete`); skip the rule entirely.
    DefinitelyNonIdempotent,
}

#[derive(Clone, Copy)]
enum CommentPosition {
    Leading,
    Trailing,
}

struct ComparisonOperands {
    operator: JsBinaryOperator,
    left: Expr,
    right: Expr,
}

impl ComparisonOperands {
    /// Extracts an ordering comparison from a ternary test (`a > b ? a : b`).
    fn extract(cond: &JsConditionalExpression) -> Option<Self> {
        let bin = cond.test().ok()?.omit_parentheses();
        let bin = bin.as_js_binary_expression()?;
        let operator = bin.operator().ok()?;
        let ok = matches!(
            operator,
            JsBinaryOperator::GreaterThan
                | JsBinaryOperator::GreaterThanOrEqual
                | JsBinaryOperator::LessThan
                | JsBinaryOperator::LessThanOrEqual
        );
        ok.then(|| {
            Some(Self {
                operator,
                left: bin.left().ok()?,
                right: bin.right().ok()?,
            })
        })?
    }

    /// Maps the comparison operator and matched ternary branches to `Math.min` or `Math.max`.
    fn classify_method(&self, cond: &JsConditionalExpression) -> Option<PreferredMathMethod> {
        use JsBinaryOperator as Op;
        let is_gt = match self.operator {
            Op::GreaterThan | Op::GreaterThanOrEqual => true,
            Op::LessThan | Op::LessThanOrEqual => false,
            _ => return None,
        };
        let cons = unwrap_expression(cond.consequent().ok()?, None)?;
        let alt = unwrap_expression(cond.alternate().ok()?, None)?;
        let (l, r) = (
            unwrap_expression(self.left.clone(), None)?,
            unwrap_expression(self.right.clone(), None)?,
        );
        let sel_l =
            is_node_equal(l.syntax(), cons.syntax()) && is_node_equal(r.syntax(), alt.syntax());
        let sel_r = !sel_l
            && is_node_equal(l.syntax(), alt.syntax())
            && is_node_equal(r.syntax(), cons.syntax());
        (sel_l || sel_r).then_some(if sel_l == is_gt {
            PreferredMathMethod::Max
        } else {
            PreferredMathMethod::Min
        })
    }

    /// Returns `None` when either operand mutates state, `Some(false)` when side effects
    /// cannot be ruled out, or `Some(true)` when safe to rewrite.
    fn compute_fixability(&self) -> Option<bool> {
        use OperandRepeatability as R;
        let (l, r) = (
            Self::repeatability(&self.left),
            Self::repeatability(&self.right),
        );
        if l == R::DefinitelyNonIdempotent || r == R::DefinitelyNonIdempotent {
            return None;
        }
        Some(l != R::MaybeNonIdempotent && r != R::MaybeNonIdempotent)
    }

    fn repeatability(expr: &Expr) -> OperandRepeatability {
        use OperandRepeatability as R;
        let root = expr.syntax().clone();
        let mut status = R::Idempotent;
        for node in std::iter::once(root.clone()).chain(root.descendants()) {
            match Self::classify_node(&node) {
                R::DefinitelyNonIdempotent => return R::DefinitelyNonIdempotent,
                R::MaybeNonIdempotent => status = R::MaybeNonIdempotent,
                R::Idempotent => {}
            }
        }
        status
    }

    fn classify_node(node: &JsSyntaxNode) -> OperandRepeatability {
        use JsSyntaxKind as K;
        use OperandRepeatability as R;
        let del = JsUnaryExpression::cast_ref(node)
            .is_some_and(|u| u.operator().ok() == Some(JsUnaryOperator::Delete));
        if matches!(
            node.kind(),
            K::JS_ASSIGNMENT_EXPRESSION
                | K::JS_PRE_UPDATE_EXPRESSION
                | K::JS_POST_UPDATE_EXPRESSION
        ) || del
        {
            return R::DefinitelyNonIdempotent;
        }
        if matches!(
            node.kind(),
            K::JS_CALL_EXPRESSION | K::JS_IMPORT_CALL_EXPRESSION | K::JS_NEW_EXPRESSION
        ) {
            return R::MaybeNonIdempotent;
        }
        R::Idempotent
    }
}

/// Builds the `Math.min(...)` / `Math.max(...)` replacement call while preserving
/// comments attached to both the comparison and the selected ternary branches.
struct ReplacementBuilder<'a> {
    cond: &'a JsConditionalExpression,
    cmp: ComparisonOperands,
}

impl ReplacementBuilder<'_> {
    fn build_replacement(&self, method: PreferredMathMethod) -> Option<Expr> {
        let test = self.cond.test().ok()?.omit_parentheses();
        let op_tok = test.as_js_binary_expression()?.operator_token().ok()?;
        let callee = Expr::JsStaticMemberExpression(make::js_static_member_expression(
            make::js_identifier_expression(make::js_reference_identifier(make::ident("Math")))
                .into(),
            make::token(T![.]),
            make::js_name(make::ident(method.as_str())).into(),
        ));
        let left_arg = self.build_arg(&self.cmp.left, None)?;
        let right_arg = self.build_arg(&self.cmp.right, Some(&op_tok))?;
        let args = make::js_call_arguments(
            make::token(T!['(']),
            make::js_call_argument_list(
                [
                    AnyJsCallArgument::AnyJsExpression(left_arg),
                    AnyJsCallArgument::AnyJsExpression(right_arg),
                ],
                [make::token_decorated_with_space(T![,])],
            ),
            make::token(T![')']),
        );
        let call = Expr::JsCallExpression(make::js_call_expression(callee, args).build());
        call.prepend_trivia_pieces(self.cond.syntax().first_leading_trivia()?.pieces())?
            .append_trivia_pieces(self.cond.syntax().last_trailing_trivia()?.pieces())
    }

    fn build_arg(&self, expr: &Expr, sep: Option<&JsSyntaxToken>) -> Option<Expr> {
        let (branch, branch_sep) = self.match_branch(expr)?;
        let cleaned = expr
            .clone()
            .trim_trivia()?
            .with_leading_trivia_pieces([])?
            .with_trailing_trivia_pieces([])?;
        let leading: TriviaPieces = [sep, Some(&branch_sep)]
            .into_iter()
            .flat_map(Self::sep_comments)
            .chain(self.comment_pieces(expr, CommentPosition::Leading))
            .chain(self.comment_pieces(&branch, CommentPosition::Leading))
            .collect();
        let trailing: TriviaPieces = self
            .comment_pieces(expr, CommentPosition::Trailing)
            .into_iter()
            .chain(self.comment_pieces(&branch, CommentPosition::Trailing))
            .collect();
        let arg = if leading.is_empty() {
            cleaned
        } else {
            cleaned.prepend_trivia_pieces(leading)?
        };
        if trailing.is_empty() {
            Some(arg)
        } else {
            arg.append_trivia_pieces(trailing)
        }
    }

    fn match_branch(&self, operand: &Expr) -> Option<(Expr, JsSyntaxToken)> {
        let op = unwrap_expression(operand.clone(), None)?;
        let cons = self.cond.consequent().ok()?;
        if is_node_equal(op.syntax(), unwrap_expression(cons.clone(), None)?.syntax()) {
            return Some((cons, self.cond.question_mark_token().ok()?));
        }
        let alt = self.cond.alternate().ok()?;
        is_node_equal(op.syntax(), unwrap_expression(alt.clone(), None)?.syntax())
            .then(|| Some((alt, self.cond.colon_token().ok()?)))?
    }

    fn comment_pieces(&self, expr: &Expr, pos: CommentPosition) -> TriviaPieces {
        let (tok, outer) = match pos {
            CommentPosition::Leading => (
                expr.syntax().first_token(),
                self.cond.syntax().first_token(),
            ),
            CommentPosition::Trailing => {
                (expr.syntax().last_token(), self.cond.syntax().last_token())
            }
        };
        let Some(tok) = tok.filter(|t| outer.as_ref() != Some(t)) else {
            return Vec::new();
        };
        let trivia = if matches!(pos, CommentPosition::Leading) {
            tok.leading_trivia()
        } else {
            tok.trailing_trivia()
        };
        trivia.pieces().filter(|p| p.is_comments()).collect()
    }

    fn sep_comments(token: Option<&JsSyntaxToken>) -> TriviaPieces {
        token
            .into_iter()
            .flat_map(|t| t.trailing_trivia().pieces().collect::<Vec<_>>())
            .filter(|piece| piece.is_comments())
            .collect()
    }
}

/// Evaluates whether ternary operands carry non-numeric syntactic or TypeScript metadata
/// (literals, `bigint`, `Date`, destructured/member property types, or `reduce` inputs)
/// where rewriting to `Math.min`/`Math.max` would coerce or break types.
#[derive(Clone, Copy)]
struct MinMaxAnalyzer<'a> {
    model: &'a SemanticModel,
}

impl MinMaxAnalyzer<'_> {
    fn is_excluded_comparison(
        &self,
        cmp: &ComparisonOperands,
        cond: &JsConditionalExpression,
    ) -> bool {
        self.is_excluded_operand(&cmp.left)
            || self.is_excluded_operand(&cmp.right)
            || self.model.scope(cond.syntax()).ancestors().any(|s| {
                s.get_binding("Math")
                    .is_some_and(|b| b.tree().declaration().is_some())
            })
    }

    fn is_excluded_operand(&self, expr: &Expr) -> bool {
        self.has_unsupported_operand(expr)
            || self
                .is_unsupported_ref(expr, MAX_RESOLUTION_DEPTH)
                .unwrap_or(false)
            || self.is_non_numeric_reduce_param(expr).unwrap_or(false)
    }

    fn has_unsupported_operand(&self, expr: &Expr) -> bool {
        unwrap_expression(expr.clone(), Some(self.model)).is_none_or(|e| {
            is_non_number_literal(&e)
                || self.contains_bigint(e.syntax(), true)
                || e.as_js_new_expression()
                    .is_some_and(|n| matches_bare_callee(n.callee(), "Date"))
        })
    }

    fn is_non_numeric_reduce_param(&self, expr: &Expr) -> Option<bool> {
        let expr = unwrap_expression(expr.clone(), Some(self.model))?;
        let binding = self
            .model
            .binding(&expr.as_js_identifier_expression()?.name().ok()?)?;
        if binding.all_writes().next().is_some() {
            return None;
        }
        let param = JsFormalParameter::cast(binding.syntax().parent()?)?;
        let params = param
            .parent::<JsParameterList>()?
            .parent::<JsParameters>()?;
        let idx = params
            .items()
            .iter()
            .position(|i| i.is_ok_and(|n| n.syntax() == param.syntax()))?;
        if idx > 1 {
            return Some(false);
        }
        let func = params.parent::<AnyJsFunction>()?;
        let call = Expr::cast_ref(func.syntax())?
            .outer_expression()?
            .parent::<JsCallArgumentList>()?
            .parent::<JsCallArguments>()?
            .parent::<JsCallExpression>()?;
        let mut args = call.arguments().ok()?.args().iter();
        let cb = args
            .next()?
            .ok()?
            .as_any_js_expression()?
            .clone()
            .omit_type_wrappers()?;
        if cb.syntax() != func.syntax() {
            return None;
        }
        let array =
            self.array_from_reduce_receiver(&reduce_member_expression(&call)?.object().ok()?)?;
        Some(match (idx, args.next()) {
            (0, Some(Ok(init))) => init
                .as_any_js_expression()
                .is_some_and(|e| self.is_non_numeric_reduce_val(e).unwrap_or(false)),
            (0, Some(Err(_))) => false,
            _ => self.has_non_numeric_elem(&array),
        })
    }

    fn array_from_reduce_receiver(&self, receiver: &Expr) -> Option<JsArrayExpression> {
        match receiver.clone().omit_type_wrappers()? {
            Expr::JsArrayExpression(array) => Some(array),
            Expr::JsIdentifierExpression(ident) => {
                let b = self.model.binding(&ident.name().ok()?)?;
                let safe = !b.is_exported()
                    && b.all_writes().next().is_none()
                    && b.all_reads()
                        .all(|r| is_reduce_receiver_read(&r.syntax()).is_some());
                safe.then(|| const_array_initializer(b.tree().declaration()?))
                    .flatten()
            }
            _ => None,
        }
    }

    fn has_non_numeric_elem(&self, arr: &JsArrayExpression) -> bool {
        arr.elements().iter().any(|el| {
            matches!(
                el,
                Ok(AnyJsArrayElement::AnyJsExpression(e))
                    if self.is_non_numeric_reduce_val(&e).unwrap_or(false)
            )
        })
    }

    fn is_non_numeric_reduce_val(&self, expr: &Expr) -> Option<bool> {
        if self.has_unsupported_operand(expr) {
            return Some(true);
        }
        let expr = unwrap_expression(expr.clone(), Some(self.model))?;
        let b = self
            .model
            .binding(&expr.as_js_identifier_expression()?.name().ok()?)?;
        b.all_writes()
            .next()
            .is_none()
            .then(|| self.is_unsupported_ref(&expr, MAX_RESOLUTION_DEPTH))
            .flatten()
    }

    /// Scans `node` for a `bigint` literal, `BigInt(...)` call, or `const` binding initialized
    /// with one, without descending into nested function bodies or call arguments.
    fn contains_bigint(&self, node: &JsSyntaxNode, follow_bindings: bool) -> bool {
        let mut preorder = node.preorder_of_kinds(BIGINT_SEARCH_KINDS);
        while let Some(event) = preorder.next() {
            let WalkEvent::Enter(cur) = event else {
                continue;
            };
            if self.node_is_bigint(&cur, follow_bindings) {
                return true;
            }
            if !JsCallExpression::can_cast(cur.kind())
                && !JsReferenceIdentifier::can_cast(cur.kind())
            {
                preorder.skip_subtree();
            }
        }
        false
    }

    fn node_is_bigint(&self, node: &JsSyntaxNode, follow_bindings: bool) -> bool {
        if JsBigintLiteralExpression::can_cast(node.kind()) {
            return true;
        }
        if let Some(call) = JsCallExpression::cast_ref(node) {
            return matches_bare_callee(call.callee(), "BigInt")
                || call
                    .callee()
                    .ok()
                    .and_then(|c| AnyJsMemberExpression::cast(c.omit_parentheses().into_syntax()))
                    .is_some_and(|m| {
                        m.member_name()
                            .is_some_and(|n| matches!(n.text(), "asIntN" | "asUintN"))
                            && matches_bare_callee(m.object(), "BigInt")
                    });
        }
        if !follow_bindings {
            return false;
        }
        JsReferenceIdentifier::cast_ref(node)
            .and_then(|r| match self.model.binding(&r)?.tree().declaration()? {
                AnyJsBindingDeclaration::JsVariableDeclarator(d) if d.declaration()?.is_const() => {
                    d.initializer()?.expression().ok()
                }
                _ => None,
            })
            .is_some_and(|init| self.contains_bigint(init.syntax(), false))
    }
}

fn const_array_initializer(decl: AnyJsBindingDeclaration) -> Option<JsArrayExpression> {
    let root = decl.parent_binding_pattern_declaration().unwrap_or(decl);
    let d = root.as_js_variable_declarator()?;
    let ok = d.declaration()?.is_const()
        && matches!(
            d.id().ok()?,
            AnyJsBindingPattern::AnyJsBinding(AnyJsBinding::JsIdentifierBinding(_))
        );
    ok.then(|| {
        d.initializer()?
            .expression()
            .ok()?
            .omit_type_wrappers()?
            .as_js_array_expression()
            .cloned()
    })?
}

fn reduce_member_expression(call: &JsCallExpression) -> Option<AnyJsMemberExpression> {
    let m = AnyJsMemberExpression::cast(call.callee().ok()?.omit_type_wrappers()?.into_syntax())?;
    matches!(m.member_name()?.text(), "reduce" | "reduceRight").then_some(m)
}

fn is_reduce_receiver_read(reference: &JsSyntaxNode) -> Option<()> {
    let id = JsIdentifierExpression::cast(reference.parent()?)?;
    let m = Expr::cast_ref(id.syntax())?
        .outer_expression()?
        .parent::<AnyJsMemberExpression>()?;
    let call = Expr::cast_ref(m.syntax())?
        .outer_expression()?
        .parent::<JsCallExpression>()?;
    let reduce = reduce_member_expression(&call)?;
    let obj = reduce.object().ok()?.omit_type_wrappers()?;
    (m.syntax() == reduce.syntax() && obj.syntax() == id.syntax()).then_some(())
}

/// Extracts the bare `JsReferenceIdentifier` of a non-generic `TsReferenceType`.
fn bare_type_ident(r: &TsReferenceType) -> Option<JsReferenceIdentifier> {
    r.type_arguments()
        .is_none()
        .then(|| r.name().ok()?.as_js_reference_identifier().cloned())?
}

/// Strips TS-only wrappers that do not change which value the ternary returns.
/// When `model` is provided, rejects assertions targeting a locally shadowed `Number` type.
fn unwrap_expression(expr: Expr, model: Option<&SemanticModel>) -> Option<Expr> {
    let is_num = |ty: &AnyTsType| {
        ty.as_ts_number_type().is_some()
            || ty
                .as_ts_reference_type()
                .and_then(bare_type_ident)
                .is_some_and(|id| {
                    model.is_none_or(|m| m.binding(&id).is_none())
                        && id
                            .value_token()
                            .ok()
                            .is_some_and(|t| t.text_trimmed() == "Number")
                })
    };
    match expr.omit_parentheses() {
        Expr::TsAsExpression(a) => {
            is_num(&a.ty().ok()?).then(|| unwrap_expression(a.expression().ok()?, model))?
        }
        Expr::TsTypeAssertionExpression(a) => {
            is_num(&a.ty().ok()?).then(|| unwrap_expression(a.expression().ok()?, model))?
        }
        Expr::TsNonNullAssertionExpression(a) => unwrap_expression(a.expression().ok()?, model),
        other => Some(other),
    }
}

/// Detects literal expressions that are clearly non-numeric (`string`, `boolean`, `null`,
/// regex, or untagged template literals).
fn is_non_number_literal(expr: &Expr) -> bool {
    let e = expr.clone().omit_parentheses();
    e.as_any_js_literal_expression()
        .is_some_and(|l| l.as_js_number_literal_expression().is_none())
        || e.as_js_template_expression()
            .is_some_and(|t| t.tag().is_none())
}

/// Matches a bare identifier expression (ignoring parentheses) against `expected`.
fn matches_bare_callee(callee: SyntaxResult<Expr>, expected: &str) -> bool {
    callee
        .ok()
        .map(Expr::omit_parentheses)
        .and_then(|e| e.as_js_identifier_expression()?.name().ok())
        .and_then(|n| n.value_token().ok())
        .is_some_and(|t| t.text_trimmed() == expected)
}
