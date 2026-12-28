pub(super) use super::literal_path::canonical_member_key;
use super::literal_path::{
    LiteralLeaf, LiteralLookup, MemberBase, decode_ident_key, peel_member_chain,
};
use super::{Expr, MinMaxAnalyzer, unwrap_expression};
use biome_js_semantic::Binding;
use biome_js_syntax::{
    AnyJsBindingPattern, AnyJsFunction, AnyJsLiteralExpression, AnyJsMemberExpression, AnyTsType,
    JsArrayBindingPatternElement, JsArrayBindingPatternElementList, JsAssignmentExpression,
    JsAssignmentOperator, JsConditionalExpression, JsIdentifierBinding, JsInitializerClause,
    JsObjectBindingPatternProperty, JsObjectBindingPatternShorthandProperty, JsReferenceIdentifier,
    JsSyntaxKind, JsSyntaxNode, JsUnaryExpression, JsUnaryOperator, JsVariableDeclarator,
    TsSatisfiesExpression, binding_ext::AnyJsBindingDeclaration,
};
use biome_rowan::{AstNode, AstSeparatedList, TextRange};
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

    pub(super) fn consume_member_step(&self) -> bool {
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
            MemberBase::Unsupported => return Some(true),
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
        let is_opaque_uninit = is_uninitialized_or_import_decl(root_decl);
        let init = decl_initializer_expr(root_decl);
        if ctx.is_container_binding {
            return self.eval_direct_container(
                binding,
                (is_opaque_uninit, init),
                (ctx.path, ctx.depth),
            );
        }
        if !self.has_no_writes_within_budget(binding) {
            return true;
        }
        match init {
            Some(expr) => self.is_unsupported_init_path(&expr, (ctx.path, ctx.depth)),
            None => is_opaque_uninit,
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

    fn is_declarator_undefined(&self, decl: &JsVariableDeclarator, depth: u8) -> bool {
        let Some(clause) = decl.initializer() else {
            let ambient = decl
                .syntax()
                .ancestors()
                .any(|n| n.kind() == JsSyntaxKind::TS_DECLARE_STATEMENT);
            let undef_ann = decl
                .variable_annotation()
                .and_then(|a| a.as_ts_type_annotation()?.ty().ok())
                .is_some_and(|ty| ty.syntax().kind() == JsSyntaxKind::TS_UNDEFINED_TYPE);
            return !ambient || undef_ann;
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
        self.is_direct_non_numeric_init(&init, depth)
            || self.is_unsupported_aliased_init(binding, (&init, nested, depth))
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
        let is_num = |e: &Expr| {
            matches!(
                e,
                Expr::AnyJsLiteralExpression(AnyJsLiteralExpression::JsNumberLiteralExpression(_))
            )
        };
        let Some(stripped) = unwrap_expression(expr.clone(), Some(self.analyzer.model)) else {
            return false;
        };
        if is_num(&stripped) {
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
                .is_some_and(|a| is_num(&a))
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
                if self.is_protected_undefined_leaf(&leaf, (path, consumed, depth)) {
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

    fn is_protected_undefined_leaf(
        &self,
        leaf: &LiteralLeaf,
        ctx: (&[AccessStep], usize, u8),
    ) -> bool {
        let (path, consumed, depth) = ctx;
        let protected = consumed
            .checked_sub(1)
            .and_then(|idx| path.get(idx))
            .is_some_and(AccessStep::has_default);
        if !protected {
            return false;
        }
        let undef = match leaf {
            LiteralLeaf::Expr(e) => self.is_undefined_expr(e, depth),
            LiteralLeaf::Shorthand(id) => self.is_undefined_ident(id, depth),
        };
        undef && self.has_budget()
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

fn enclosing_function_node(node: &JsSyntaxNode) -> Option<JsSyntaxNode> {
    node.ancestors().find(|n| AnyJsFunction::can_cast(n.kind()))
}

fn is_undefined_token(name: &JsReferenceIdentifier) -> bool {
    name.value_token()
        .ok()
        .is_some_and(|t| t.text_trimmed() == "undefined")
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
    let is_prim_op = parent.kind() == JsSyntaxKind::JS_BINARY_EXPRESSION
        || JsUnaryExpression::cast_ref(parent)
            .is_some_and(|u| u.operator().ok() != Some(JsUnaryOperator::Delete));
    if is_prim_op || parent.kind() == JsSyntaxKind::JS_EXPRESSION_STATEMENT {
        return true;
    }
    parent.kind() == JsSyntaxKind::JS_RETURN_STATEMENT
        && enclosing_function_node(parent).as_ref() == origin_fn
}

fn is_optional_uninitialized_param(decl: &Decl) -> bool {
    matches!(decl, Decl::JsFormalParameter(p) if p.question_mark_token().is_some() && p.initializer().is_none())
}

fn is_binding_pattern_decl(d: &Decl) -> bool {
    use AnyJsBindingDeclaration as D;
    matches!(
        d,
        D::JsArrayBindingPatternElement(_)
            | D::JsArrayBindingPatternRestElement(_)
            | D::JsObjectBindingPatternProperty(_)
            | D::JsObjectBindingPatternRest(_)
            | D::JsObjectBindingPatternShorthandProperty(_)
    )
}

fn is_uninitialized_or_import_decl(decl: &Decl) -> bool {
    use AnyJsBindingDeclaration as D;
    matches!(
        decl,
        D::JsVariableDeclarator(_)
            | D::JsNamedImportSpecifier(_)
            | D::JsShorthandNamedImportSpecifier(_)
            | D::JsBogusNamedImportSpecifier(_)
            | D::JsDefaultImportSpecifier(_)
            | D::JsNamespaceImportSpecifier(_)
            | D::TsImportEqualsDeclaration(_)
    )
}

fn shorthand_pattern_step(p: &JsObjectBindingPatternShorthandProperty) -> Option<AccessStep> {
    let d = p.init().is_some();
    let tok = p
        .identifier()
        .ok()?
        .as_js_identifier_binding()?
        .name_token()
        .ok()?;
    decode_ident_key(tok.text_trimmed()).map(|k| AccessStep::Prop(k, d))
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

pub(super) fn strip_parens_and_non_null(mut expr: Expr) -> Expr {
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
