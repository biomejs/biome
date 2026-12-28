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
    AnyJsFunction, AnyJsMemberExpression, AnyJsObjectMember, AnyTsTupleTypeElement, AnyTsType,
    AnyTsTypeMember, JsArrayBindingPatternElementList, JsArrayExpression, JsAssignmentExpression,
    JsBigintLiteralExpression, JsBinaryOperator, JsCallArgumentList, JsCallArguments,
    JsCallExpression, JsConditionalExpression, JsFormalParameter, JsIdentifierExpression,
    JsImportCallExpression, JsInitializerClause, JsLanguage, JsNewExpression, JsObjectExpression,
    JsParameterList, JsParameters, JsPostUpdateExpression, JsPreUpdateExpression,
    JsReferenceIdentifier, JsSyntaxNode, JsSyntaxToken, JsUnaryExpression, JsUnaryOperator,
    JsVariableDeclarator, TsReferenceType, TsTupleType, TsTypeMemberList, WalkEvent,
    binding_ext::AnyJsBindingDeclaration,
};
use biome_rowan::{
    AstNode, AstNodeList, AstSeparatedList, BatchMutationExt, SyntaxKindSet, SyntaxResult,
    SyntaxTriviaPiece,
};
use biome_rule_options::use_math_min_max::UseMathMinMaxOptions;

/// Bounds recursive lookup across chained bindings, type aliases, and nested patterns
/// so cyclic declarations (`const a = b; const b = a;` or `type A = B; type B = A;`) terminate.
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
        let conditional = ctx.query();
        let comparison = ComparisonOperands::extract(conditional)?;
        let analyzer = MinMaxAnalyzer { model: ctx.model() };

        if analyzer.is_excluded_comparison(&comparison, conditional) {
            return None;
        }

        let can_fix = comparison.compute_fixability()?;
        Some(UseMathMinMaxState {
            preferred_method: comparison.classify_method(conditional)?,
            can_fix,
        })
    }

    fn diagnostic(ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        let operation = match state.preferred_method {
            PreferredMathMethod::Min => "smaller",
            PreferredMathMethod::Max => "larger",
        };

        let diagnostic = RuleDiagnostic::new(
            rule_category!(),
            ctx.query().range(),
            markup! {
                "This ternary is selecting the "<Emphasis>{operation}</Emphasis>" of the same two operands, which can be simplified."
            },
        ).note(markup! {
            "Dedicated min/max functions like "<Emphasis>"Math."{state.preferred_method.as_str()}"()"</Emphasis>" are clearer and more concise for this purpose."
        });

        Some(if state.can_fix {
            diagnostic
        } else {
            diagnostic
                .note(markup! {
                    "Consider using "<Emphasis>"Math."{state.preferred_method.as_str()}"()"</Emphasis>" instead."
                })
                .note(markup! {
                    "Biome could not provide a fix because it can't guarantee that both arguments don't have side effects."
                })
        })
    }

    fn action(ctx: &RuleContext<Self>, state: &Self::State) -> Option<JsRuleAction> {
        if !state.can_fix {
            return None;
        }

        let conditional = ctx.query();
        let builder = ReplacementBuilder::try_new(conditional)?;
        let replacement = builder.build_replacement(state.preferred_method)?;

        let mut mutation = ctx.root().begin();
        mutation.replace_node_discard_trivia(
            AnyJsExpression::JsConditionalExpression(conditional.clone()),
            replacement,
        );

        Some(JsRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            ctx.metadata().applicability(),
            markup! {
                "Use "<Emphasis>"Math."{state.preferred_method.as_str()}"()"</Emphasis>" instead."
            }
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

#[derive(Clone, Copy)]
enum BranchSide {
    Consequent,
    Alternate,
}

#[derive(Clone, PartialEq, Eq)]
enum AccessStep {
    Property(String),
    Index(usize),
}

enum PatternResolution {
    Root {
        declaration: AnyJsBindingDeclaration,
        steps: Vec<AccessStep>,
    },
    KnownUnsupported,
    Unknown,
}

struct ComparisonOperands {
    operator: JsBinaryOperator,
    left: AnyJsExpression,
    right: AnyJsExpression,
}

impl ComparisonOperands {
    /// Extracts an ordering comparison from a ternary test (`a > b ? a : b`).
    fn extract(conditional: &JsConditionalExpression) -> Option<Self> {
        let test = conditional.test().ok()?.omit_parentheses();
        let binary = test.as_js_binary_expression()?;
        let operator = binary.operator().ok()?;
        let is_ordering = matches!(
            operator,
            JsBinaryOperator::GreaterThan
                | JsBinaryOperator::GreaterThanOrEqual
                | JsBinaryOperator::LessThan
                | JsBinaryOperator::LessThanOrEqual
        );
        is_ordering.then(|| {
            Some(Self {
                operator,
                left: binary.left().ok()?,
                right: binary.right().ok()?,
            })
        })?
    }

    /// Maps the comparison operator and matched ternary branches to `Math.min` or `Math.max`.
    fn classify_method(
        &self,
        conditional: &JsConditionalExpression,
    ) -> Option<PreferredMathMethod> {
        let is_greater = match self.operator {
            JsBinaryOperator::GreaterThan | JsBinaryOperator::GreaterThanOrEqual => true,
            JsBinaryOperator::LessThan | JsBinaryOperator::LessThanOrEqual => false,
            _ => return None,
        };
        let consequent = unwrap_expression(conditional.consequent().ok()?)?;
        let alternate = unwrap_expression(conditional.alternate().ok()?)?;
        let left = unwrap_expression(self.left.clone())?;
        let right = unwrap_expression(self.right.clone())?;

        let selects_left = is_node_equal(left.syntax(), consequent.syntax())
            && is_node_equal(right.syntax(), alternate.syntax());
        let selects_right = !selects_left
            && is_node_equal(left.syntax(), alternate.syntax())
            && is_node_equal(right.syntax(), consequent.syntax());
        if !selects_left && !selects_right {
            return None;
        }
        Some(if selects_left == is_greater {
            PreferredMathMethod::Max
        } else {
            PreferredMathMethod::Min
        })
    }

    /// Returns `None` when either operand mutates state, `Some(false)` when side effects
    /// cannot be ruled out, or `Some(true)` when safe to rewrite.
    fn compute_fixability(&self) -> Option<bool> {
        let left = Self::operand_repeatability(&self.left);
        let right = Self::operand_repeatability(&self.right);
        if left == OperandRepeatability::DefinitelyNonIdempotent
            || right == OperandRepeatability::DefinitelyNonIdempotent
        {
            return None;
        }
        let can_fix = left != OperandRepeatability::MaybeNonIdempotent
            && right != OperandRepeatability::MaybeNonIdempotent;
        Some(can_fix)
    }

    fn operand_repeatability(expression: &AnyJsExpression) -> OperandRepeatability {
        let root = expression.syntax().clone();
        let mut status = OperandRepeatability::Idempotent;
        for node in std::iter::once(root.clone()).chain(root.descendants()) {
            match Self::classify_syntax_node(&node) {
                OperandRepeatability::DefinitelyNonIdempotent => {
                    return OperandRepeatability::DefinitelyNonIdempotent;
                }
                OperandRepeatability::MaybeNonIdempotent => {
                    status = OperandRepeatability::MaybeNonIdempotent;
                }
                OperandRepeatability::Idempotent => {}
            }
        }
        status
    }

    fn classify_syntax_node(node: &JsSyntaxNode) -> OperandRepeatability {
        let kind = node.kind();
        let mutates = JsAssignmentExpression::can_cast(kind)
            || JsPreUpdateExpression::can_cast(kind)
            || JsPostUpdateExpression::can_cast(kind);
        if mutates
            || JsUnaryExpression::cast_ref(node)
                .is_some_and(|u| u.operator().ok() == Some(JsUnaryOperator::Delete))
        {
            return OperandRepeatability::DefinitelyNonIdempotent;
        }
        let may_invoke = JsCallExpression::can_cast(kind)
            || JsImportCallExpression::can_cast(kind)
            || JsNewExpression::can_cast(kind);
        if may_invoke {
            return OperandRepeatability::MaybeNonIdempotent;
        }
        OperandRepeatability::Idempotent
    }
}

/// Builds the `Math.min(...)` / `Math.max(...)` replacement call while preserving
/// comments attached to both the comparison and the selected ternary branches.
struct ReplacementBuilder<'a> {
    conditional: &'a JsConditionalExpression,
    comparison: ComparisonOperands,
    operator_token: JsSyntaxToken,
    consequent: AnyJsExpression,
    alternate: AnyJsExpression,
    question_mark_token: JsSyntaxToken,
    colon_token: JsSyntaxToken,
}

impl<'a> ReplacementBuilder<'a> {
    fn try_new(conditional: &'a JsConditionalExpression) -> Option<Self> {
        let comparison = ComparisonOperands::extract(conditional)?;
        let test = conditional.test().ok()?.omit_parentheses();
        let binary = test.as_js_binary_expression()?;
        Some(Self {
            conditional,
            comparison,
            operator_token: binary.operator_token().ok()?,
            consequent: conditional.consequent().ok()?,
            alternate: conditional.alternate().ok()?,
            question_mark_token: conditional.question_mark_token().ok()?,
            colon_token: conditional.colon_token().ok()?,
        })
    }

    fn build_replacement(&self, method: PreferredMathMethod) -> Option<AnyJsExpression> {
        let callee = AnyJsExpression::JsStaticMemberExpression(make::js_static_member_expression(
            make::js_identifier_expression(make::js_reference_identifier(make::ident("Math")))
                .into(),
            make::token(T![.]),
            make::js_name(make::ident(method.as_str())).into(),
        ));
        let left_arg = self.build_argument(&self.comparison.left, None)?;
        let right_arg = self.build_argument(&self.comparison.right, Some(&self.operator_token))?;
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
        let call =
            AnyJsExpression::JsCallExpression(make::js_call_expression(callee, args).build());
        call.prepend_trivia_pieces(self.conditional.syntax().first_leading_trivia()?.pieces())?
            .append_trivia_pieces(self.conditional.syntax().last_trailing_trivia()?.pieces())
    }

    fn build_argument(
        &self,
        condition_expression: &AnyJsExpression,
        condition_separator: Option<&JsSyntaxToken>,
    ) -> Option<AnyJsExpression> {
        let (branch_expression, branch_separator) = match self.match_branch(condition_expression)? {
            BranchSide::Consequent => (&self.consequent, &self.question_mark_token),
            BranchSide::Alternate => (&self.alternate, &self.colon_token),
        };
        let cleaned = condition_expression
            .clone()
            .trim_trivia()?
            .with_leading_trivia_pieces([])?
            .with_trailing_trivia_pieces([])?;

        let leading: Vec<_> = Self::separator_comments(condition_separator)
            .into_iter()
            .chain(self.comment_pieces(condition_expression, CommentPosition::Leading))
            .chain(Self::separator_comments(Some(branch_separator)))
            .chain(self.comment_pieces(branch_expression, CommentPosition::Leading))
            .collect();
        let trailing: Vec<_> = self
            .comment_pieces(condition_expression, CommentPosition::Trailing)
            .into_iter()
            .chain(self.comment_pieces(branch_expression, CommentPosition::Trailing))
            .collect();

        let with_leading = if leading.is_empty() {
            cleaned
        } else {
            cleaned.prepend_trivia_pieces(leading)?
        };
        if trailing.is_empty() {
            Some(with_leading)
        } else {
            with_leading.append_trivia_pieces(trailing)
        }
    }

    fn match_branch(&self, operand: &AnyJsExpression) -> Option<BranchSide> {
        let operand = unwrap_expression(operand.clone())?;
        let consequent = unwrap_expression(self.consequent.clone())?;
        if is_node_equal(operand.syntax(), consequent.syntax()) {
            return Some(BranchSide::Consequent);
        }
        let alternate = unwrap_expression(self.alternate.clone())?;
        is_node_equal(operand.syntax(), alternate.syntax()).then_some(BranchSide::Alternate)
    }

    fn comment_pieces(
        &self,
        expression: &AnyJsExpression,
        position: CommentPosition,
    ) -> Vec<SyntaxTriviaPiece<JsLanguage>> {
        let (token, outer) = match position {
            CommentPosition::Leading => (
                expression.syntax().first_token(),
                self.conditional.syntax().first_token(),
            ),
            CommentPosition::Trailing => (
                expression.syntax().last_token(),
                self.conditional.syntax().last_token(),
            ),
        };
        let Some(token) = token else {
            return Vec::new();
        };
        if outer.is_some_and(|edge| edge == token) {
            return Vec::new();
        }
        let trivia = match position {
            CommentPosition::Leading => token.leading_trivia(),
            CommentPosition::Trailing => token.trailing_trivia(),
        };
        trivia.pieces().filter(|p| p.is_comments()).collect()
    }

    fn separator_comments(token: Option<&JsSyntaxToken>) -> Vec<SyntaxTriviaPiece<JsLanguage>> {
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

impl<'a> MinMaxAnalyzer<'a> {
    fn is_excluded_comparison(
        &self,
        comparison: &ComparisonOperands,
        conditional: &JsConditionalExpression,
    ) -> bool {
        if self.is_excluded_operand(&comparison.left) || self.is_excluded_operand(&comparison.right)
        {
            return true;
        }
        self.model
            .scope(conditional.syntax())
            .ancestors()
            .any(|scope| {
                scope
                    .get_binding("Math")
                    .is_some_and(|b| b.tree().declaration().is_some())
            })
    }

    fn is_excluded_operand(&self, expression: &AnyJsExpression) -> bool {
        if self.has_unsupported_operand(expression) {
            return true;
        }
        if self
            .has_unsupported_reference_operand(expression, MAX_RESOLUTION_DEPTH)
            .unwrap_or(false)
        {
            return true;
        }
        self.has_non_numeric_reduce_parameter(expression)
            .unwrap_or(false)
    }

    fn has_unsupported_operand(&self, expression: &AnyJsExpression) -> bool {
        unwrap_expression(expression.clone()).is_none_or(|expr| {
            is_non_number_literal(&expr)
                || self.contains_bigint(expr.syntax(), true)
                || is_date_construction(&expr)
        })
    }

    /// Traces identifier bindings and static/literal member access chains (`props.a`,
    /// `props["a"]`, destructured parameters, and destructured local variables) to
    /// check whether the resolved leaf property or binding has non-numeric metadata.
    fn has_unsupported_reference_operand(
        &self,
        expression: &AnyJsExpression,
        depth: u8,
    ) -> Option<bool> {
        let next_depth = depth.checked_sub(1)?;
        let (identifier, member_steps) = extract_reference_and_member_steps(expression)?;
        let binding = self.model.binding(&identifier.name().ok()?)?;
        let declaration = binding.tree().declaration()?;

        let (root_decl, mut path) =
            match self.collect_binding_pattern_path(&declaration, !member_steps.is_empty()) {
                PatternResolution::Root { declaration, steps } => (declaration, steps),
                PatternResolution::KnownUnsupported => return Some(true),
                PatternResolution::Unknown => return Some(false),
            };
        path.extend(member_steps);

        if path.is_empty() {
            return Some(self.direct_declaration_is_unsupported(&root_decl));
        }

        let is_immutable = binding.all_writes().next().is_none();
        Some(self.resolved_path_is_unsupported((&root_decl, is_immutable), (&path, next_depth)))
    }

    /// Walks upward from a bound identifier inside nested object/array destructuring
    /// patterns until reaching the enclosing parameter or variable declarator.
    fn collect_binding_pattern_path(
        &self,
        declaration: &AnyJsBindingDeclaration,
        has_trailing_members: bool,
    ) -> PatternResolution {
        if !is_binding_pattern_declaration(declaration) {
            return PatternResolution::Root {
                declaration: declaration.clone(),
                steps: Vec::new(),
            };
        }
        let mut steps = Vec::new();
        for ancestor in declaration.syntax().ancestors() {
            let Some(decl) = AnyJsBindingDeclaration::cast_ref(&ancestor) else {
                continue;
            };
            if !is_binding_pattern_declaration(&decl) {
                steps.reverse();
                return PatternResolution::Root {
                    declaration: decl,
                    steps,
                };
            }
            match self.extract_pattern_step(&decl, has_trailing_members) {
                Ok(Some(step)) => steps.push(step),
                Ok(None) => {}
                Err(outcome) => return outcome,
            }
        }
        PatternResolution::Unknown
    }

    fn extract_pattern_step(
        &self,
        decl: &AnyJsBindingDeclaration,
        has_trailing_members: bool,
    ) -> Result<Option<AccessStep>, PatternResolution> {
        let (init, step) = match decl {
            AnyJsBindingDeclaration::JsObjectBindingPatternShorthandProperty(prop) => {
                let key = prop
                    .identifier()
                    .ok()
                    .and_then(|b| b.as_js_identifier_binding().cloned())
                    .and_then(|id| id.name_token().ok())
                    .map(|t| AccessStep::Property(t.text_trimmed().to_string()));
                (prop.init(), key)
            }
            AnyJsBindingDeclaration::JsObjectBindingPatternProperty(prop) => {
                let key = prop
                    .member()
                    .ok()
                    .and_then(|m| m.name())
                    .map(|n| AccessStep::Property(n.text().to_string()));
                (prop.init(), key)
            }
            AnyJsBindingDeclaration::JsArrayBindingPatternElement(elem) => {
                let idx = elem
                    .parent::<JsArrayBindingPatternElementList>()
                    .and_then(|list| {
                        list.iter()
                            .position(|item| item.is_ok_and(|i| i.syntax() == elem.syntax()))
                    })
                    .map(AccessStep::Index);
                (elem.init(), idx)
            }
            AnyJsBindingDeclaration::JsObjectBindingPatternRest(_)
            | AnyJsBindingDeclaration::JsArrayBindingPatternRestElement(_) => {
                return Err(if has_trailing_members {
                    PatternResolution::Unknown
                } else {
                    PatternResolution::KnownUnsupported
                });
            }
            _ => return Ok(None),
        };
        if self.is_non_numeric_initializer(init) {
            return Err(PatternResolution::KnownUnsupported);
        }
        step.map(Some).ok_or(PatternResolution::Unknown)
    }

    fn direct_declaration_is_unsupported(&self, declaration: &AnyJsBindingDeclaration) -> bool {
        let has_non_numeric_type = declaration_type_annotation(declaration)
            .is_some_and(|ty| !self.is_supported_numeric_type(&ty, MAX_RESOLUTION_DEPTH));
        let init = match declaration {
            AnyJsBindingDeclaration::JsFormalParameter(param) => param.initializer(),
            AnyJsBindingDeclaration::JsVariableDeclarator(decl) => decl.initializer(),
            _ => None,
        };
        has_non_numeric_type || self.is_non_numeric_initializer(init)
    }

    /// Evaluates a non-empty property/index access path against a parameter or variable's
    /// type annotation first, falling back to its initializer expression when unannotated.
    fn resolved_path_is_unsupported(
        &self,
        root: (&AnyJsBindingDeclaration, bool),
        target: (&[AccessStep], u8),
    ) -> bool {
        let (declaration, is_immutable) = root;
        let (path, depth) = target;

        if let Some(container_ty) = declaration_type_annotation(declaration) {
            return self
                .resolve_type_at_path(container_ty, path, depth)
                .is_some_and(|leaf_ty| !self.is_supported_numeric_type(&leaf_ty, depth));
        }

        let is_const = matches!(
            declaration,
            AnyJsBindingDeclaration::JsVariableDeclarator(d)
                if d.declaration().is_some_and(|var| var.is_const())
        );
        if !is_const && !is_immutable {
            return false;
        }
        let Some(initializer) = declaration_initializer(declaration) else {
            return false;
        };
        self.initializer_path_is_unsupported(&initializer, path, depth)
    }

    fn initializer_path_is_unsupported(
        &self,
        initializer: &AnyJsExpression,
        path: &[AccessStep],
        depth: u8,
    ) -> bool {
        let asserted_ty = match initializer.clone().omit_parentheses() {
            AnyJsExpression::TsAsExpression(a) => a.ty().ok(),
            AnyJsExpression::TsTypeAssertionExpression(a) => a.ty().ok(),
            _ => None,
        };
        if let Some(ty) = asserted_ty {
            return self
                .resolve_type_at_path(ty, path, depth)
                .is_some_and(|leaf_ty| !self.is_supported_numeric_type(&leaf_ty, depth));
        }

        let stripped = initializer.clone().omit_parentheses();
        if let Some(leaf_expr) = resolve_literal_container_path(&stripped, path) {
            return self.has_unsupported_operand(&leaf_expr)
                || depth
                    .checked_sub(1)
                    .and_then(|next| self.has_unsupported_reference_operand(&leaf_expr, next))
                    .unwrap_or(false);
        }

        let Some(next_depth) = depth.checked_sub(1) else {
            return false;
        };
        self.follow_reference_initializer(&stripped, path, next_depth)
    }

    fn follow_reference_initializer(
        &self,
        initializer: &AnyJsExpression,
        trailing_path: &[AccessStep],
        depth: u8,
    ) -> bool {
        let Some((identifier, init_members)) = extract_reference_and_member_steps(initializer)
        else {
            return false;
        };
        let Some(binding) = identifier
            .name()
            .ok()
            .and_then(|name| self.model.binding(&name))
        else {
            return false;
        };
        let Some(declaration) = binding.tree().declaration() else {
            return false;
        };
        let (root_decl, mut combined) = match self.collect_binding_pattern_path(&declaration, true)
        {
            PatternResolution::Root { declaration, steps } => (declaration, steps),
            PatternResolution::KnownUnsupported => return true,
            PatternResolution::Unknown => return false,
        };
        combined.extend(init_members);
        combined.extend(trailing_path.iter().cloned());

        let is_immutable = binding.all_writes().next().is_none();
        self.resolved_path_is_unsupported((&root_decl, is_immutable), (&combined, depth))
    }

    fn resolve_type_at_path(
        &self,
        mut ty: AnyTsType,
        path: &[AccessStep],
        depth: u8,
    ) -> Option<AnyTsType> {
        while let AnyTsType::TsParenthesizedType(paren) = ty {
            ty = paren.ty().ok()?;
        }
        let Some((step, rest)) = path.split_first() else {
            return Some(ty);
        };

        match ty {
            AnyTsType::TsObjectType(object_ty) => {
                let AccessStep::Property(key) = step else {
                    return None;
                };
                let member_ty = find_property_type(&object_ty.members(), key)?;
                self.resolve_type_at_path(member_ty, rest, depth)
            }
            AnyTsType::TsTupleType(tuple_ty) => {
                let AccessStep::Index(index) = *step else {
                    return None;
                };
                let elem_ty = find_tuple_element_type(&tuple_ty, index)?;
                self.resolve_type_at_path(elem_ty, rest, depth)
            }
            AnyTsType::TsReferenceType(reference) => {
                self.resolve_referenced_type_path(&reference, path, depth.checked_sub(1)?)
            }
            _ => None,
        }
    }

    fn resolve_referenced_type_path(
        &self,
        reference: &TsReferenceType,
        path: &[AccessStep],
        depth: u8,
    ) -> Option<AnyTsType> {
        let ref_id = reference.name().ok()?.as_js_reference_identifier()?.clone();
        match self.model.binding(&ref_id)?.tree().declaration()? {
            AnyJsBindingDeclaration::TsTypeAliasDeclaration(alias)
                if alias.type_parameters().is_none() =>
            {
                self.resolve_type_at_path(alias.ty().ok()?, path, depth)
            }
            AnyJsBindingDeclaration::TsInterfaceDeclaration(interface)
                if interface.type_parameters().is_none() =>
            {
                let (AccessStep::Property(key), rest) = path.split_first()? else {
                    return None;
                };
                let member_ty = find_property_type(&interface.members(), key)?;
                self.resolve_type_at_path(member_ty, rest, depth)
            }
            _ => None,
        }
    }

    fn is_supported_numeric_type(&self, annotation: &AnyTsType, depth: u8) -> bool {
        let mut current = annotation.clone();
        while let AnyTsType::TsParenthesizedType(paren) = current {
            let Ok(inner) = paren.ty() else {
                return false;
            };
            current = inner;
        }
        if is_supported_numeric_annotation(&current) {
            return true;
        }
        let Some(next_depth) = depth.checked_sub(1) else {
            return false;
        };
        let Some(aliased) = self.resolve_non_generic_alias(&current) else {
            return false;
        };
        self.is_supported_numeric_type(&aliased, next_depth)
    }

    fn resolve_non_generic_alias(&self, ty: &AnyTsType) -> Option<AnyTsType> {
        let ref_id = ty
            .as_ts_reference_type()?
            .name()
            .ok()?
            .as_js_reference_identifier()?
            .clone();
        let AnyJsBindingDeclaration::TsTypeAliasDeclaration(alias) =
            self.model.binding(&ref_id)?.tree().declaration()?
        else {
            return None;
        };
        alias.type_parameters().is_none().then(|| alias.ty().ok())?
    }

    fn is_non_numeric_initializer(&self, initializer: Option<JsInitializerClause>) -> bool {
        initializer
            .and_then(|clause| clause.expression().ok())
            .is_some_and(|expr| {
                is_non_number_literal(&expr)
                    || self.contains_bigint(expr.syntax(), true)
                    || is_date_construction(&expr)
            })
    }

    fn has_non_numeric_reduce_parameter(&self, expression: &AnyJsExpression) -> Option<bool> {
        let expression = unwrap_expression(expression.clone())?;
        let binding = self
            .model
            .binding(&expression.as_js_identifier_expression()?.name().ok()?)?;
        if binding.all_writes().next().is_some() {
            return None;
        }
        let parameter = JsFormalParameter::cast(binding.syntax().parent()?)?;
        let parameters = parameter
            .parent::<JsParameterList>()?
            .parent::<JsParameters>()?;
        let index = parameters
            .items()
            .iter()
            .position(|item| item.is_ok_and(|i| i.syntax() == parameter.syntax()))?;
        if index > 1 {
            return Some(false);
        }

        let function = parameters.parent::<AnyJsFunction>()?;
        let call = AnyJsExpression::cast_ref(function.syntax())?
            .outer_expression()?
            .parent::<JsCallArgumentList>()?
            .parent::<JsCallArguments>()?
            .parent::<JsCallExpression>()?;
        let mut args = call.arguments().ok()?.args().iter();
        let callback = args
            .next()?
            .ok()?
            .as_any_js_expression()?
            .clone()
            .omit_type_wrappers()?;
        if callback.syntax() != function.syntax() {
            return None;
        }

        let member = reduce_member_expression(&call)?;
        let array = self.array_from_reduce_receiver(&member.object().ok()?)?;
        Some(match index {
            0 => match args.next() {
                None => self.array_has_known_non_numeric_element(&array),
                Some(Ok(init)) => init
                    .as_any_js_expression()
                    .is_some_and(|e| self.has_non_numeric_reduction_value(e).unwrap_or(false)),
                Some(Err(_)) => false,
            },
            1 => self.array_has_known_non_numeric_element(&array),
            _ => false,
        })
    }

    fn array_from_reduce_receiver(&self, receiver: &AnyJsExpression) -> Option<JsArrayExpression> {
        let receiver = receiver.clone().omit_type_wrappers()?;
        if let AnyJsExpression::JsArrayExpression(array) = receiver {
            return Some(array);
        }
        let AnyJsExpression::JsIdentifierExpression(identifier) = receiver else {
            return None;
        };
        let binding = self.model.binding(&identifier.name().ok()?)?;
        let is_safe_receiver = !binding.is_exported()
            && binding.all_writes().next().is_none()
            && binding
                .all_reads()
                .all(|read| is_reduce_receiver_read(&read.syntax()).is_some());
        is_safe_receiver
            .then(|| const_array_from_declaration(binding.tree().declaration()?))
            .flatten()
    }

    fn array_has_known_non_numeric_element(&self, array: &JsArrayExpression) -> bool {
        array.elements().iter().any(|element| match element {
            Ok(AnyJsArrayElement::AnyJsExpression(expression)) => self
                .has_non_numeric_reduction_value(&expression)
                .unwrap_or(false),
            _ => false,
        })
    }

    fn has_non_numeric_reduction_value(&self, expression: &AnyJsExpression) -> Option<bool> {
        if self.has_unsupported_operand(expression) {
            return Some(true);
        }
        let expression = unwrap_expression(expression.clone())?;
        let binding = self
            .model
            .binding(&expression.as_js_identifier_expression()?.name().ok()?)?;
        if binding.all_writes().next().is_some() {
            return None;
        }
        self.has_unsupported_reference_operand(&expression, MAX_RESOLUTION_DEPTH)
    }

    /// Scans `node` for a `bigint` literal, `BigInt(...)` call, or `const` binding initialized
    /// with one, without descending into nested function bodies or call arguments.
    fn contains_bigint(&self, node: &JsSyntaxNode, follow_bindings: bool) -> bool {
        let mut preorder = node.preorder_of_kinds(BIGINT_SEARCH_KINDS);
        while let Some(event) = preorder.next() {
            let WalkEvent::Enter(current) = event else {
                continue;
            };
            if self.node_is_bigint(&current, follow_bindings) {
                return true;
            }
            if !JsCallExpression::can_cast(current.kind())
                && !JsReferenceIdentifier::can_cast(current.kind())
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
            return matches_bare_callee_name(call.callee(), "BigInt")
                || is_bigint_method_call(&call);
        }
        if !follow_bindings {
            return false;
        }
        JsReferenceIdentifier::cast_ref(node)
            .and_then(|reference| self.const_initializer(&reference))
            .is_some_and(|init| self.contains_bigint(init.syntax(), false))
    }

    fn const_initializer(&self, reference: &JsReferenceIdentifier) -> Option<AnyJsExpression> {
        let AnyJsBindingDeclaration::JsVariableDeclarator(declarator) =
            self.model.binding(reference)?.tree().declaration()?
        else {
            return None;
        };
        if !declarator.declaration()?.is_const() {
            return None;
        }
        declarator.initializer()?.expression().ok()
    }
}

fn reduce_member_expression(call: &JsCallExpression) -> Option<AnyJsMemberExpression> {
    let member =
        AnyJsMemberExpression::cast(call.callee().ok()?.omit_type_wrappers()?.into_syntax())?;
    matches!(member.member_name()?.text(), "reduce" | "reduceRight").then_some(member)
}

fn const_array_from_declaration(declaration: AnyJsBindingDeclaration) -> Option<JsArrayExpression> {
    let root = declaration
        .parent_binding_pattern_declaration()
        .unwrap_or(declaration);
    let AnyJsBindingDeclaration::JsVariableDeclarator(declarator) = root else {
        return None;
    };
    let is_plain_ident = matches!(
        declarator.id().ok()?,
        AnyJsBindingPattern::AnyJsBinding(AnyJsBinding::JsIdentifierBinding(_))
    );
    (is_plain_ident && declarator.declaration()?.is_const())
        .then(|| {
            declarator
                .initializer()?
                .expression()
                .ok()?
                .omit_type_wrappers()?
                .as_js_array_expression()
                .cloned()
        })
        .flatten()
}

fn is_reduce_receiver_read(reference: &JsSyntaxNode) -> Option<()> {
    let identifier = JsIdentifierExpression::cast(reference.parent()?)?;
    let member = AnyJsExpression::cast_ref(identifier.syntax())?
        .outer_expression()?
        .parent::<AnyJsMemberExpression>()?;
    let call = AnyJsExpression::cast_ref(member.syntax())?
        .outer_expression()?
        .parent::<JsCallExpression>()?;
    let reduce_member = reduce_member_expression(&call)?;
    let object = reduce_member.object().ok()?.omit_type_wrappers()?;
    (member.syntax() == reduce_member.syntax() && object.syntax() == identifier.syntax())
        .then_some(())
}

/// Strips TS-only wrappers that do not change which value the ternary returns.
/// Returning `None` rejects assertions like `as string` where `Math.min`/`Math.max` is unsafe.
fn unwrap_expression(expression: AnyJsExpression) -> Option<AnyJsExpression> {
    match expression.omit_parentheses() {
        AnyJsExpression::TsAsExpression(assertion) => {
            is_supported_numeric_annotation(&assertion.ty().ok()?)
                .then(|| unwrap_expression(assertion.expression().ok()?))?
        }
        AnyJsExpression::TsTypeAssertionExpression(assertion) => {
            is_supported_numeric_annotation(&assertion.ty().ok()?)
                .then(|| unwrap_expression(assertion.expression().ok()?))?
        }
        AnyJsExpression::TsNonNullAssertionExpression(assertion) => {
            unwrap_expression(assertion.expression().ok()?)
        }
        expression => Some(expression),
    }
}

/// Extracts the base identifier and outer-to-inner member chain from an operand
/// such as `a`, `props.a`, `props["a"]`, or `props.nested.a`.
fn extract_reference_and_member_steps(
    expression: &AnyJsExpression,
) -> Option<(JsIdentifierExpression, Vec<AccessStep>)> {
    let mut current = unwrap_expression(expression.clone())?;
    let mut reversed_steps = Vec::new();
    while let Some(member) =
        AnyJsMemberExpression::cast(current.clone().omit_parentheses().into_syntax())
    {
        let name = member.member_name()?;
        reversed_steps.push(AccessStep::Property(name.text().to_string()));
        current = unwrap_expression(member.object().ok()?)?;
    }
    let identifier = current.as_js_identifier_expression()?.clone();
    reversed_steps.reverse();
    Some((identifier, reversed_steps))
}

fn is_binding_pattern_declaration(declaration: &AnyJsBindingDeclaration) -> bool {
    matches!(
        declaration,
        AnyJsBindingDeclaration::JsArrayBindingPatternElement(_)
            | AnyJsBindingDeclaration::JsArrayBindingPatternRestElement(_)
            | AnyJsBindingDeclaration::JsObjectBindingPatternProperty(_)
            | AnyJsBindingDeclaration::JsObjectBindingPatternRest(_)
            | AnyJsBindingDeclaration::JsObjectBindingPatternShorthandProperty(_)
    )
}

fn declaration_type_annotation(declaration: &AnyJsBindingDeclaration) -> Option<AnyTsType> {
    match declaration {
        AnyJsBindingDeclaration::JsFormalParameter(param) => param.type_annotation()?.ty().ok(),
        AnyJsBindingDeclaration::JsVariableDeclarator(decl) => decl
            .variable_annotation()?
            .as_ts_type_annotation()?
            .ty()
            .ok(),
        _ => None,
    }
}

fn declaration_initializer(declaration: &AnyJsBindingDeclaration) -> Option<AnyJsExpression> {
    match declaration {
        AnyJsBindingDeclaration::JsFormalParameter(param) => param.initializer()?.expression().ok(),
        AnyJsBindingDeclaration::JsVariableDeclarator(decl) => {
            decl.initializer()?.expression().ok()
        }
        _ => None,
    }
}

/// Walks a property/index path into inline object or array literal initializers
/// (e.g. `const { a, b } = { a: new Date(), b: new Date() }`).
fn resolve_literal_container_path(
    expression: &AnyJsExpression,
    path: &[AccessStep],
) -> Option<AnyJsExpression> {
    let mut current = expression.clone();
    for step in path {
        current = match (current.omit_parentheses(), step) {
            (AnyJsExpression::JsObjectExpression(obj), AccessStep::Property(key)) => {
                find_object_literal_property(&obj, key)?
            }
            (AnyJsExpression::JsArrayExpression(arr), AccessStep::Index(index)) => {
                find_array_literal_element(&arr, *index)?
            }
            _ => return None,
        };
    }
    Some(current)
}

fn find_object_literal_property(object: &JsObjectExpression, key: &str) -> Option<AnyJsExpression> {
    for member in object.members().iter().flatten() {
        let AnyJsObjectMember::JsPropertyObjectMember(prop) = member else {
            continue;
        };
        if prop
            .name()
            .ok()
            .and_then(|n| n.name())
            .is_some_and(|n| n.text() == key)
        {
            return prop.value().ok();
        }
    }
    None
}

fn find_array_literal_element(array: &JsArrayExpression, index: usize) -> Option<AnyJsExpression> {
    for (idx, element) in array.elements().iter().enumerate() {
        let Ok(element) = element else {
            return None;
        };
        if matches!(element, AnyJsArrayElement::JsSpread(_)) {
            return None;
        }
        if idx == index {
            return element.as_any_js_expression().cloned();
        }
    }
    None
}

fn find_property_type(members: &TsTypeMemberList, key: &str) -> Option<AnyTsType> {
    for member in members.iter() {
        let AnyTsTypeMember::TsPropertySignatureTypeMember(prop) = member else {
            continue;
        };
        if prop
            .name()
            .ok()
            .and_then(|n| n.name())
            .is_some_and(|n| n.text() == key)
        {
            return prop.type_annotation()?.ty().ok();
        }
    }
    None
}

fn find_tuple_element_type(tuple: &TsTupleType, index: usize) -> Option<AnyTsType> {
    for (idx, element) in tuple.elements().iter().enumerate() {
        let Ok(element) = element else {
            return None;
        };
        let is_rest = match &element {
            AnyTsTupleTypeElement::TsRestTupleTypeElement(_) => true,
            AnyTsTupleTypeElement::TsNamedTupleTypeElement(named) => {
                named.dotdotdot_token().is_some()
            }
            _ => false,
        };
        if is_rest {
            return None;
        }
        if idx == index {
            return match element {
                AnyTsTupleTypeElement::AnyTsType(ty) => Some(ty),
                AnyTsTupleTypeElement::TsNamedTupleTypeElement(named) => named.ty().ok(),
                AnyTsTupleTypeElement::TsOptionalTupleTypeElement(opt) => opt.ty().ok(),
                AnyTsTupleTypeElement::TsRestTupleTypeElement(_) => None,
            };
        }
    }
    None
}

/// Returns `true` for `number` and `Number` annotations, matching the heuristic of the
/// upstream ESLint rule without requiring full cross-file type inference.
fn is_supported_numeric_annotation(annotation: &AnyTsType) -> bool {
    annotation.as_ts_number_type().is_some()
        || annotation
            .as_ts_reference_type()
            .and_then(|reference| reference.name().ok())
            .is_some_and(|name| name.syntax().text_trimmed() == "Number")
}

/// Returns `true` for `BigInt.asIntN(...)` or `BigInt.asUintN(...)` calls.
fn is_bigint_method_call(call: &JsCallExpression) -> bool {
    call.callee()
        .ok()
        .and_then(|callee| AnyJsMemberExpression::cast(callee.omit_parentheses().into_syntax()))
        .is_some_and(|member| {
            member
                .member_name()
                .is_some_and(|name| matches!(name.text(), "asIntN" | "asUintN"))
                && matches_bare_callee_name(member.object(), "BigInt")
        })
}

/// Detects literal expressions that are clearly non-numeric (`string`, `boolean`, `null`,
/// regex, or untagged template literals).
fn is_non_number_literal(expression: &AnyJsExpression) -> bool {
    let expression = expression.clone().omit_parentheses();
    expression
        .as_any_js_literal_expression()
        .is_some_and(|literal| literal.as_js_number_literal_expression().is_none())
        || expression
            .as_js_template_expression()
            .is_some_and(|template| template.tag().is_none())
}

/// Returns `true` when `expression` constructs a `Date` (`new Date(...)`).
fn is_date_construction(expression: &AnyJsExpression) -> bool {
    expression
        .as_js_new_expression()
        .is_some_and(|new_expression| matches_bare_callee_name(new_expression.callee(), "Date"))
}

/// Matches a bare identifier expression (ignoring parentheses) against `expected`.
fn matches_bare_callee_name(callee: SyntaxResult<AnyJsExpression>, expected: &str) -> bool {
    callee
        .ok()
        .map(|expr| expr.omit_parentheses())
        .and_then(|expr| expr.as_js_identifier_expression().cloned())
        .and_then(|ident| ident.name().ok())
        .and_then(|name| name.value_token().ok())
        .is_some_and(|token| token.text_trimmed() == expected)
}
