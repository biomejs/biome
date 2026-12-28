use crate::{JsRuleAction, services::semantic::Semantic, utils::is_node_equal};
use biome_analyze::{
    FixKind, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_factory::{make, syntax::T};
use biome_js_semantic::{Binding, SemanticModel};
use biome_js_syntax::{
    AnyJsArrayElement, AnyJsBinding, AnyJsBindingPattern, AnyJsCallArgument, AnyJsExpression,
    AnyJsFunction, AnyJsMemberExpression, AnyJsObjectMember, AnyJsObjectMemberName,
    AnyTsTupleTypeElement, AnyTsType, JsArrayBindingPatternElementList, JsArrayExpression,
    JsBigintLiteralExpression, JsBinaryOperator, JsCallArgumentList, JsCallArguments,
    JsCallExpression, JsComputedMemberAssignment, JsConditionalExpression, JsFormalParameter,
    JsIdentifierExpression, JsInitializerClause, JsLanguage, JsObjectExpression, JsParameterList,
    JsParameters, JsReferenceIdentifier, JsStaticMemberAssignment, JsSyntaxKind, JsSyntaxNode,
    JsSyntaxToken, JsUnaryExpression, JsUnaryOperator, TsInterfaceDeclaration, TsReferenceType,
    TsTupleType, TsTypeMemberList, WalkEvent, binding_ext::AnyJsBindingDeclaration,
};
use biome_rowan::{
    AstNode, AstNodeList, AstSeparatedList, BatchMutationExt, SyntaxKindSet, SyntaxResult,
    SyntaxTriviaPiece,
};
use biome_rule_options::use_math_min_max::UseMathMinMaxOptions;
use std::borrow::Cow;

type Expr = AnyJsExpression;
type Decl = AnyJsBindingDeclaration;
type Ty = AnyTsType;
type PathTarget<'a> = (&'a [AccessStep], u8);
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

/// Property or positional index step collected from destructuring patterns and member chains.
/// The boolean flag records whether a pattern default protects this step from `undefined`.
#[derive(Clone, PartialEq, Eq)]
enum AccessStep {
    Prop(String, bool),
    Index(usize, bool),
}

impl AccessStep {
    /// Converts positional indices and canonical integer property keys (`"0"`, `"1"`)
    /// into tuple/array indices while rejecting non-canonical keys (`"01"`).
    fn as_index(&self) -> Option<usize> {
        match self {
            Self::Index(idx, _) => Some(*idx),
            Self::Prop(k, _) => k.parse::<usize>().ok().filter(|n| n.to_string() == *k),
        }
    }

    fn as_property_name(&self) -> Cow<'_, str> {
        match self {
            Self::Prop(k, _) => Cow::Borrowed(k.as_str()),
            Self::Index(idx, _) => Cow::Owned(idx.to_string()),
        }
    }

    fn has_default(&self) -> bool {
        match self {
            Self::Prop(_, d) | Self::Index(_, d) => *d,
        }
    }
}

enum PatternResolution {
    Root(Decl, Vec<AccessStep>),
    KnownUnsupported,
    Unknown,
}

/// Distinguishes explicitly non-numeric or optional-undefined leaves (`Unsupported`)
/// from unresolvable external/opaque types (`Unknown`).
enum ResolvedType {
    Type(Ty),
    Unsupported,
    Unknown,
}

enum LiteralLeaf {
    Expr(Expr),
    Shorthand(JsReferenceIdentifier),
}

struct ComparisonOperands {
    operator: JsBinaryOperator,
    left: Expr,
    right: Expr,
}

impl ComparisonOperands {
    /// Extracts an ordering comparison from a ternary test (`a > b ? a : b`).
    fn extract(cond: &JsConditionalExpression) -> Option<Self> {
        use JsBinaryOperator as Op;
        let test = cond.test().ok()?.omit_parentheses();
        let bin = test.as_js_binary_expression()?;
        let operator = bin.operator().ok()?;
        let ok = matches!(
            operator,
            Op::GreaterThan | Op::GreaterThanOrEqual | Op::LessThan | Op::LessThanOrEqual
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
        let left = unwrap_expression(self.left.clone(), None)?;
        let right = unwrap_expression(self.right.clone(), None)?;
        let sel_left = is_node_equal(left.syntax(), cons.syntax())
            && is_node_equal(right.syntax(), alt.syntax());
        let sel_right = !sel_left
            && is_node_equal(left.syntax(), alt.syntax())
            && is_node_equal(right.syntax(), cons.syntax());
        (sel_left || sel_right).then_some(if sel_left == is_gt {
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
        let mutates = matches!(
            node.kind(),
            K::JS_ASSIGNMENT_EXPRESSION
                | K::JS_PRE_UPDATE_EXPRESSION
                | K::JS_POST_UPDATE_EXPRESSION
        );
        if mutates
            || JsUnaryExpression::cast_ref(node)
                .is_some_and(|u| u.operator().ok() == Some(JsUnaryOperator::Delete))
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
        let leading: TriviaPieces = Self::sep_comments(sep)
            .into_iter()
            .chain(self.comment_pieces(expr, CommentPosition::Leading))
            .chain(Self::sep_comments(Some(&branch_sep)))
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
        let ok = is_node_equal(op.syntax(), unwrap_expression(alt.clone(), None)?.syntax());
        ok.then(|| Some((alt, self.cond.colon_token().ok()?)))?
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
        let trivia = match pos {
            CommentPosition::Leading => tok.leading_trivia(),
            CommentPosition::Trailing => tok.trailing_trivia(),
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

    /// Traces identifier bindings and static/literal member access chains (`props.a`,
    /// `props["a"]`, `pair[0]`, destructured parameters, and destructured local variables)
    /// to check whether the resolved leaf property or binding has non-numeric metadata.
    fn is_unsupported_ref(&self, expr: &Expr, depth: u8) -> Option<bool> {
        let next = depth.checked_sub(1)?;
        let (ident, steps) = extract_ref_and_steps(expr)?;
        let binding = self.model.binding(&ident.name().ok()?)?;
        self.eval_binding_path(&binding, (&steps, next))
    }

    fn eval_binding_path(&self, binding: &Binding, target: PathTarget<'_>) -> Option<bool> {
        let (member_steps, depth) = target;
        let decl = binding.tree().declaration()?;
        let (root_decl, mut path) = match self.collect_pattern_path(&decl, member_steps) {
            PatternResolution::Root(d, steps) => (d, steps),
            PatternResolution::KnownUnsupported => return Some(true),
            PatternResolution::Unknown => return Some(false),
        };
        path.extend(member_steps.iter().cloned());
        if path.is_empty() {
            return Some(self.is_unsupported_direct_decl(&root_decl));
        }
        let immutable = binding.all_writes().next().is_none()
            && !binding.all_reads().any(|r| read_mutates_member(r.syntax()));
        Some(self.is_unsupported_path((&root_decl, immutable), (&path, depth)))
    }

    /// Walks upward from a bound identifier inside nested object/array destructuring
    /// patterns until reaching the enclosing parameter or variable declarator, validating
    /// defaults attached to both leaf and enclosing destructuring patterns.
    fn collect_pattern_path(&self, decl: &Decl, tail: &[AccessStep]) -> PatternResolution {
        let is_pat = |d: &Decl| {
            matches!(
                d,
                Decl::JsArrayBindingPatternElement(_)
                    | Decl::JsArrayBindingPatternRestElement(_)
                    | Decl::JsObjectBindingPatternProperty(_)
                    | Decl::JsObjectBindingPatternRest(_)
                    | Decl::JsObjectBindingPatternShorthandProperty(_)
            )
        };
        if !is_pat(decl) {
            return PatternResolution::Root(decl.clone(), Vec::new());
        }
        let mut steps = Vec::new();
        for ancestor in decl.syntax().ancestors() {
            let Some(cur) = Decl::cast_ref(&ancestor) else {
                continue;
            };
            if !is_pat(&cur) {
                steps.reverse();
                return PatternResolution::Root(cur, steps);
            }
            match self.extract_pattern_step(&cur, (&steps, tail)) {
                Ok(Some(step)) => steps.push(step),
                Ok(None) => {}
                Err(outcome) => return outcome,
            }
        }
        PatternResolution::Unknown
    }

    fn extract_pattern_step(
        &self,
        decl: &Decl,
        ctx: (&[AccessStep], &[AccessStep]),
    ) -> Result<Option<AccessStep>, PatternResolution> {
        let (inner, tail) = ctx;
        let (init, step) = match decl {
            Decl::JsObjectBindingPatternShorthandProperty(p) => {
                let d = p.init().is_some();
                let s = p
                    .identifier()
                    .ok()
                    .and_then(|b| b.as_js_identifier_binding()?.name_token().ok())
                    .map(|t| AccessStep::Prop(t.text_trimmed().to_string(), d));
                (p.init(), s)
            }
            Decl::JsObjectBindingPatternProperty(p) => {
                let d = p.init().is_some();
                let s = p
                    .member()
                    .ok()
                    .and_then(|m| m.name())
                    .map(|n| AccessStep::Prop(n.text().to_string(), d));
                (p.init(), s)
            }
            Decl::JsArrayBindingPatternElement(e) => {
                let d = e.init().is_some();
                let s = e
                    .parent::<JsArrayBindingPatternElementList>()
                    .and_then(|l| {
                        l.iter()
                            .position(|i| i.is_ok_and(|n| n.syntax() == e.syntax()))
                    })
                    .map(|idx| AccessStep::Index(idx, d));
                (e.init(), s)
            }
            Decl::JsObjectBindingPatternRest(_) | Decl::JsArrayBindingPatternRestElement(_) => {
                return Err(if !inner.is_empty() || !tail.is_empty() {
                    PatternResolution::Unknown
                } else {
                    PatternResolution::KnownUnsupported
                });
            }
            _ => return Ok(None),
        };
        if self.is_bad_pattern_default(init, (inner, tail)) {
            return Err(PatternResolution::KnownUnsupported);
        }
        step.map(Some).ok_or(PatternResolution::Unknown)
    }

    fn is_bad_pattern_default(
        &self,
        init: Option<JsInitializerClause>,
        ctx: (&[AccessStep], &[AccessStep]),
    ) -> bool {
        let Some(expr) = init.and_then(|c| c.expression().ok()) else {
            return false;
        };
        let (inner, tail) = ctx;
        if inner.is_empty() && tail.is_empty() {
            return self.has_unsupported_operand(&expr);
        }
        let mut sub: Vec<AccessStep> = inner.iter().rev().cloned().collect();
        sub.extend(tail.iter().cloned());
        self.is_unsupported_init_path(&expr, (&sub, MAX_RESOLUTION_DEPTH))
    }

    fn is_unsupported_direct_decl(&self, decl: &Decl) -> bool {
        let bad_ty = declaration_type_annotation(decl)
            .is_some_and(|ty| !self.is_numeric_type(&ty, MAX_RESOLUTION_DEPTH));
        let init = match decl {
            Decl::JsFormalParameter(p) => p.initializer(),
            Decl::JsVariableDeclarator(d) => d.initializer(),
            _ => None,
        };
        bad_ty
            || init
                .and_then(|c| c.expression().ok())
                .is_some_and(|e| self.has_unsupported_operand(&e))
    }

    /// Evaluates a non-empty property/index access path against a parameter or variable's
    /// type annotation first, falling back to its initializer only when no writes or member
    /// mutations affect the container binding.
    fn is_unsupported_path(&self, root: (&Decl, bool), target: PathTarget<'_>) -> bool {
        let (decl, immutable) = root;
        if let Some(ty) = declaration_type_annotation(decl) {
            return self.is_unsupported_type_path(ty, target);
        }
        if !immutable {
            return false;
        }
        let init = match decl {
            Decl::JsFormalParameter(p) => p.initializer(),
            Decl::JsVariableDeclarator(d) => d.initializer(),
            _ => None,
        };
        init.and_then(|c| c.expression().ok())
            .is_some_and(|e| self.is_unsupported_init_path(&e, target))
    }

    fn is_unsupported_type_path(&self, ty: Ty, target: PathTarget<'_>) -> bool {
        match self.resolve_type_at_path(ty, target) {
            ResolvedType::Type(leaf) => !self.is_numeric_type(&leaf, target.1),
            ResolvedType::Unsupported => true,
            ResolvedType::Unknown => false,
        }
    }

    fn is_unsupported_init_path(&self, init: &Expr, target: PathTarget<'_>) -> bool {
        let (path, depth) = target;
        let stripped = init.clone().omit_parentheses();
        let asserted = match &stripped {
            Expr::TsAsExpression(a) => a.ty().ok(),
            Expr::TsTypeAssertionExpression(a) => a.ty().ok(),
            _ => None,
        };
        if let Some(ty) = asserted {
            return self.is_unsupported_type_path(ty, target);
        }
        if let Some(leaf) = resolve_literal_path(&stripped, path) {
            return self.is_unsupported_leaf(&leaf, depth);
        }
        let Some((next, (id, mut steps))) =
            depth.checked_sub(1).zip(extract_ref_and_steps(&stripped))
        else {
            return false;
        };
        let Some(b) = id.name().ok().and_then(|n| self.model.binding(&n)) else {
            return false;
        };
        steps.extend(path.iter().cloned());
        self.eval_binding_path(&b, (&steps, next)).unwrap_or(false)
    }

    fn is_unsupported_leaf(&self, leaf: &LiteralLeaf, depth: u8) -> bool {
        let next = depth.checked_sub(1);
        match leaf {
            LiteralLeaf::Expr(e) => {
                self.has_unsupported_operand(e)
                    || next
                        .and_then(|d| self.is_unsupported_ref(e, d))
                        .unwrap_or(false)
            }
            LiteralLeaf::Shorthand(id) => next
                .and_then(|d| self.eval_binding_path(&self.model.binding(id)?, (&[], d)))
                .unwrap_or(false),
        }
    }

    fn resolve_type_at_path(&self, ty: Ty, target: PathTarget<'_>) -> ResolvedType {
        use ResolvedType as R;
        let (path, depth) = target;
        let ty = unwrap_type_wrappers(ty);
        let Some((step, rest)) = path.split_first() else {
            return R::Type(ty);
        };
        match ty {
            Ty::TsObjectType(o) => find_property_type(&o.members(), &step.as_property_name())
                .map_or(R::Unknown, |m| self.resolve_type_at_path(m, (rest, depth))),
            Ty::TsTupleType(t) => match find_tuple_element_type(&t, step) {
                R::Type(e) => self.resolve_type_at_path(e, (rest, depth)),
                other => other,
            },
            Ty::TsArrayType(a) if step.as_index().is_some() => a
                .element_type()
                .map_or(R::Unknown, |e| self.resolve_type_at_path(e, (rest, depth))),
            Ty::TsReferenceType(r) => depth
                .checked_sub(1)
                .map_or(R::Unknown, |n| self.resolve_ref_type_path(&r, (path, n))),
            _ => R::Unknown,
        }
    }

    fn resolve_ref_type_path(&self, r: &TsReferenceType, target: PathTarget<'_>) -> ResolvedType {
        use ResolvedType as R;
        bare_type_ident(r)
            .and_then(|id| {
                let b = self.model.binding(&id)?;
                Some((b.tree().declaration()?, b))
            })
            .map_or(R::Unknown, |(decl, b)| match decl {
                Decl::TsTypeAliasDeclaration(a) if a.type_parameters().is_none() => a
                    .ty()
                    .map_or(R::Unknown, |ty| self.resolve_type_at_path(ty, target)),
                Decl::TsInterfaceDeclaration(i) if i.type_parameters().is_none() => {
                    self.resolve_interface_path((&b, &i), target)
                }
                _ => R::Unknown,
            })
    }

    /// Searches all merged same-scope `interface` declarations and their `extends` heritage
    /// clauses so inherited or declaration-merged non-numeric properties are never missed.
    fn resolve_interface_path(
        &self,
        decl: (&Binding, &TsInterfaceDeclaration),
        target: PathTarget<'_>,
    ) -> ResolvedType {
        use ResolvedType as R;
        let ((binding, primary), (path, depth)) = (decl, target);
        let Some((step, rest)) = path.split_first() else {
            return R::Unknown;
        };
        let key = step.as_property_name();
        let blocks = self.collect_merged_interfaces(binding, primary);
        if let Some(ty) = blocks
            .iter()
            .find_map(|i| find_property_type(&i.members(), &key))
        {
            return self.resolve_type_at_path(ty, (rest, depth));
        }
        depth.checked_sub(1).map_or(R::Unknown, |next| {
            blocks
                .iter()
                .filter_map(TsInterfaceDeclaration::extends_clause)
                .flat_map(|ext| ext.types().iter().flatten())
                .find_map(|p| match self.resolve_ref_type_path(&p, (path, next)) {
                    R::Unknown => None,
                    resolved => Some(resolved),
                })
                .unwrap_or(R::Unknown)
        })
    }

    fn collect_merged_interfaces(
        &self,
        b: &Binding,
        primary: &TsInterfaceDeclaration,
    ) -> Vec<TsInterfaceDeclaration> {
        let Ok(id) = primary.id() else {
            return vec![primary.clone()];
        };
        let name = id.syntax().text_trimmed().to_string();
        let scope = self
            .model
            .scope_hoisted_to(&b.syntax())
            .or_else(|| b.scope().parent())
            .unwrap_or_else(|| b.scope());
        let merged: Vec<_> = scope
            .bindings()
            .filter_map(|c| match c.tree().declaration()? {
                Decl::TsInterfaceDeclaration(i)
                    if i.type_parameters().is_none()
                        && i.id()
                            .ok()
                            .is_some_and(|n| n.syntax().text_trimmed() == name.as_str()) =>
                {
                    Some(i)
                }
                _ => None,
            })
            .collect();
        if merged.is_empty() {
            vec![primary.clone()]
        } else {
            merged
        }
    }

    fn is_numeric_type(&self, annotation: &Ty, depth: u8) -> bool {
        let current = unwrap_type_wrappers(annotation.clone());
        if current.as_ts_number_type().is_some() {
            return true;
        }
        let Some(id) = current.as_ts_reference_type().and_then(bare_type_ident) else {
            return false;
        };
        let Some(b) = self.model.binding(&id) else {
            return id
                .value_token()
                .ok()
                .is_some_and(|t| t.text_trimmed() == "Number");
        };
        depth.checked_sub(1).is_some_and(|next| {
            matches!(b.tree().declaration(), Some(Decl::TsTypeAliasDeclaration(a))
                if a.type_parameters().is_none()
                    && a.ty().ok().is_some_and(|ty| self.is_numeric_type(&ty, next)))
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
        let member = reduce_member_expression(&call)?;
        let array = self.array_from_reduce_receiver(&member.object().ok()?)?;
        Some(match idx {
            0 => match args.next() {
                None => self.has_non_numeric_elem(&array),
                Some(Ok(init)) => init
                    .as_any_js_expression()
                    .is_some_and(|e| self.is_non_numeric_reduce_val(e).unwrap_or(false)),
                Some(Err(_)) => false,
            },
            1 => self.has_non_numeric_elem(&array),
            _ => false,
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
        arr.elements().iter().any(|el| match el {
            Ok(AnyJsArrayElement::AnyJsExpression(e)) => {
                self.is_non_numeric_reduce_val(&e).unwrap_or(false)
            }
            _ => false,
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
        if b.all_writes().next().is_some() {
            return None;
        }
        self.is_unsupported_ref(&expr, MAX_RESOLUTION_DEPTH)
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
                Decl::JsVariableDeclarator(d) if d.declaration()?.is_const() => {
                    d.initializer()?.expression().ok()
                }
                _ => None,
            })
            .is_some_and(|init| self.contains_bigint(init.syntax(), false))
    }
}

fn const_array_initializer(decl: Decl) -> Option<JsArrayExpression> {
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
    let is_num = |ty: &Ty| {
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

/// Extracts the base identifier and outer-to-inner member chain from an operand
/// such as `a`, `props.a`, `props["a"]`, `pair[0]`, or `props.nested.a`.
fn extract_ref_and_steps(expr: &Expr) -> Option<(JsIdentifierExpression, Vec<AccessStep>)> {
    let mut cur = unwrap_expression(expr.clone(), None)?;
    let mut steps = Vec::new();
    while let Some(m) = AnyJsMemberExpression::cast(cur.clone().omit_parentheses().into_syntax()) {
        steps.push(extract_member_step(&m)?);
        cur = unwrap_expression(m.object().ok()?, None)?;
    }
    let ident = cur.as_js_identifier_expression()?.clone();
    steps.reverse();
    Some((ident, steps))
}

fn extract_member_step(member: &AnyJsMemberExpression) -> Option<AccessStep> {
    if let Some(name) = member.member_name() {
        return Some(AccessStep::Prop(name.text().to_string(), false));
    }
    let c = member.as_js_computed_member_expression()?;
    if c.optional_chain_token().is_some() {
        return None;
    }
    let mem = c.member().ok()?.omit_parentheses();
    let num = mem
        .as_any_js_literal_expression()?
        .as_js_number_literal_expression()?;
    let raw = num.value_token().ok()?.text_trimmed().replace('_', "");
    let (digits, radix) = match raw.get(..2) {
        Some("0x" | "0X") => (&raw[2..], 16),
        Some("0o" | "0O") => (&raw[2..], 8),
        Some("0b" | "0B") => (&raw[2..], 2),
        _ => (raw.as_str(), 10),
    };
    let idx = usize::from_str_radix(digits, radix).ok()?;
    Some(AccessStep::Index(idx, false))
}

/// Returns `true` when walking upward from a binding read reaches a member assignment
/// or `delete` operator targeting that object (`o.a = 1`, `o["a"] = 1`, `++o.a`, `delete o.a`).
fn read_mutates_member(mut prev: JsSyntaxNode) -> bool {
    use JsSyntaxKind as K;
    while let Some(parent) = prev.parent() {
        let is_obj = |r: SyntaxResult<Expr>| r.ok().is_some_and(|o| o.syntax() == &prev);
        let mutates = JsStaticMemberAssignment::cast_ref(&parent)
            .is_some_and(|a| is_obj(a.object()))
            || JsComputedMemberAssignment::cast_ref(&parent).is_some_and(|a| is_obj(a.object()))
            || JsUnaryExpression::cast_ref(&parent)
                .is_some_and(|u| u.operator().ok() == Some(JsUnaryOperator::Delete));
        if mutates {
            return true;
        }
        let wraps = matches!(
            parent.kind(),
            K::JS_IDENTIFIER_EXPRESSION
                | K::JS_PARENTHESIZED_EXPRESSION
                | K::TS_AS_EXPRESSION
                | K::TS_TYPE_ASSERTION_EXPRESSION
                | K::TS_NON_NULL_ASSERTION_EXPRESSION
        ) || AnyJsMemberExpression::cast_ref(&parent)
            .is_some_and(|m| is_obj(m.object()));
        if !wraps {
            return false;
        }
        prev = parent;
    }
    false
}

fn unwrap_type_wrappers(mut ty: Ty) -> Ty {
    loop {
        let next = match &ty {
            Ty::TsParenthesizedType(p) => p.ty().ok(),
            Ty::TsTypeOperatorType(o)
                if o.operator_token()
                    .ok()
                    .is_some_and(|t| t.text_trimmed() == "readonly") =>
            {
                o.ty().ok()
            }
            _ => None,
        };
        let Some(inner) = next else { return ty };
        ty = inner;
    }
}

fn declaration_type_annotation(decl: &Decl) -> Option<Ty> {
    match decl {
        Decl::JsFormalParameter(p) => p.type_annotation()?.ty().ok(),
        Decl::JsVariableDeclarator(d) => {
            d.variable_annotation()?.as_ts_type_annotation()?.ty().ok()
        }
        _ => None,
    }
}

/// Walks a property/index path into inline object or array literal initializers
/// (e.g. `const { a, b } = { a: new Date(), b: new Date() }`).
fn resolve_literal_path(expr: &Expr, path: &[AccessStep]) -> Option<LiteralLeaf> {
    let mut cur = LiteralLeaf::Expr(expr.clone());
    for step in path {
        cur = match cur {
            LiteralLeaf::Expr(e) => match e.omit_parentheses() {
                Expr::JsObjectExpression(o) => find_object_prop(&o, &step.as_property_name())?,
                Expr::JsArrayExpression(a) => {
                    LiteralLeaf::Expr(find_array_elem(&a, step.as_index()?)?)
                }
                _ => return None,
            },
            LiteralLeaf::Shorthand(_) => return None,
        };
    }
    Some(cur)
}

/// Resolves the last effective definition of `key` in an object literal, stopping
/// immediately if a later spread, dynamic computed key, or accessor may overwrite it.
fn find_object_prop(object: &JsObjectExpression, key: &str) -> Option<LiteralLeaf> {
    let members: Vec<_> = object.members().iter().collect();
    for item in members.into_iter().rev() {
        let Ok(m) = item else { return None };
        if let Some(found) = inspect_object_member(m, key) {
            return found;
        }
    }
    None
}

/// Returns `Some(Some(leaf))` on match, `Some(None)` to abort lookup (overwrite hazard),
/// or `None` to keep scanning earlier properties.
fn inspect_object_member(member: AnyJsObjectMember, key: &str) -> Option<Option<LiteralLeaf>> {
    use AnyJsObjectMember as M;
    let hits = |n: SyntaxResult<AnyJsObjectMemberName>| {
        n.ok()
            .and_then(|x| x.name())
            .is_none_or(|r| r.text() == key)
    };
    match member {
        M::JsPropertyObjectMember(p) => {
            let Some(n) = p.name().ok().and_then(|x| x.name()) else {
                return Some(None);
            };
            (n.text() == key).then(|| p.value().ok().map(LiteralLeaf::Expr))
        }
        M::JsShorthandPropertyObjectMember(s) => {
            let id = s.name().ok()?;
            id.value_token()
                .ok()
                .is_some_and(|t| t.text_trimmed() == key)
                .then_some(Some(LiteralLeaf::Shorthand(id)))
        }
        M::JsGetterObjectMember(m) => hits(m.name()).then_some(None),
        M::JsSetterObjectMember(m) => hits(m.name()).then_some(None),
        M::JsMethodObjectMember(m) => hits(m.name()).then_some(None),
        M::JsSpread(_) | M::JsBogusMember(_) | M::JsMetavariable(_) => Some(None),
    }
}

fn find_array_elem(array: &JsArrayExpression, index: usize) -> Option<Expr> {
    for (idx, item) in array.elements().iter().enumerate() {
        let Ok(el) = item else { return None };
        if matches!(el, AnyJsArrayElement::JsSpread(_)) {
            return None;
        }
        if idx == index {
            return el.as_any_js_expression().cloned();
        }
    }
    None
}

fn find_property_type(members: &TsTypeMemberList, key: &str) -> Option<Ty> {
    members.iter().find_map(|m| {
        let p = m.as_ts_property_signature_type_member()?;
        let ok = p.name().ok()?.name().is_some_and(|n| n.text() == key);
        ok.then(|| p.type_annotation()?.ty().ok())?
    })
}

fn find_tuple_element_type(tuple: &TsTupleType, step: &AccessStep) -> ResolvedType {
    use AnyTsTupleTypeElement as E;
    use ResolvedType as R;
    let Some(index) = step.as_index() else {
        return R::Unknown;
    };
    for (idx, item) in tuple.elements().iter().enumerate() {
        let Ok(elem) = item else { return R::Unknown };
        match elem {
            E::TsRestTupleTypeElement(_) => return R::Unknown,
            E::TsNamedTupleTypeElement(n) if n.dotdotdot_token().is_some() => return R::Unknown,
            other if idx == index => return resolve_tuple_element(other, step.has_default()),
            _ => {}
        }
    }
    R::Unknown
}

fn resolve_tuple_element(element: AnyTsTupleTypeElement, has_default: bool) -> ResolvedType {
    use AnyTsTupleTypeElement as E;
    use ResolvedType as R;
    match element {
        E::AnyTsType(ty) => R::Type(ty),
        E::TsOptionalTupleTypeElement(o) if has_default => o.ty().map_or(R::Unknown, R::Type),
        E::TsNamedTupleTypeElement(n) if n.question_mark_token().is_none() || has_default => {
            n.ty().map_or(R::Unknown, R::Type)
        }
        E::TsOptionalTupleTypeElement(_) | E::TsNamedTupleTypeElement(_) => R::Unsupported,
        E::TsRestTupleTypeElement(_) => R::Unknown,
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
