use super::{Expr, MinMaxAnalyzer, unwrap_expression};
use crate::utils::property_key::property_key;
use biome_js_semantic::{Binding, SemanticModel};
use biome_js_syntax::{
    AnyJsArrayElement, AnyJsBindingPattern, AnyJsFunction, AnyJsLiteralExpression,
    AnyJsMemberExpression, AnyJsObjectMember, AnyJsObjectMemberName, AnyTsType,
    JsArrayBindingPatternElement, JsArrayBindingPatternElementList, JsArrayExpression,
    JsAssignmentExpression, JsAssignmentOperator, JsConditionalExpression, JsIdentifierBinding,
    JsInitializerClause, JsObjectBindingPatternProperty, JsObjectBindingPatternShorthandProperty,
    JsObjectExpression, JsReferenceIdentifier, JsSyntaxKind, JsSyntaxNode, JsUnaryExpression,
    JsUnaryOperator, JsVariableDeclarator, TsSatisfiesExpression,
    binding_ext::AnyJsBindingDeclaration,
};
use biome_rowan::{AstNode, AstSeparatedList, SyntaxResult, TextRange};
use std::borrow::Cow;
use std::cell::{Cell, RefCell};

type Decl = AnyJsBindingDeclaration;
type Ty = AnyTsType;
pub(super) type PathTarget<'a> = (&'a [AccessStep], u8);

/// Caps total binding, type, pattern, and container-read checks per operand query so
/// alias diamonds or heavily referenced containers cannot cause quadratic linting work.
const MAX_RESOLUTION_STEPS: u16 = 64;
const MAX_LITERAL_MEMBER_STEPS: u16 = 256;

/// Property or positional index step collected from destructuring patterns and member chains.
/// The boolean flag records whether a validated pattern default protects this step from `undefined`.
#[derive(Clone, PartialEq, Eq)]
pub(super) enum AccessStep {
    Prop(String, bool),
    Index(usize, bool),
}

impl AccessStep {
    /// Converts positional indices and canonical integer property keys (`"0"`, `"1"`)
    /// within ECMAScript's 32-bit array-index range (`< 2^32 - 1`) into tuple/array indices.
    pub(super) fn as_index(&self) -> Option<usize> {
        match self {
            Self::Index(idx, _) => u32::try_from(*idx)
                .ok()
                .filter(|n| *n < u32::MAX)
                .map(|_| *idx),
            Self::Prop(k, _) => k
                .parse::<u32>()
                .ok()
                .filter(|n| *n < u32::MAX && n.to_string() == *k)
                .and_then(|n| usize::try_from(n).ok()),
        }
    }

    pub(super) fn as_property_name(&self) -> Cow<'_, str> {
        match self {
            Self::Prop(k, _) => Cow::Borrowed(k.as_str()),
            Self::Index(idx, _) => Cow::Owned(idx.to_string()),
        }
    }

    pub(super) fn has_default(&self) -> bool {
        match self {
            Self::Prop(_, d) | Self::Index(_, d) => *d,
        }
    }

    pub(super) fn is_length_prop(&self) -> bool {
        matches!(self, Self::Prop(k, _) if k == "length")
    }
}

enum PatternResolution {
    Root(Decl, Vec<AccessStep>),
    Unsupported,
}

enum MemberBase {
    OptionalChain,
    Chain(Expr, Vec<AccessStep>),
}

enum LiteralLeaf {
    Expr(Expr),
    Shorthand(JsReferenceIdentifier),
}

enum LiteralLookup {
    Found(LiteralLeaf, usize),
    DefaultProtected,
    NotContainer,
    Unsafe,
}

enum StepLiteral {
    Next(LiteralLeaf),
    Terminal(LiteralLookup),
}

enum ObjectPropLookup {
    Found(LiteralLeaf),
    Absent,
    Opaque,
}

enum WriteStatus {
    CleanNoWrites,
    CleanWithWrites,
    Unsupported,
}

struct ContainerEval<'a> {
    is_container_binding: bool,
    path: &'a [AccessStep],
    depth: u8,
}

impl MinMaxAnalyzer<'_> {
    /// Traces identifier bindings and static/literal member access chains (`props.a`,
    /// `props["a"]`, `pair[0]`, destructured parameters, and destructured local variables)
    /// under a shared work budget to detect non-numeric, optional, or opaque leaf types.
    pub(super) fn is_unsupported_ref(&self, expr: &Expr, depth: u8) -> Option<bool> {
        let resolver = PathResolver {
            analyzer: self,
            remaining_steps: Cell::new(MAX_RESOLUTION_STEPS),
            remaining_member_steps: Cell::new(MAX_LITERAL_MEMBER_STEPS),
            visited_direct: RefCell::new(Vec::new()),
        };
        resolver.resolve_ref_mode(expr, (false, depth))
    }
}

pub(super) struct PathResolver<'a> {
    pub(super) analyzer: &'a MinMaxAnalyzer<'a>,
    remaining_steps: Cell<u16>,
    remaining_member_steps: Cell<u16>,
    visited_direct: RefCell<Vec<TextRange>>,
}

impl PathResolver<'_> {
    pub(super) fn consume_step(&self) -> bool {
        let Some(next) = self.remaining_steps.get().checked_sub(1) else {
            return false;
        };
        self.remaining_steps.set(next);
        true
    }

    fn consume_member_step(&self) -> bool {
        let Some(next) = self.remaining_member_steps.get().checked_sub(1) else {
            return false;
        };
        self.remaining_member_steps.set(next);
        true
    }

    pub(super) fn has_budget(&self) -> bool {
        self.remaining_steps.get() > 0
    }

    fn resolve_ref_mode(&self, expr: &Expr, mode: (bool, u8)) -> Option<bool> {
        let (nested, depth) = mode;
        let (base, steps) = match peel_member_chain(expr, self.analyzer.model)? {
            MemberBase::OptionalChain => return Some(true),
            MemberBase::Chain(base, steps) => (base, steps),
        };
        if !steps.is_empty() {
            if let Some(outcome) = self.resolve_inline_member_base(&base, (&steps, depth)) {
                return Some(outcome);
            }
        }
        let unwrapped = unwrap_expression(base, Some(self.analyzer.model))?;
        let ident = unwrapped.as_js_identifier_expression()?;
        let binding = self.analyzer.model.binding(&ident.name().ok()?)?;
        let Some(next) = depth.checked_sub(1) else {
            return Some(true);
        };
        self.eval_binding_mode(&binding, (nested, (&steps, next)))
    }

    fn resolve_inline_member_base(&self, base: &Expr, target: PathTarget<'_>) -> Option<bool> {
        let (steps, depth) = target;
        if let Expr::TsSatisfiesExpression(sat) = base {
            return Some(self.is_unsupported_satisfies_path(sat, target));
        }
        if let Some(ty) = asserted_type(base) {
            return Some(
                depth
                    .checked_sub(1)
                    .map_or(true, |n| self.is_unsupported_type_path(ty, (steps, n))),
            );
        }
        matches!(
            base,
            Expr::JsObjectExpression(_) | Expr::JsArrayExpression(_)
        )
        .then(|| {
            depth
                .checked_sub(1)
                .map_or(true, |n| self.is_unsupported_init_path(base, (steps, n)))
        })
    }

    fn eval_binding_path(&self, binding: &Binding, target: PathTarget<'_>) -> Option<bool> {
        self.eval_binding_mode(binding, (true, target))
    }

    fn eval_binding_mode(&self, binding: &Binding, spec: (bool, PathTarget<'_>)) -> Option<bool> {
        if !self.consume_step() {
            return Some(true);
        }
        let (nested, target) = spec;
        let (member_steps, depth) = target;
        let decl = binding.tree().declaration()?;
        let (root_decl, mut path) = match self.collect_pattern_path(&decl, target) {
            PatternResolution::Root(d, steps) => (d, steps),
            PatternResolution::Unsupported => return Some(true),
        };
        path.extend(member_steps.iter().cloned());
        if path.is_empty() {
            return Some(self.is_unsupported_direct_decl((binding, &root_decl), (nested, depth)));
        }
        let ctx = ContainerEval {
            is_container_binding: !member_steps.is_empty(),
            path: &path,
            depth,
        };
        Some(self.eval_container_path((binding, &root_decl), ctx))
    }

    fn eval_container_path(&self, root: (&Binding, &Decl), ctx: ContainerEval<'_>) -> bool {
        let (binding, root_decl) = root;
        if let Some(ty) = declaration_type_annotation(root_decl) {
            return self.is_unsupported_type_path(ty, (ctx.path, ctx.depth));
        }
        let is_var = matches!(root_decl, Decl::JsVariableDeclarator(_));
        let init = decl_initializer_expr(root_decl);
        if ctx.is_container_binding {
            return self.eval_direct_container(binding, (is_var, init), (ctx.path, ctx.depth));
        }
        if !self.has_no_writes_within_budget(binding) {
            return true;
        }
        match init {
            Some(expr) => self.is_unsupported_init_path(&expr, (ctx.path, ctx.depth)),
            None => is_var,
        }
    }

    fn eval_direct_container(
        &self,
        binding: &Binding,
        decl_state: (bool, Option<Expr>),
        target: PathTarget<'_>,
    ) -> bool {
        let (is_var, init) = decl_state;
        let Some(expr) = init else {
            return is_var || !self.has_no_writes_within_budget(binding);
        };
        if !self.is_trustworthy_container(binding, target.1) {
            return true;
        }
        self.is_unsupported_init_path(&expr, target)
    }

    fn has_no_writes_within_budget(&self, binding: &Binding) -> bool {
        binding
            .all_references()
            .all(|r| self.consume_step() && !r.is_write())
    }

    /// Ensures an unannotated container binding never escapes via aliasing, call arguments,
    /// exports, writes, or member mutations so its literal initializer remains authoritative.
    fn is_trustworthy_container(&self, binding: &Binding, depth: u8) -> bool {
        if binding.is_exported() {
            return false;
        }
        let origin_fn = enclosing_function_node(&binding.syntax());
        self.are_all_references_safe(binding, (origin_fn.as_ref(), (false, depth)))
    }

    fn are_all_references_safe(
        &self,
        binding: &Binding,
        spec: (Option<&JsSyntaxNode>, (bool, u8)),
    ) -> bool {
        let (origin_fn, ctx) = spec;
        binding.all_references().all(|r| {
            self.consume_step()
                && r.is_read()
                && self.is_safe_container_read((r.syntax(), origin_fn), ctx)
        })
    }

    fn is_safe_container_read(
        &self,
        read_site: (JsSyntaxNode, Option<&JsSyntaxNode>),
        ctx: (bool, u8),
    ) -> bool {
        let (start, origin_fn) = read_site;
        let (allow_scalar, depth) = ctx;
        let cur = climb_transparent_wrappers(start);
        let Some(parent) = cur.parent() else {
            return false;
        };
        if let Some(m) = AnyJsMemberExpression::cast_ref(&parent) {
            if m.object().ok().is_some_and(|o| o.syntax() == &cur) {
                let top = climb_member_chain(parent);
                return self.is_safe_forwarded_value((&top, origin_fn), depth);
            }
        }
        if allow_scalar && self.is_safe_forwarded_value((&cur, origin_fn), depth) {
            return true;
        }
        self.is_safe_declarator_rhs((&cur, origin_fn), depth)
    }

    fn is_safe_forwarded_value(
        &self,
        site: (&JsSyntaxNode, Option<&JsSyntaxNode>),
        depth: u8,
    ) -> bool {
        if !self.consume_step() {
            return false;
        }
        let (expr_node, origin_fn) = site;
        let cur = climb_transparent_wrappers(expr_node.clone());
        let Some(parent) = cur.parent() else {
            return false;
        };
        if is_terminal_safe_parent(&parent, origin_fn) {
            return true;
        }
        if let Some(cond) = JsConditionalExpression::cast_ref(&parent) {
            return self.is_safe_conditional_branch((&cond, &cur), (origin_fn, depth));
        }
        self.is_safe_declarator_rhs((&cur, origin_fn), depth)
    }

    fn is_safe_conditional_branch(
        &self,
        branch: (&JsConditionalExpression, &JsSyntaxNode),
        ctx: (Option<&JsSyntaxNode>, u8),
    ) -> bool {
        let (cond, cur) = branch;
        let (origin_fn, depth) = ctx;
        if cond.test().ok().is_some_and(|t| t.syntax() == cur) {
            return true;
        }
        let Some(next) = depth.checked_sub(1) else {
            return false;
        };
        self.is_safe_forwarded_value((cond.syntax(), origin_fn), next)
    }

    fn is_safe_declarator_rhs(
        &self,
        site: (&JsSyntaxNode, Option<&JsSyntaxNode>),
        depth: u8,
    ) -> bool {
        let (expr_node, origin_fn) = site;
        let Some(next) = depth.checked_sub(1) else {
            return false;
        };
        let Some(decl) = expr_node
            .parent()
            .and_then(JsInitializerClause::cast)
            .and_then(|init| init.parent::<JsVariableDeclarator>())
        else {
            return false;
        };
        let Ok(pattern) = decl.id() else {
            return false;
        };
        let allow_scalar = !matches!(pattern, AnyJsBindingPattern::AnyJsBinding(_));
        let mut ids = pattern
            .syntax()
            .descendants()
            .filter_map(JsIdentifierBinding::cast)
            .peekable();
        ids.peek().is_some()
            && ids.all(|id| self.is_safe_child_binding((&id, origin_fn), (allow_scalar, next)))
    }

    fn is_safe_child_binding(
        &self,
        site: (&JsIdentifierBinding, Option<&JsSyntaxNode>),
        ctx: (bool, u8),
    ) -> bool {
        if !self.consume_step() {
            return false;
        }
        let (id, origin_fn) = site;
        let range = id.syntax().text_trimmed_range();
        let Some(cb) = self.analyzer.model.as_binding_by_range(range) else {
            return false;
        };
        !cb.is_exported() && self.are_all_references_safe(&cb, (origin_fn, ctx))
    }

    /// Walks upward from a bound identifier inside nested object/array destructuring
    /// patterns until reaching the enclosing parameter or variable declarator.
    fn collect_pattern_path(&self, decl: &Decl, target: PathTarget<'_>) -> PatternResolution {
        if !is_binding_pattern_decl(decl) {
            return PatternResolution::Root(decl.clone(), Vec::new());
        }
        let mut steps = Vec::new();
        for ancestor in decl.syntax().ancestors() {
            let Some(cur) = Decl::cast_ref(&ancestor) else {
                continue;
            };
            if !is_binding_pattern_decl(&cur) {
                steps.reverse();
                return PatternResolution::Root(cur, steps);
            }
            match self.extract_pattern_step(&cur, (&steps, target)) {
                Ok(Some(step)) => steps.push(step),
                Ok(None) => {}
                Err(outcome) => return outcome,
            }
        }
        PatternResolution::Unsupported
    }

    fn extract_pattern_step(
        &self,
        decl: &Decl,
        ctx: (&[AccessStep], PathTarget<'_>),
    ) -> Result<Option<AccessStep>, PatternResolution> {
        let (inner, target) = ctx;
        let (init, step) = match decl {
            Decl::JsObjectBindingPatternShorthandProperty(p) => {
                (p.init(), shorthand_pattern_step(p))
            }
            Decl::JsObjectBindingPatternProperty(p) => (p.init(), property_pattern_step(p)),
            Decl::JsArrayBindingPatternElement(e) => (e.init(), array_pattern_step(e)),
            Decl::JsObjectBindingPatternRest(_) | Decl::JsArrayBindingPatternRestElement(_) => {
                return Err(PatternResolution::Unsupported);
            }
            _ => return Ok(None),
        };
        if !self.consume_step() || self.is_bad_pattern_default(init, (inner, target)) {
            return Err(PatternResolution::Unsupported);
        }
        step.map(Some).ok_or(PatternResolution::Unsupported)
    }

    fn is_bad_pattern_default(
        &self,
        init: Option<JsInitializerClause>,
        ctx: (&[AccessStep], PathTarget<'_>),
    ) -> bool {
        let Some(expr) = init.and_then(|c| c.expression().ok()) else {
            return false;
        };
        let (inner, (tail, depth)) = ctx;
        let Some(next) = depth.checked_sub(1) else {
            return true;
        };
        if self.is_undefined_expr(&expr, next) {
            return true;
        }
        let mut sub: Vec<AccessStep> = inner.iter().rev().cloned().collect();
        sub.extend(tail.iter().cloned());
        self.is_unsupported_init_path(&expr, (&sub, next))
    }

    /// Recognizes `undefined`, `void <expr>`, uninitialized immutable `let`/`var` bindings,
    /// and immutable bindings initialized to any of them.
    fn is_undefined_expr(&self, expr: &Expr, depth: u8) -> bool {
        let Some(stripped) = expr.clone().omit_type_wrappers() else {
            return false;
        };
        if JsUnaryExpression::cast_ref(stripped.syntax())
            .is_some_and(|u| u.operator().ok() == Some(JsUnaryOperator::Void))
        {
            return true;
        }
        stripped
            .as_js_identifier_expression()
            .and_then(|id| id.name().ok())
            .is_some_and(|name| self.is_undefined_ident(&name, depth))
    }

    fn is_undefined_ident(&self, name: &JsReferenceIdentifier, depth: u8) -> bool {
        let Some(binding) = self.analyzer.model.binding(name) else {
            return is_undefined_token(name);
        };
        if !self.has_no_writes_within_budget(&binding) {
            return false;
        }
        match binding.tree().declaration() {
            Some(Decl::JsVariableDeclarator(d)) => self.is_declarator_undefined(&d, depth),
            _ => false,
        }
    }

    fn is_undefined_leaf(&self, leaf: &LiteralLeaf, depth: u8) -> bool {
        let is_undef = match leaf {
            LiteralLeaf::Expr(e) => self.is_undefined_expr(e, depth),
            LiteralLeaf::Shorthand(id) => self.is_undefined_ident(id, depth),
        };
        is_undef && self.has_budget()
    }

    fn is_declarator_undefined(&self, decl: &JsVariableDeclarator, depth: u8) -> bool {
        let Some(clause) = decl.initializer() else {
            return !is_ambient_declarator(decl) || has_undefined_annotation(decl);
        };
        let Some(next) = depth.checked_sub(1) else {
            return false;
        };
        clause
            .expression()
            .ok()
            .is_some_and(|init| self.is_undefined_expr(&init, next))
    }

    fn is_unsupported_direct_decl(&self, root: (&Binding, &Decl), mode: (bool, u8)) -> bool {
        let (binding, decl) = root;
        let (nested, depth) = mode;
        if is_optional_uninitialized_param(decl) {
            return true;
        }
        if nested && !self.has_no_writes_within_budget(binding) {
            return true;
        }
        if let Some(ty) = declaration_type_annotation(decl) {
            return !self.is_numeric_type(&ty, depth)
                || decl_initializer_expr(decl)
                    .is_some_and(|e| self.is_direct_non_numeric_init(&e, depth));
        }
        let Some(init) = decl_initializer_expr(decl) else {
            return nested;
        };
        if self.is_direct_non_numeric_init(&init, depth) {
            return true;
        }
        self.is_unsupported_aliased_init(binding, (&init, nested, depth))
    }

    fn is_direct_non_numeric_init(&self, init: &Expr, depth: u8) -> bool {
        self.analyzer.has_unsupported_operand(init)
            || self.is_undefined_expr(init, depth)
            || !self.has_budget()
    }

    /// Resolves an unannotated binding's initializer and any reassignments under the shared step
    /// budget, requiring a proven numeric initializer whenever writes exist.
    fn is_unsupported_aliased_init(&self, binding: &Binding, ctx: (&Expr, bool, u8)) -> bool {
        let (init, nested, depth) = ctx;
        let range = binding.syntax().text_trimmed_range();
        if self.visited_direct.borrow().contains(&range) {
            return nested;
        }
        self.visited_direct.borrow_mut().push(range);
        let res = self.eval_aliased_binding(binding, (init, nested, depth));
        self.visited_direct.borrow_mut().pop();
        res
    }

    fn eval_aliased_binding(&self, binding: &Binding, ctx: (&Expr, bool, u8)) -> bool {
        let (init, nested, depth) = ctx;
        if nested {
            return self.is_unsupported_alias_rhs(init, (true, depth));
        }
        match self.scan_direct_writes(binding, depth) {
            WriteStatus::Unsupported => true,
            WriteStatus::CleanWithWrites => self.is_unsupported_alias_rhs(init, (true, depth)),
            WriteStatus::CleanNoWrites => self.is_unsupported_alias_rhs(init, (false, depth)),
        }
    }

    fn is_unsupported_alias_rhs(&self, expr: &Expr, mode: (bool, u8)) -> bool {
        let (nested, depth) = mode;
        if self.is_direct_non_numeric_init(expr, depth) {
            return true;
        }
        if let Expr::TsSatisfiesExpression(sat) = strip_parens_and_non_null(expr.clone()) {
            return self.is_unsupported_satisfies_alias(&sat, depth);
        }
        if self.is_numeric_literal_expr(expr) {
            return false;
        }
        self.resolve_ref_mode(expr, (nested, depth))
            .unwrap_or(nested)
    }

    fn is_unsupported_satisfies_alias(&self, sat: &TsSatisfiesExpression, depth: u8) -> bool {
        let Some(next) = depth.checked_sub(1) else {
            return true;
        };
        let bad_ty = sat
            .ty()
            .ok()
            .is_none_or(|ty| !self.is_numeric_type(&ty, next));
        bad_ty
            || sat
                .expression()
                .ok()
                .is_none_or(|inner| self.is_unsupported_alias_rhs(&inner, (true, next)))
    }

    fn is_unsupported_satisfies_path(
        &self,
        sat: &TsSatisfiesExpression,
        target: PathTarget<'_>,
    ) -> bool {
        let (path, depth) = target;
        let Some(next) = depth.checked_sub(1) else {
            return true;
        };
        let bad_ty = sat
            .ty()
            .ok()
            .is_none_or(|ty| self.is_unsupported_type_path(ty, (path, next)));
        bad_ty
            || sat
                .expression()
                .ok()
                .is_none_or(|inner| self.is_unsupported_init_path(&inner, (path, next)))
    }

    fn is_numeric_literal_expr(&self, expr: &Expr) -> bool {
        let Some(stripped) = unwrap_expression(expr.clone(), Some(self.analyzer.model)) else {
            return false;
        };
        if is_bare_number_literal(&stripped) {
            return true;
        }
        stripped.as_js_unary_expression().is_some_and(|u| {
            matches!(
                u.operator().ok(),
                Some(JsUnaryOperator::Plus | JsUnaryOperator::Minus)
            ) && u
                .argument()
                .ok()
                .and_then(|a| unwrap_expression(a, Some(self.analyzer.model)))
                .is_some_and(|a| is_bare_number_literal(&a))
        })
    }

    fn scan_direct_writes(&self, binding: &Binding, depth: u8) -> WriteStatus {
        binding
            .all_references()
            .try_fold(false, |saw_write, r| {
                let ok = self.consume_step()
                    && (!r.is_write() || self.is_safe_numeric_write(&r.syntax(), depth));
                ok.then_some(saw_write || r.is_write())
            })
            .map_or(WriteStatus::Unsupported, |saw_write| {
                if saw_write {
                    WriteStatus::CleanWithWrites
                } else {
                    WriteStatus::CleanNoWrites
                }
            })
    }

    fn is_safe_numeric_write(&self, node: &JsSyntaxNode, depth: u8) -> bool {
        let Some(next) = depth.checked_sub(1) else {
            return false;
        };
        let Some(assign) = node.parent().and_then(JsAssignmentExpression::cast) else {
            return false;
        };
        if !assign.left().ok().is_some_and(|l| l.syntax() == node) {
            return false;
        }
        let (Ok(op), Ok(rhs)) = (assign.operator(), assign.right()) else {
            return false;
        };
        self.is_supported_write_rhs(op, (&rhs, next))
    }

    fn is_supported_write_rhs(&self, op: JsAssignmentOperator, target: (&Expr, u8)) -> bool {
        use JsAssignmentOperator as Op;
        let (rhs, depth) = target;
        match op {
            Op::Assign | Op::AddAssign => !self.is_unsupported_alias_rhs(rhs, (true, depth)),
            Op::SubtractAssign
            | Op::TimesAssign
            | Op::SlashAssign
            | Op::RemainderAssign
            | Op::ExponentAssign => !self.is_unsupported_alias_rhs(rhs, (false, depth)),
            _ => false,
        }
    }

    fn is_unsupported_init_path(&self, init: &Expr, target: PathTarget<'_>) -> bool {
        if !self.has_budget() {
            return true;
        }
        let (path, depth) = target;
        let stripped = strip_parens_and_non_null(init.clone());
        if let Expr::TsSatisfiesExpression(sat) = &stripped {
            return self.is_unsupported_satisfies_path(sat, target);
        }
        if let Some(ty) = asserted_type(&stripped) {
            return self.is_unsupported_type_path(ty, target);
        }
        match self.resolve_literal_path(&stripped, path) {
            LiteralLookup::Found(leaf, consumed) => {
                if is_step_default_protected(path, consumed) && self.is_undefined_leaf(&leaf, depth)
                {
                    return false;
                }
                return self.is_unsupported_leaf(&leaf, (&path[consumed..], depth));
            }
            LiteralLookup::DefaultProtected => return false,
            LiteralLookup::Unsafe => return true,
            LiteralLookup::NotContainer => {}
        }
        self.follow_ref_init_path(&stripped, target)
    }

    fn follow_ref_init_path(&self, stripped: &Expr, target: PathTarget<'_>) -> bool {
        let (path, depth) = target;
        let Some(MemberBase::Chain(base, mut steps)) =
            peel_member_chain(stripped, self.analyzer.model)
        else {
            return true;
        };
        let Some(name) = base
            .as_js_identifier_expression()
            .and_then(|id| id.name().ok())
        else {
            return true;
        };
        let Some(b) = self.analyzer.model.binding(&name) else {
            return true;
        };
        let Some(next) = depth.checked_sub(1) else {
            return true;
        };
        steps.extend(path.iter().cloned());
        self.eval_binding_path(&b, (&steps, next)).unwrap_or(true)
    }

    fn is_unsupported_leaf(&self, leaf: &LiteralLeaf, target: PathTarget<'_>) -> bool {
        let (rest, depth) = target;
        match leaf {
            LiteralLeaf::Expr(e) if rest.is_empty() => {
                self.is_unsupported_alias_rhs(e, (true, depth))
            }
            LiteralLeaf::Expr(e) => depth
                .checked_sub(1)
                .map_or(true, |d| self.is_unsupported_init_path(e, (rest, d))),
            LiteralLeaf::Shorthand(id) => self.is_unsupported_shorthand_leaf(id, target),
        }
    }

    fn is_unsupported_shorthand_leaf(
        &self,
        id: &JsReferenceIdentifier,
        target: PathTarget<'_>,
    ) -> bool {
        let (rest, depth) = target;
        let Some(b) = self.analyzer.model.binding(id) else {
            return true;
        };
        let Some(next) = depth.checked_sub(1) else {
            return true;
        };
        self.eval_binding_path(&b, (rest, next)).unwrap_or(true)
    }
}

fn is_step_default_protected(path: &[AccessStep], consumed: usize) -> bool {
    consumed
        .checked_sub(1)
        .and_then(|idx| path.get(idx))
        .is_some_and(AccessStep::has_default)
}

fn is_bare_number_literal(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::AnyJsLiteralExpression(AnyJsLiteralExpression::JsNumberLiteralExpression(_))
    )
}

fn enclosing_function_node(node: &JsSyntaxNode) -> Option<JsSyntaxNode> {
    node.ancestors().find(|n| AnyJsFunction::can_cast(n.kind()))
}

fn is_undefined_token(name: &JsReferenceIdentifier) -> bool {
    name.value_token()
        .ok()
        .is_some_and(|t| t.text_trimmed() == "undefined")
}

fn is_ambient_declarator(decl: &JsVariableDeclarator) -> bool {
    decl.syntax()
        .ancestors()
        .any(|n| n.kind() == JsSyntaxKind::TS_DECLARE_STATEMENT)
}

fn has_undefined_annotation(decl: &JsVariableDeclarator) -> bool {
    decl.variable_annotation()
        .and_then(|a| a.as_ts_type_annotation()?.ty().ok())
        .is_some_and(|ty| ty.syntax().kind() == JsSyntaxKind::TS_UNDEFINED_TYPE)
}

fn climb_transparent_wrappers(mut cur: JsSyntaxNode) -> JsSyntaxNode {
    use JsSyntaxKind as K;
    while let Some(p) = cur.parent() {
        if !matches!(
            p.kind(),
            K::JS_IDENTIFIER_EXPRESSION
                | K::JS_PARENTHESIZED_EXPRESSION
                | K::TS_AS_EXPRESSION
                | K::TS_TYPE_ASSERTION_EXPRESSION
                | K::TS_NON_NULL_ASSERTION_EXPRESSION
                | K::TS_SATISFIES_EXPRESSION
        ) {
            break;
        }
        cur = p;
    }
    cur
}

fn climb_member_chain(start: JsSyntaxNode) -> JsSyntaxNode {
    let mut cur = climb_transparent_wrappers(start);
    while let Some(p) = cur.parent() {
        let is_obj = AnyJsMemberExpression::cast_ref(&p)
            .and_then(|m| m.object().ok())
            .is_some_and(|o| o.syntax() == &cur);
        if !is_obj {
            break;
        }
        cur = climb_transparent_wrappers(p);
    }
    cur
}

fn is_terminal_safe_parent(parent: &JsSyntaxNode, origin_fn: Option<&JsSyntaxNode>) -> bool {
    if is_primitive_operator_parent(parent)
        || parent.kind() == JsSyntaxKind::JS_EXPRESSION_STATEMENT
    {
        return true;
    }
    parent.kind() == JsSyntaxKind::JS_RETURN_STATEMENT
        && enclosing_function_node(parent).as_ref() == origin_fn
}

fn is_primitive_operator_parent(parent: &JsSyntaxNode) -> bool {
    if parent.kind() == JsSyntaxKind::JS_BINARY_EXPRESSION {
        return true;
    }
    JsUnaryExpression::cast_ref(parent)
        .is_some_and(|u| u.operator().ok() != Some(JsUnaryOperator::Delete))
}

fn is_binding_pattern_decl(d: &Decl) -> bool {
    matches!(
        d,
        Decl::JsArrayBindingPatternElement(_)
            | Decl::JsArrayBindingPatternRestElement(_)
            | Decl::JsObjectBindingPatternProperty(_)
            | Decl::JsObjectBindingPatternRest(_)
            | Decl::JsObjectBindingPatternShorthandProperty(_)
    )
}

fn shorthand_pattern_step(p: &JsObjectBindingPatternShorthandProperty) -> Option<AccessStep> {
    let d = p.init().is_some();
    p.identifier()
        .ok()?
        .as_js_identifier_binding()?
        .name_token()
        .ok()
        .map(|t| AccessStep::Prop(t.text_trimmed().to_string(), d))
}

fn property_pattern_step(p: &JsObjectBindingPatternProperty) -> Option<AccessStep> {
    let d = p.init().is_some();
    canonical_member_key(&p.member().ok()?).map(|k| AccessStep::Prop(k, d))
}

fn array_pattern_step(e: &JsArrayBindingPatternElement) -> Option<AccessStep> {
    let d = e.init().is_some();
    e.parent::<JsArrayBindingPatternElementList>()?
        .iter()
        .position(|i| i.is_ok_and(|n| n.syntax() == e.syntax()))
        .map(|idx| AccessStep::Index(idx, d))
}

fn decl_initializer_expr(decl: &Decl) -> Option<Expr> {
    match decl {
        Decl::JsFormalParameter(p) => p.initializer()?.expression().ok(),
        Decl::JsVariableDeclarator(d) => d.initializer()?.expression().ok(),
        _ => None,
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

fn strip_parens_and_non_null(mut expr: Expr) -> Expr {
    loop {
        match expr.omit_parentheses() {
            Expr::TsNonNullAssertionExpression(a) => {
                let Ok(inner) = a.expression() else {
                    return Expr::TsNonNullAssertionExpression(a);
                };
                expr = inner;
            }
            other => return other,
        }
    }
}

fn asserted_type(stripped: &Expr) -> Option<Ty> {
    match stripped {
        Expr::TsAsExpression(a) => a.ty().ok(),
        Expr::TsTypeAssertionExpression(a) => a.ty().ok(),
        _ => None,
    }
}

fn peel_member_chain(expr: &Expr, model: &SemanticModel) -> Option<MemberBase> {
    let mut cur = unwrap_expression(expr.clone(), Some(model))?;
    let mut steps = Vec::new();
    while let Some(m) =
        AnyJsMemberExpression::cast(strip_parens_and_non_null(cur.clone()).into_syntax())
    {
        if m.is_optional_chain() {
            return Some(MemberBase::OptionalChain);
        }
        steps.push(extract_member_step(&m)?);
        cur = strip_parens_and_non_null(m.object().ok()?);
    }
    steps.reverse();
    Some(MemberBase::Chain(cur, steps))
}

fn extract_member_step(member: &AnyJsMemberExpression) -> Option<AccessStep> {
    if let Some(name) = member.member_name() {
        return Some(AccessStep::Prop(name.text().to_string(), false));
    }
    let c = member.as_js_computed_member_expression()?;
    let mem = c.member().ok()?.omit_parentheses();
    if let Some(lit) = mem.as_any_js_literal_expression() {
        if matches!(
            lit,
            AnyJsLiteralExpression::JsNumberLiteralExpression(_)
                | AnyJsLiteralExpression::JsBigintLiteralExpression(_)
        ) {
            let tok = lit.value_token().ok()?;
            return Some(AccessStep::Prop(property_key(&tok).to_string(), false));
        }
    }
    extract_signed_number_key(&mem).map(|k| AccessStep::Prop(k, false))
}

fn extract_signed_number_key(expr: &Expr) -> Option<String> {
    let unary = expr.as_js_unary_expression()?;
    let op = unary.operator().ok()?;
    if !matches!(op, JsUnaryOperator::Plus | JsUnaryOperator::Minus) {
        return None;
    }
    let arg = unary.argument().ok()?.omit_parentheses();
    let lit = arg.as_any_js_literal_expression()?;
    let is_num = match lit {
        AnyJsLiteralExpression::JsNumberLiteralExpression(_) => true,
        AnyJsLiteralExpression::JsBigintLiteralExpression(_) => op == JsUnaryOperator::Minus,
        _ => false,
    };
    if !is_num {
        return None;
    }
    let mag = property_key(&lit.value_token().ok()?);
    let keep_unsigned = op == JsUnaryOperator::Plus || matches!(mag.text(), "0" | "NaN");
    if keep_unsigned {
        return Some(mag.to_string());
    }
    Some(format!("-{mag}"))
}

/// Normalizes static, string, numeric, and constant-computed property names into canonical
/// ECMAScript property keys using `ryu_js` formatting so `1e-7`, `0.0`, and `4294967295` match runtime keys.
pub(super) fn canonical_member_key(name: &AnyJsObjectMemberName) -> Option<String> {
    if let Some(tok) = name.name_token() {
        return Some(property_key(&tok).to_string());
    }
    let AnyJsObjectMemberName::JsComputedMemberName(c) = name else {
        return None;
    };
    extract_signed_number_key(&c.expression().ok()?.omit_parentheses())
}

fn is_optional_uninitialized_param(decl: &Decl) -> bool {
    matches!(
        decl,
        Decl::JsFormalParameter(p)
            if p.question_mark_token().is_some() && p.initializer().is_none()
    )
}

impl PathResolver<'_> {
    fn resolve_literal_path(&self, expr: &Expr, path: &[AccessStep]) -> LiteralLookup {
        if path.is_empty() {
            return LiteralLookup::Found(LiteralLeaf::Expr(expr.clone()), 0);
        }
        let mut cur = LiteralLeaf::Expr(expr.clone());
        for (idx, step) in path.iter().enumerate() {
            let LiteralLeaf::Expr(e) = cur else {
                return LiteralLookup::Found(cur, idx);
            };
            match self.step_into_literal((e, idx), step) {
                StepLiteral::Next(next) => cur = next,
                StepLiteral::Terminal(done) => return done,
            }
        }
        LiteralLookup::Found(cur, path.len())
    }

    fn step_into_literal(&self, state: (Expr, usize), step: &AccessStep) -> StepLiteral {
        let (expr, idx) = state;
        match expr.clone().omit_parentheses() {
            Expr::JsObjectExpression(o) => {
                map_member_lookup(self.find_object_prop(&o, &step.as_property_name()), step)
            }
            Expr::JsArrayExpression(a) => map_member_lookup(self.find_array_elem(&a, step), step),
            _ if idx == 0 => StepLiteral::Terminal(LiteralLookup::NotContainer),
            _ => StepLiteral::Terminal(LiteralLookup::Found(LiteralLeaf::Expr(expr), idx)),
        }
    }

    fn find_object_prop(&self, object: &JsObjectExpression, key: &str) -> ObjectPropLookup {
        let mut members = Vec::new();
        for item in object.members().iter() {
            if !self.consume_member_step() {
                return ObjectPropLookup::Opaque;
            }
            members.push(item);
        }
        for item in members.into_iter().rev() {
            let Ok(m) = item else {
                return ObjectPropLookup::Opaque;
            };
            match self.inspect_object_member(m, key) {
                ObjectPropLookup::Absent => {}
                found_or_opaque => return found_or_opaque,
            }
        }
        ObjectPropLookup::Absent
    }

    fn inspect_object_member(&self, member: AnyJsObjectMember, key: &str) -> ObjectPropLookup {
        use AnyJsObjectMember as M;
        match member {
            M::JsPropertyObjectMember(p) => {
                let Some((name, k)) = p
                    .name()
                    .ok()
                    .and_then(|n| canonical_member_key(&n).map(|k| (n, k)))
                else {
                    return ObjectPropLookup::Opaque;
                };
                if is_proto_setter(&name, &k) {
                    return ObjectPropLookup::Opaque;
                }
                if k != key {
                    return ObjectPropLookup::Absent;
                }
                p.value().ok().map_or(ObjectPropLookup::Opaque, |v| {
                    ObjectPropLookup::Found(LiteralLeaf::Expr(v))
                })
            }
            M::JsShorthandPropertyObjectMember(s) => inspect_shorthand_member(&s, key),
            M::JsSpread(sp) => sp
                .argument()
                .ok()
                .and_then(|a| a.omit_parentheses().as_js_object_expression().cloned())
                .map_or(ObjectPropLookup::Opaque, |inner| {
                    self.find_object_prop(&inner, key)
                }),
            other => inspect_callable_object_member(other, key),
        }
    }

    fn find_array_elem(&self, array: &JsArrayExpression, step: &AccessStep) -> ObjectPropLookup {
        let Some(index) = step.as_index() else {
            return ObjectPropLookup::Opaque;
        };
        for (idx, item) in array.elements().iter().enumerate() {
            if !self.consume_member_step() {
                return ObjectPropLookup::Opaque;
            }
            let Ok(el) = item else {
                return ObjectPropLookup::Opaque;
            };
            if matches!(el, AnyJsArrayElement::JsSpread(_)) {
                return ObjectPropLookup::Opaque;
            }
            if idx == index {
                return el
                    .as_any_js_expression()
                    .cloned()
                    .map_or(ObjectPropLookup::Absent, |e| {
                        ObjectPropLookup::Found(LiteralLeaf::Expr(e))
                    });
            }
        }
        ObjectPropLookup::Absent
    }
}

fn is_proto_setter(name: &AnyJsObjectMemberName, canonical_key: &str) -> bool {
    matches!(name, AnyJsObjectMemberName::JsLiteralMemberName(_)) && canonical_key == "__proto__"
}

fn is_object_prototype_key(key: &str) -> bool {
    matches!(
        key,
        "__proto__"
            | "constructor"
            | "hasOwnProperty"
            | "isPrototypeOf"
            | "propertyIsEnumerable"
            | "toLocaleString"
            | "toString"
            | "valueOf"
    )
}

fn map_member_lookup(lookup: ObjectPropLookup, step: &AccessStep) -> StepLiteral {
    match lookup {
        ObjectPropLookup::Found(leaf) => StepLiteral::Next(leaf),
        ObjectPropLookup::Absent
            if step.has_default() && !is_object_prototype_key(&step.as_property_name()) =>
        {
            StepLiteral::Terminal(LiteralLookup::DefaultProtected)
        }
        ObjectPropLookup::Absent | ObjectPropLookup::Opaque => {
            StepLiteral::Terminal(LiteralLookup::Unsafe)
        }
    }
}

fn inspect_shorthand_member(
    shorthand: &biome_js_syntax::JsShorthandPropertyObjectMember,
    key: &str,
) -> ObjectPropLookup {
    let Ok(id) = shorthand.name() else {
        return ObjectPropLookup::Opaque;
    };
    if id
        .value_token()
        .ok()
        .is_some_and(|t| t.text_trimmed() == key)
    {
        ObjectPropLookup::Found(LiteralLeaf::Shorthand(id))
    } else {
        ObjectPropLookup::Absent
    }
}

fn inspect_callable_object_member(member: AnyJsObjectMember, key: &str) -> ObjectPropLookup {
    use AnyJsObjectMember as M;
    let matches_or_dynamic = |name: SyntaxResult<AnyJsObjectMemberName>| {
        name.ok()
            .and_then(|n| canonical_member_key(&n))
            .is_none_or(|k| k == key)
    };
    let hits = match member {
        M::JsGetterObjectMember(m) => matches_or_dynamic(m.name()),
        M::JsSetterObjectMember(m) => matches_or_dynamic(m.name()),
        M::JsMethodObjectMember(m) => matches_or_dynamic(m.name()),
        _ => true,
    };
    if hits {
        ObjectPropLookup::Opaque
    } else {
        ObjectPropLookup::Absent
    }
}
