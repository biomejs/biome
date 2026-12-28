use super::{Expr, MinMaxAnalyzer, bare_type_ident, unwrap_expression};
use biome_js_semantic::Binding;
use biome_js_syntax::{
    AnyJsArrayElement, AnyJsMemberExpression, AnyJsObjectMember, AnyJsObjectMemberName,
    AnyTsTupleTypeElement, AnyTsType, JsArrayBindingPatternElementList, JsArrayExpression,
    JsComputedMemberAssignment, JsIdentifierExpression, JsInitializerClause,
    JsNumberLiteralExpression, JsObjectExpression, JsReferenceIdentifier, JsStaticMemberAssignment,
    JsSyntaxKind, JsSyntaxNode, JsUnaryExpression, JsUnaryOperator, TsInterfaceDeclaration,
    TsReferenceType, TsTupleType, TsTypeMemberList, binding_ext::AnyJsBindingDeclaration,
    numbers::parse_js_number,
};
use biome_rowan::{AstNode, AstNodeList, AstSeparatedList, SyntaxResult};
use std::borrow::Cow;
use std::cell::Cell;

type Decl = AnyJsBindingDeclaration;
type Ty = AnyTsType;
type PathTarget<'a> = (&'a [AccessStep], u8);

/// Caps total binding/type hops across sibling union and intersection branches so
/// deeply nested alias diamonds cannot cause exponential linting work.
const MAX_RESOLUTION_STEPS: u16 = 64;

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

/// Distinguishes optional leaves (overridable by required members in intersections)
/// from definitely non-numeric leaves (`Unsupported`) and opaque external types (`Unknown`).
enum ResolvedType {
    Type(Ty),
    Optional,
    Unsupported,
    Unknown,
}

enum LiteralLeaf {
    Expr(Expr),
    Shorthand(JsReferenceIdentifier),
}

impl MinMaxAnalyzer<'_> {
    /// Traces identifier bindings and static/literal member access chains (`props.a`,
    /// `props["a"]`, `pair[0]`, destructured parameters, and destructured local variables)
    /// under a shared work budget to detect non-numeric or optional leaf types.
    pub(super) fn is_unsupported_ref(&self, expr: &Expr, depth: u8) -> Option<bool> {
        let resolver = PathResolver {
            analyzer: self,
            remaining_steps: Cell::new(MAX_RESOLUTION_STEPS),
        };
        resolver.resolve_ref(expr, depth)
    }
}

struct PathResolver<'a> {
    analyzer: &'a MinMaxAnalyzer<'a>,
    remaining_steps: Cell<u16>,
}

impl PathResolver<'_> {
    fn consume_step(&self) -> bool {
        let Some(next) = self.remaining_steps.get().checked_sub(1) else {
            return false;
        };
        self.remaining_steps.set(next);
        true
    }

    fn has_budget(&self) -> bool {
        self.remaining_steps.get() > 0
    }

    fn resolve_ref(&self, expr: &Expr, depth: u8) -> Option<bool> {
        let next = depth.checked_sub(1)?;
        let (ident, steps) = extract_ref_and_steps(expr)?;
        let binding = self.analyzer.model.binding(&ident.name().ok()?)?;
        self.eval_binding_path(&binding, (&steps, next))
    }

    fn eval_binding_path(&self, binding: &Binding, target: PathTarget<'_>) -> Option<bool> {
        if !self.consume_step() {
            return None;
        }
        let (member_steps, depth) = target;
        let decl = binding.tree().declaration()?;
        let (root_decl, mut path) = match self.collect_pattern_path(&decl, target) {
            PatternResolution::Root(d, steps) => (d, steps),
            PatternResolution::KnownUnsupported => return Some(true),
            PatternResolution::Unknown => return Some(false),
        };
        path.extend(member_steps.iter().cloned());
        if path.is_empty() {
            return Some(self.is_unsupported_direct_decl(&root_decl, depth));
        }
        let immutable = binding.all_writes().next().is_none()
            && !binding.all_reads().any(|r| read_mutates_member(r.syntax()));
        Some(self.is_unsupported_path((&root_decl, immutable), (&path, depth)))
    }

    /// Walks upward from a bound identifier inside nested object/array destructuring
    /// patterns until reaching the enclosing parameter or variable declarator, validating
    /// defaults attached to both leaf and enclosing destructuring patterns.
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
        PatternResolution::Unknown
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
                return Err(rest_pattern_outcome(inner, target.0));
            }
            _ => return Ok(None),
        };
        if self.is_bad_pattern_default(init, (inner, target)) {
            return Err(PatternResolution::KnownUnsupported);
        }
        step.map(Some).ok_or(PatternResolution::Unknown)
    }

    /// Evaluates leaf and enclosing destructuring defaults under the caller's remaining
    /// depth budget so self-referential patterns (`{ a = a }`, `{ nested: { a } = a }`)
    /// terminate cleanly without restarting recursion depth.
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
            return false;
        };
        let mut sub: Vec<AccessStep> = inner.iter().rev().cloned().collect();
        sub.extend(tail.iter().cloned());
        if sub.is_empty() && self.is_undefined_expr(&expr, next) {
            return true;
        }
        self.is_unsupported_init_path(&expr, (&sub, next))
    }

    /// Recognizes bare `undefined`, `void <expr>`, and immutable bindings initialized
    /// to either so optional defaults like `a = void 0` never count as numeric fallbacks.
    fn is_undefined_expr(&self, expr: &Expr, depth: u8) -> bool {
        let stripped = expr.clone().omit_parentheses();
        if JsUnaryExpression::cast_ref(stripped.syntax())
            .is_some_and(|u| u.operator().ok() == Some(JsUnaryOperator::Void))
        {
            return true;
        }
        let Some(name) = stripped
            .as_js_identifier_expression()
            .and_then(|id| id.name().ok())
        else {
            return false;
        };
        let Some(binding) = self.analyzer.model.binding(&name) else {
            return name
                .value_token()
                .ok()
                .is_some_and(|t| t.text_trimmed() == "undefined");
        };
        if binding.all_writes().next().is_some() {
            return false;
        }
        let Some(next) = depth.checked_sub(1) else {
            return false;
        };
        match binding.tree().declaration() {
            Some(Decl::JsVariableDeclarator(d)) => d
                .initializer()
                .and_then(|c| c.expression().ok())
                .is_some_and(|init| self.is_undefined_expr(&init, next)),
            _ => false,
        }
    }

    fn is_unsupported_direct_decl(&self, decl: &Decl, depth: u8) -> bool {
        let bad_ty =
            declaration_type_annotation(decl).is_some_and(|ty| !self.is_numeric_type(&ty, depth));
        bad_ty
            || decl_initializer_expr(decl)
                .is_some_and(|e| self.analyzer.has_unsupported_operand(&e))
    }

    /// Evaluates a non-empty property/index access path against a parameter or variable's
    /// type annotation first, falling back to its initializer only when no writes or member
    /// mutations affect the container binding.
    fn is_unsupported_path(&self, root: (&Decl, bool), target: PathTarget<'_>) -> bool {
        let (decl, immutable) = root;
        if let Some(ty) = declaration_type_annotation(decl) {
            return self.is_unsupported_type_path(ty, target);
        }
        immutable
            && decl_initializer_expr(decl)
                .is_some_and(|e| self.is_unsupported_init_path(&e, target))
    }

    fn is_unsupported_type_path(&self, ty: Ty, target: PathTarget<'_>) -> bool {
        match self.resolve_type_at_path(ty, target) {
            ResolvedType::Type(leaf) => !self.is_numeric_type(&leaf, target.1),
            ResolvedType::Optional | ResolvedType::Unsupported => true,
            ResolvedType::Unknown => false,
        }
    }

    fn is_unsupported_init_path(&self, init: &Expr, target: PathTarget<'_>) -> bool {
        let (path, depth) = target;
        let stripped = init.clone().omit_parentheses();
        if let Some(ty) = asserted_type(&stripped) {
            return self.is_unsupported_type_path(ty, target);
        }
        if let Some((leaf, consumed)) = resolve_literal_path(&stripped, path) {
            return self.is_unsupported_leaf(&leaf, (&path[consumed..], depth));
        }
        let Some((next, (id, mut steps))) =
            depth.checked_sub(1).zip(extract_ref_and_steps(&stripped))
        else {
            return false;
        };
        let Some(b) = id.name().ok().and_then(|n| self.analyzer.model.binding(&n)) else {
            return false;
        };
        steps.extend(path.iter().cloned());
        self.eval_binding_path(&b, (&steps, next)).unwrap_or(false)
    }

    fn is_unsupported_leaf(&self, leaf: &LiteralLeaf, target: PathTarget<'_>) -> bool {
        let (rest, depth) = target;
        let next = depth.checked_sub(1);
        match leaf {
            LiteralLeaf::Expr(e) if rest.is_empty() => {
                self.analyzer.has_unsupported_operand(e)
                    || next.and_then(|d| self.resolve_ref(e, d)).unwrap_or(false)
            }
            LiteralLeaf::Expr(e) => {
                next.is_some_and(|d| self.is_unsupported_init_path(e, (rest, d)))
            }
            LiteralLeaf::Shorthand(id) => next
                .and_then(|d| {
                    let b = self.analyzer.model.binding(id)?;
                    self.eval_binding_path(&b, (rest, d))
                })
                .unwrap_or(false),
        }
    }

    fn resolve_type_at_path(&self, ty: Ty, target: PathTarget<'_>) -> ResolvedType {
        use ResolvedType as R;
        if !self.consume_step() {
            return R::Unknown;
        }
        let (path, depth) = target;
        let ty = unwrap_type_wrappers(ty);
        let Some((step, rest)) = path.split_first() else {
            return R::Type(ty);
        };
        match ty {
            Ty::TsObjectType(o) => match find_property_type(&o.members(), step) {
                R::Type(m) => self.resolve_type_at_path(m, (rest, depth)),
                other => other,
            },
            Ty::TsTupleType(t) => self.resolve_tuple_path(&t, target),
            Ty::TsArrayType(a) if step.as_index().is_some() => a
                .element_type()
                .map_or(R::Unknown, |e| self.resolve_type_at_path(e, (rest, depth))),
            Ty::TsUnionType(u) => self.resolve_union_members(u.types().iter().flatten(), target),
            Ty::TsIntersectionType(i) => {
                self.resolve_intersection_members(i.types().iter().flatten(), target)
            }
            Ty::TsReferenceType(r) => depth
                .checked_sub(1)
                .map_or(R::Unknown, |n| self.resolve_ref_type_path(&r, (path, n))),
            _ => R::Unknown,
        }
    }

    /// Resolves tuple elements including trailing or interior rest elements (`[...Date[]]`,
    /// `[...dates: Date[]]`, `[...number[], Date]`) under the shared work budget.
    fn resolve_tuple_path(&self, tuple: &TsTupleType, target: PathTarget<'_>) -> ResolvedType {
        use ResolvedType as R;
        let (path, depth) = target;
        let Some((step, rest)) = path.split_first() else {
            return R::Unknown;
        };
        let Some(index) = step.as_index() else {
            return R::Unknown;
        };
        let elements: Vec<_> = tuple.elements().iter().collect();
        for (idx, item) in elements.iter().enumerate() {
            let Ok(elem) = item else { return R::Unknown };
            if let Some(rest_ty) = rest_tuple_inner_type(elem) {
                let tail = &elements[idx + 1..];
                return self.resolve_rest_tuple((rest_ty, tail), (index - idx, step, rest, depth));
            }
            if idx == index {
                return match resolve_tuple_element(elem.clone(), step.has_default()) {
                    R::Type(ty) => self.resolve_type_at_path(ty, (rest, depth)),
                    other => other,
                };
            }
        }
        R::Unknown
    }

    fn resolve_rest_tuple(
        &self,
        spec: (Ty, &[SyntaxResult<AnyTsTupleTypeElement>]),
        ctx: (usize, &AccessStep, &[AccessStep], u8),
    ) -> ResolvedType {
        use ResolvedType as R;
        let (rest_ty, tail) = spec;
        let (offset, step, rest, depth) = ctx;
        let Some(next) = depth.checked_sub(1) else {
            return R::Unknown;
        };
        let mut shifted = Vec::with_capacity(rest.len() + 1);
        shifted.push(AccessStep::Index(offset, step.has_default()));
        shifted.extend(rest.iter().cloned());
        if tail.is_empty() {
            return self.resolve_type_at_path(rest_ty, (&shifted, next));
        }
        self.fold_rest_with_tail((rest_ty, tail), ((&shifted, rest), next))
    }

    fn fold_rest_with_tail(
        &self,
        spec: (Ty, &[SyntaxResult<AnyTsTupleTypeElement>]),
        ctx: ((&[AccessStep], &[AccessStep]), u8),
    ) -> ResolvedType {
        use ResolvedType as R;
        let (rest_ty, tail) = spec;
        let ((shifted, rest), depth) = ctx;
        let mut state = UnionAcc::default();
        if let Some(early) = state.push(self.eval_leaf_outcome(rest_ty, (shifted, depth))) {
            return early;
        }
        for item in tail {
            if !self.has_budget() {
                return R::Unknown;
            }
            let Ok(elem) = item else { return R::Unknown };
            let outcome = match resolve_tuple_element(elem.clone(), false) {
                R::Type(ty) => self.eval_leaf_outcome(ty, (rest, depth)),
                other => other,
            };
            if let Some(early) = state.push(outcome) {
                return early;
            }
        }
        state.finish()
    }

    /// Evaluates union variants lazily so the first non-numeric/optional branch or
    /// exhausted step budget aborts immediately.
    fn resolve_union_members(
        &self,
        members: impl Iterator<Item = Ty>,
        target: PathTarget<'_>,
    ) -> ResolvedType {
        let (path, depth) = target;
        let Some(next) = depth.checked_sub(1) else {
            return ResolvedType::Unknown;
        };
        let mut state = UnionAcc::default();
        for member in members {
            if !self.has_budget() {
                return ResolvedType::Unknown;
            }
            if let Some(early) = state.push(self.eval_leaf_outcome(member, (path, next))) {
                return early;
            }
        }
        state.finish()
    }

    /// Evaluates intersection constituents lazily; any non-numeric leaf fails closed,
    /// while a required numeric member overrides an optional sibling.
    fn resolve_intersection_members(
        &self,
        members: impl Iterator<Item = Ty>,
        target: PathTarget<'_>,
    ) -> ResolvedType {
        use ResolvedType as R;
        let (path, depth) = target;
        let Some(next) = depth.checked_sub(1) else {
            return R::Unknown;
        };
        let (mut first_num, mut has_opt) = (None, false);
        for member in members {
            if !self.has_budget() {
                return R::Unknown;
            }
            match self.eval_leaf_outcome(member, (path, next)) {
                R::Unsupported => return R::Unsupported,
                R::Optional => has_opt = true,
                R::Type(t) => {
                    first_num.get_or_insert(t);
                }
                R::Unknown => {}
            }
        }
        first_num.map_or(if has_opt { R::Optional } else { R::Unknown }, R::Type)
    }

    fn eval_leaf_outcome(&self, ty: Ty, target: PathTarget<'_>) -> ResolvedType {
        match self.resolve_type_at_path(ty, target) {
            ResolvedType::Type(leaf) if !self.is_numeric_type(&leaf, target.1) => {
                ResolvedType::Unsupported
            }
            other => other,
        }
    }

    fn resolve_ref_type_path(&self, r: &TsReferenceType, target: PathTarget<'_>) -> ResolvedType {
        use ResolvedType as R;
        if !self.consume_step() {
            return R::Unknown;
        }
        if let Some(elem) = self.builtin_array_element(r) {
            return self.resolve_builtin_array_path(elem, target);
        }
        bare_type_ident(r)
            .and_then(|id| {
                let b = self.analyzer.model.binding(&id)?;
                Some((b.tree().declaration()?, b))
            })
            .map_or(R::Unknown, |(decl, b)| {
                self.resolve_local_type_decl((&b, decl), target)
            })
    }

    fn resolve_builtin_array_path(&self, elem: Ty, target: PathTarget<'_>) -> ResolvedType {
        let Some((step, rest)) = target.0.split_first() else {
            return ResolvedType::Unknown;
        };
        step.as_index().map_or(ResolvedType::Unknown, |_| {
            self.resolve_type_at_path(elem, (rest, target.1))
        })
    }

    fn resolve_local_type_decl(
        &self,
        decl: (&Binding, Decl),
        target: PathTarget<'_>,
    ) -> ResolvedType {
        use ResolvedType as R;
        let (b, d) = decl;
        match d {
            Decl::TsTypeAliasDeclaration(a) if a.type_parameters().is_none() => a
                .ty()
                .map_or(R::Unknown, |ty| self.resolve_type_at_path(ty, target)),
            Decl::TsInterfaceDeclaration(i) if i.type_parameters().is_none() => {
                self.resolve_interface_path((b, &i), target)
            }
            _ => R::Unknown,
        }
    }

    fn builtin_array_element(&self, r: &TsReferenceType) -> Option<Ty> {
        let id = r.name().ok()?.as_js_reference_identifier()?.clone();
        let name = id.value_token().ok()?;
        let is_builtin = self.analyzer.model.binding(&id).is_none()
            && matches!(name.text_trimmed(), "Array" | "ReadonlyArray");
        if !is_builtin {
            return None;
        }
        let mut args = r.type_arguments()?.ts_type_argument_list().iter();
        let elem = args.next()?.ok()?;
        args.next().is_none().then_some(elem)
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
        let blocks = self.collect_merged_interfaces(binding, primary);
        match resolve_own_interface_step(&blocks, step) {
            R::Type(ty) => self.resolve_type_at_path(ty, (rest, depth)),
            R::Unknown => self.resolve_inherited_interface_path(&blocks, target),
            other => other,
        }
    }

    fn resolve_inherited_interface_path(
        &self,
        blocks: &[TsInterfaceDeclaration],
        target: PathTarget<'_>,
    ) -> ResolvedType {
        use ResolvedType as R;
        let (path, depth) = target;
        let Some(next) = depth.checked_sub(1) else {
            return R::Unknown;
        };
        blocks
            .iter()
            .filter_map(TsInterfaceDeclaration::extends_clause)
            .flat_map(|ext| ext.types().iter().flatten())
            .find_map(|p| {
                if !self.has_budget() {
                    return None;
                }
                match self.resolve_ref_type_path(&p, (path, next)) {
                    R::Unknown => None,
                    resolved => Some(resolved),
                }
            })
            .unwrap_or(R::Unknown)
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
            .analyzer
            .model
            .scope_hoisted_to(&b.syntax())
            .or_else(|| b.scope().parent())
            .unwrap_or_else(|| b.scope());
        let merged: Vec<_> = scope
            .bindings()
            .filter_map(|c| {
                let Decl::TsInterfaceDeclaration(i) = c.tree().declaration()? else {
                    return None;
                };
                let same_name = i
                    .id()
                    .ok()
                    .is_some_and(|n| n.syntax().text_trimmed() == name.as_str());
                (i.type_parameters().is_none() && same_name).then_some(i)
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
        let Some(b) = self.analyzer.model.binding(&id) else {
            return id
                .value_token()
                .ok()
                .is_some_and(|t| t.text_trimmed() == "Number");
        };
        if !self.consume_step() {
            return false;
        }
        let Some(next) = depth.checked_sub(1) else {
            return false;
        };
        let Some(Decl::TsTypeAliasDeclaration(a)) = b.tree().declaration() else {
            return false;
        };
        a.type_parameters().is_none() && a.ty().ok().is_some_and(|t| self.is_numeric_type(&t, next))
    }
}

struct UnionAcc {
    saw_any: bool,
    all_num: bool,
    first_num: Option<Ty>,
}

impl Default for UnionAcc {
    fn default() -> Self {
        Self {
            saw_any: false,
            all_num: true,
            first_num: None,
        }
    }
}

impl UnionAcc {
    fn push(&mut self, outcome: ResolvedType) -> Option<ResolvedType> {
        self.saw_any = true;
        match outcome {
            ResolvedType::Unsupported | ResolvedType::Optional => Some(ResolvedType::Unsupported),
            ResolvedType::Type(t) => {
                self.first_num.get_or_insert(t);
                None
            }
            ResolvedType::Unknown => {
                self.all_num = false;
                None
            }
        }
    }

    fn finish(self) -> ResolvedType {
        if self.saw_any && self.all_num {
            self.first_num
                .map_or(ResolvedType::Unknown, ResolvedType::Type)
        } else {
            ResolvedType::Unknown
        }
    }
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

fn shorthand_pattern_step(
    p: &biome_js_syntax::JsObjectBindingPatternShorthandProperty,
) -> Option<AccessStep> {
    let d = p.init().is_some();
    p.identifier()
        .ok()?
        .as_js_identifier_binding()?
        .name_token()
        .ok()
        .map(|t| AccessStep::Prop(t.text_trimmed().to_string(), d))
}

fn property_pattern_step(
    p: &biome_js_syntax::JsObjectBindingPatternProperty,
) -> Option<AccessStep> {
    let d = p.init().is_some();
    p.member()
        .ok()?
        .name()
        .map(|n| AccessStep::Prop(n.text().to_string(), d))
}

fn array_pattern_step(e: &biome_js_syntax::JsArrayBindingPatternElement) -> Option<AccessStep> {
    let d = e.init().is_some();
    e.parent::<JsArrayBindingPatternElementList>()?
        .iter()
        .position(|i| i.is_ok_and(|n| n.syntax() == e.syntax()))
        .map(|idx| AccessStep::Index(idx, d))
}

fn rest_pattern_outcome(inner: &[AccessStep], tail: &[AccessStep]) -> PatternResolution {
    if !inner.is_empty() || !tail.is_empty() {
        PatternResolution::Unknown
    } else {
        PatternResolution::KnownUnsupported
    }
}

fn decl_initializer_expr(decl: &Decl) -> Option<Expr> {
    match decl {
        Decl::JsFormalParameter(p) => p.initializer()?.expression().ok(),
        Decl::JsVariableDeclarator(d) => d.initializer()?.expression().ok(),
        _ => None,
    }
}

fn asserted_type(stripped: &Expr) -> Option<Ty> {
    match stripped {
        Expr::TsAsExpression(a) => a.ty().ok(),
        Expr::TsTypeAssertionExpression(a) => a.ty().ok(),
        _ => None,
    }
}

/// Extracts the base identifier and outer-to-inner member chain from an operand
/// such as `a`, `props.a`, `props["a"]`, `pair[0]`, `pair[0.0]`, or `props.nested.a`.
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
    Some(AccessStep::Index(parse_js_array_index(num)?, false))
}

/// Normalizes finite non-negative integral JS numeric literals (`0`, `0.0`, `0e0`, `0x1`,
/// `1_0`) into canonical array/tuple indices while rejecting fractional or out-of-range values.
fn parse_js_array_index(num: &JsNumberLiteralExpression) -> Option<usize> {
    let value = parse_js_number(num.value_token().ok()?.text_trimmed())?;
    let in_bounds =
        value.is_finite() && !value.is_sign_negative() && value <= f64::from(u32::MAX - 1);
    let is_integral = value.trunc().to_bits() == value.to_bits();
    (in_bounds && is_integral)
        .then(|| usize::try_from(value as u32).ok())
        .flatten()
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

/// Walks a property/index path into inline object or array literal initializers,
/// returning the resolved leaf and the number of path steps consumed so shorthand or
/// identifier leaves keep their remaining access suffix for follow-up resolution.
fn resolve_literal_path(expr: &Expr, path: &[AccessStep]) -> Option<(LiteralLeaf, usize)> {
    let mut cur = LiteralLeaf::Expr(expr.clone());
    for (idx, step) in path.iter().enumerate() {
        cur = match cur {
            LiteralLeaf::Expr(e) => match e.clone().omit_parentheses() {
                Expr::JsObjectExpression(o) => find_object_prop(&o, &step.as_property_name())?,
                Expr::JsArrayExpression(a) => {
                    LiteralLeaf::Expr(find_array_elem(&a, step.as_index()?)?)
                }
                _ => return (idx > 0).then_some((LiteralLeaf::Expr(e), idx)),
            },
            LiteralLeaf::Shorthand(_) => return Some((cur, idx)),
        };
    }
    Some((cur, path.len()))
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

fn resolve_own_interface_step(
    blocks: &[TsInterfaceDeclaration],
    step: &AccessStep,
) -> ResolvedType {
    let mut saw_optional = false;
    for block in blocks {
        match find_property_type(&block.members(), step) {
            ResolvedType::Type(ty) => return ResolvedType::Type(ty),
            ResolvedType::Optional => saw_optional = true,
            ResolvedType::Unsupported => return ResolvedType::Unsupported,
            ResolvedType::Unknown => {}
        }
    }
    if saw_optional {
        ResolvedType::Optional
    } else {
        ResolvedType::Unknown
    }
}

fn find_property_type(members: &TsTypeMemberList, step: &AccessStep) -> ResolvedType {
    use ResolvedType as R;
    let key = step.as_property_name();
    let Some(prop) = members.iter().find_map(|m| {
        let p = m.as_ts_property_signature_type_member()?;
        p.name()
            .ok()?
            .name()
            .is_some_and(|n| n.text() == key.as_ref())
            .then_some(p)
    }) else {
        return R::Unknown;
    };
    if prop.optional_token().is_some() && !step.has_default() {
        return R::Optional;
    }
    prop.type_annotation()
        .and_then(|a| a.ty().ok())
        .map_or(R::Unknown, R::Type)
}

fn rest_tuple_inner_type(element: &AnyTsTupleTypeElement) -> Option<Ty> {
    match element {
        AnyTsTupleTypeElement::TsRestTupleTypeElement(r) => r.ty().ok(),
        AnyTsTupleTypeElement::TsNamedTupleTypeElement(n) if n.dotdotdot_token().is_some() => {
            n.ty().ok()
        }
        _ => None,
    }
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
        E::TsOptionalTupleTypeElement(_) | E::TsNamedTupleTypeElement(_) => R::Optional,
        E::TsRestTupleTypeElement(_) => R::Unknown,
    }
}
