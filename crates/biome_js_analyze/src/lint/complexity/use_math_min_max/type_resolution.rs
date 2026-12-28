use super::{Expr, MinMaxAnalyzer, bare_type_ident, unwrap_expression};
use biome_js_semantic::Binding;
use biome_js_syntax::{
    AnyJsArrayElement, AnyJsMemberExpression, AnyJsObjectMember, AnyJsObjectMemberName,
    AnyTsTupleTypeElement, AnyTsType, JsArrayBindingPatternElementList, JsArrayExpression,
    JsComputedMemberAssignment, JsIdentifierExpression, JsInitializerClause, JsObjectExpression,
    JsReferenceIdentifier, JsStaticMemberAssignment, JsSyntaxKind, JsSyntaxNode, JsUnaryExpression,
    JsUnaryOperator, TsInterfaceDeclaration, TsReferenceType, TsTupleType, TsTypeMemberList,
    binding_ext::AnyJsBindingDeclaration,
};
use biome_rowan::{AstNode, AstNodeList, AstSeparatedList, SyntaxResult};
use std::borrow::Cow;

type Decl = AnyJsBindingDeclaration;
type Ty = AnyTsType;
type PathTarget<'a> = (&'a [AccessStep], u8);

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
    /// to check whether the resolved leaf property or binding has non-numeric metadata.
    pub(super) fn is_unsupported_ref(&self, expr: &Expr, depth: u8) -> Option<bool> {
        let next = depth.checked_sub(1)?;
        let (ident, steps) = extract_ref_and_steps(expr)?;
        let binding = self.model.binding(&ident.name().ok()?)?;
        self.eval_binding_path(&binding, (&steps, next))
    }

    fn eval_binding_path(&self, binding: &Binding, target: PathTarget<'_>) -> Option<bool> {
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
                return Err(if !inner.is_empty() || !target.0.is_empty() {
                    PatternResolution::Unknown
                } else {
                    PatternResolution::KnownUnsupported
                });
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
        if sub.is_empty() && self.is_undefined_ident(&expr) {
            return true;
        }
        self.is_unsupported_init_path(&expr, (&sub, next))
    }

    fn is_undefined_ident(&self, expr: &Expr) -> bool {
        expr.clone()
            .omit_parentheses()
            .as_js_identifier_expression()
            .and_then(|id| id.name().ok())
            .is_some_and(|n| {
                self.model.binding(&n).is_none()
                    && n.value_token()
                        .ok()
                        .is_some_and(|t| t.text_trimmed() == "undefined")
            })
    }

    fn is_unsupported_direct_decl(&self, decl: &Decl, depth: u8) -> bool {
        let bad_ty =
            declaration_type_annotation(decl).is_some_and(|ty| !self.is_numeric_type(&ty, depth));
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
            ResolvedType::Optional | ResolvedType::Unsupported => true,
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
        if let Some((leaf, consumed)) = resolve_literal_path(&stripped, path) {
            return self.is_unsupported_leaf(&leaf, (&path[consumed..], depth));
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

    fn is_unsupported_leaf(&self, leaf: &LiteralLeaf, target: PathTarget<'_>) -> bool {
        let (rest, depth) = target;
        let next = depth.checked_sub(1);
        match leaf {
            LiteralLeaf::Expr(e) if rest.is_empty() => {
                self.has_unsupported_operand(e)
                    || next
                        .and_then(|d| self.is_unsupported_ref(e, d))
                        .unwrap_or(false)
            }
            LiteralLeaf::Expr(e) => {
                next.is_some_and(|d| self.is_unsupported_init_path(e, (rest, d)))
            }
            LiteralLeaf::Shorthand(id) => next
                .and_then(|d| self.eval_binding_path(&self.model.binding(id)?, (rest, d)))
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
            Ty::TsObjectType(o) => match find_property_type(&o.members(), step) {
                R::Type(m) => self.resolve_type_at_path(m, (rest, depth)),
                other => other,
            },
            Ty::TsTupleType(t) => match find_tuple_element_type(&t, step) {
                R::Type(e) => self.resolve_type_at_path(e, (rest, depth)),
                other => other,
            },
            Ty::TsArrayType(a) if step.as_index().is_some() => a
                .element_type()
                .map_or(R::Unknown, |e| self.resolve_type_at_path(e, (rest, depth))),
            Ty::TsUnionType(_) | Ty::TsIntersectionType(_) => {
                self.resolve_composite_type(&ty, target)
            }
            Ty::TsReferenceType(r) => depth
                .checked_sub(1)
                .map_or(R::Unknown, |n| self.resolve_ref_type_path(&r, (path, n))),
            _ => R::Unknown,
        }
    }

    /// Resolves member paths across locally visible union and intersection constituents,
    /// preserving the opaque fallback when no constituent exposes type metadata.
    fn resolve_composite_type(&self, ty: &Ty, target: PathTarget<'_>) -> ResolvedType {
        use ResolvedType as R;
        let (path, depth) = target;
        let Some(next) = depth.checked_sub(1) else {
            return R::Unknown;
        };
        let (is_union, members): (bool, Vec<Ty>) = match ty {
            Ty::TsUnionType(u) => (true, u.types().iter().flatten().collect()),
            Ty::TsIntersectionType(i) => (false, i.types().iter().flatten().collect()),
            _ => return R::Unknown,
        };
        let outcomes: Vec<_> = members
            .into_iter()
            .map(|m| match self.resolve_type_at_path(m, (path, next)) {
                R::Type(leaf) if !self.is_numeric_type(&leaf, next) => R::Unsupported,
                other => other,
            })
            .collect();
        fold_composite_outcomes(outcomes, is_union)
    }

    fn resolve_ref_type_path(&self, r: &TsReferenceType, target: PathTarget<'_>) -> ResolvedType {
        use ResolvedType as R;
        if let Some(elem) = self.builtin_array_element(r) {
            return self.resolve_builtin_array_path(elem, target);
        }
        bare_type_ident(r)
            .and_then(|id| {
                let b = self.model.binding(&id)?;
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
        if step.as_index().is_none() {
            return ResolvedType::Unknown;
        }
        self.resolve_type_at_path(elem, (rest, target.1))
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
        let is_builtin = self.model.binding(&id).is_none()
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
            .find_map(|p| match self.resolve_ref_type_path(&p, (path, next)) {
                R::Unknown => None,
                resolved => Some(resolved),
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

/// Combines per-constituent resolution outcomes for union and intersection containers.
/// Unions fail closed if any branch is non-numeric or optional; intersections allow a
/// required numeric property to override an optional sibling while preserving non-numeric errors.
fn fold_composite_outcomes(outcomes: Vec<ResolvedType>, is_union: bool) -> ResolvedType {
    use ResolvedType as R;
    if outcomes.is_empty() {
        return R::Unknown;
    }
    let has_bad = outcomes.iter().any(|o| matches!(o, R::Unsupported));
    let has_opt = outcomes.iter().any(|o| matches!(o, R::Optional));
    let all_num = outcomes.iter().all(|o| matches!(o, R::Type(_)));
    let first_num = outcomes.into_iter().find_map(|o| match o {
        R::Type(t) => Some(t),
        _ => None,
    });
    if is_union {
        return fold_union_outcomes(first_num, (has_bad || has_opt, all_num));
    }
    fold_intersection_outcomes(first_num, (has_bad, has_opt))
}

fn fold_union_outcomes(first_num: Option<Ty>, flags: (bool, bool)) -> ResolvedType {
    let (has_incompatible, all_num) = flags;
    if has_incompatible {
        return ResolvedType::Unsupported;
    }
    all_num
        .then_some(first_num)
        .flatten()
        .map_or(ResolvedType::Unknown, ResolvedType::Type)
}

fn fold_intersection_outcomes(first_num: Option<Ty>, flags: (bool, bool)) -> ResolvedType {
    let (has_bad, has_opt) = flags;
    if has_bad {
        return ResolvedType::Unsupported;
    }
    first_num.map_or(
        if has_opt {
            ResolvedType::Optional
        } else {
            ResolvedType::Unknown
        },
        ResolvedType::Type,
    )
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
        E::TsOptionalTupleTypeElement(_) | E::TsNamedTupleTypeElement(_) => R::Optional,
        E::TsRestTupleTypeElement(_) => R::Unknown,
    }
}
