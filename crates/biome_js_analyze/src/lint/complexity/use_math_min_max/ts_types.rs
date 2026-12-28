use super::bare_type_ident;
use super::type_resolution::{AccessStep, PathResolver, PathTarget, canonical_member_key};
use biome_js_semantic::Binding;
use biome_js_syntax::{
    AnyJsObjectMemberName, AnyTsTupleTypeElement, AnyTsType, AnyTsTypeMember,
    TsGetterSignatureTypeMember, TsInterfaceDeclaration, TsPropertySignatureTypeMember,
    TsReferenceType, TsTupleType, TsUnionType, binding_ext::AnyJsBindingDeclaration,
};
use biome_rowan::{AstNode, AstNodeList, AstSeparatedList, SyntaxResult};

type Decl = AnyJsBindingDeclaration;
type Ty = AnyTsType;

/// Distinguishes proven numeric builtin properties (`Numeric`), concrete leaf annotations
/// (`Type`), absent members on closed object/interface shapes (`Missing`), optional members
/// (`Optional`), non-numeric/exhausted leaves (`Unsupported`), and opaque types (`Unknown`).
enum ResolvedType {
    Numeric,
    Type(Ty),
    Missing,
    Optional,
    Unsupported,
    Unknown,
}

struct RestTailCtx<'a> {
    offset: usize,
    bounds: (usize, Option<usize>),
    step: &'a AccessStep,
    shifted: &'a [AccessStep],
    rest: &'a [AccessStep],
    depth: u8,
}

impl PathResolver<'_> {
    /// Fails closed whenever an annotated container leaf cannot be proven numeric (`number`
    /// or unshadowed `Number`), matching upstream annotation handling on direct bindings.
    pub(super) fn is_unsupported_type_path(&self, ty: Ty, target: PathTarget<'_>) -> bool {
        match self.resolve_type_at_path(ty, target) {
            ResolvedType::Numeric => false,
            ResolvedType::Type(leaf) => !self.is_numeric_type(&leaf, target.1),
            ResolvedType::Missing
            | ResolvedType::Optional
            | ResolvedType::Unsupported
            | ResolvedType::Unknown => true,
        }
    }

    pub(super) fn is_numeric_type(&self, annotation: &Ty, depth: u8) -> bool {
        let current = unwrap_type_wrappers(annotation.clone());
        if current.as_ts_number_type().is_some() {
            return true;
        }
        let Some(id) = current.as_ts_reference_type().and_then(bare_type_ident) else {
            return false;
        };
        let Some(b) = self.analyzer.model.binding(&id) else {
            return is_builtin_number_ident(&id);
        };
        self.is_numeric_alias_binding(&b, depth)
    }

    fn is_numeric_alias_binding(&self, binding: &Binding, depth: u8) -> bool {
        let Some(next) = depth.checked_sub(1).filter(|_| self.consume_step()) else {
            return false;
        };
        let Some(Decl::TsTypeAliasDeclaration(a)) = binding.tree().declaration() else {
            return false;
        };
        a.type_parameters().is_none() && a.ty().ok().is_some_and(|t| self.is_numeric_type(&t, next))
    }

    fn resolve_type_at_path(&self, ty: Ty, target: PathTarget<'_>) -> ResolvedType {
        if !self.consume_step() {
            return ResolvedType::Unsupported;
        }
        let ty = unwrap_type_wrappers(ty);
        if target.0.is_empty() {
            return ResolvedType::Type(ty);
        }
        self.dispatch_type_step(ty, target)
    }

    fn dispatch_type_step(&self, ty: Ty, target: PathTarget<'_>) -> ResolvedType {
        use ResolvedType as R;
        let (path, depth) = target;
        match ty {
            Ty::TsObjectType(o) => self.resolve_object_type_step(o.members().iter(), target),
            Ty::TsTupleType(t) => self.resolve_tuple_path(&t, target),
            Ty::TsArrayType(a) => self.resolve_array_like_step(a.element_type().ok(), target),
            Ty::TsUnionType(u) => self.resolve_union_members(u.types().iter().flatten(), target),
            Ty::TsIntersectionType(i) => {
                self.resolve_intersection_members(i.types().iter().flatten(), target)
            }
            Ty::TsReferenceType(r) => depth.checked_sub(1).map_or(R::Unsupported, |n| {
                self.resolve_ref_type_path(&r, (path, n))
            }),
            _ => R::Unknown,
        }
    }

    fn resolve_object_type_step(
        &self,
        members: impl Iterator<Item = AnyTsTypeMember>,
        target: PathTarget<'_>,
    ) -> ResolvedType {
        let (path, depth) = target;
        let Some((step, rest)) = path.split_first() else {
            return ResolvedType::Unknown;
        };
        match find_property_in_members(members, step) {
            ResolvedType::Type(m) => self.resolve_type_at_path(m, (rest, depth)),
            other => other,
        }
    }

    fn resolve_array_like_step(&self, elem: Option<Ty>, target: PathTarget<'_>) -> ResolvedType {
        let (path, depth) = target;
        let Some((step, rest)) = path.split_first() else {
            return ResolvedType::Unknown;
        };
        if rest.is_empty() && step.is_length_prop() {
            return ResolvedType::Numeric;
        }
        if step.as_index().is_none() {
            return ResolvedType::Unknown;
        }
        elem.map_or(ResolvedType::Unknown, |e| {
            self.resolve_type_at_path(e, (rest, depth))
        })
    }

    fn resolve_tuple_path(&self, tuple: &TsTupleType, target: PathTarget<'_>) -> ResolvedType {
        let Some((step, rest)) = target.0.split_first() else {
            return ResolvedType::Unknown;
        };
        if rest.is_empty() && step.is_length_prop() {
            return ResolvedType::Numeric;
        }
        let Some(index) = step.as_index() else {
            return ResolvedType::Unknown;
        };
        let elements: Vec<_> = tuple.elements().iter().collect();
        self.scan_tuple_elements(&elements, (index, target))
    }

    fn scan_tuple_elements(
        &self,
        elements: &[SyntaxResult<AnyTsTupleTypeElement>],
        ctx: (usize, PathTarget<'_>),
    ) -> ResolvedType {
        let (index, (path, depth)) = ctx;
        let Some((step, rest)) = path.split_first() else {
            return ResolvedType::Unknown;
        };
        for (idx, item) in elements.iter().enumerate() {
            let Ok(elem) = item else {
                return ResolvedType::Unsupported;
            };
            if let Some(rest_ty) = rest_tuple_inner_type(elem) {
                let tail = &elements[idx + 1..];
                return self.resolve_rest_tuple(
                    (rest_ty, tail),
                    (index.saturating_sub(idx), (path, depth)),
                );
            }
            if idx == index {
                return self
                    .resolve_fixed_tuple_hit(elem.clone(), (step.has_default(), (rest, depth)));
            }
        }
        ResolvedType::Optional
    }

    fn resolve_fixed_tuple_hit(
        &self,
        elem: AnyTsTupleTypeElement,
        target: (bool, PathTarget<'_>),
    ) -> ResolvedType {
        let (has_default, rest_target) = target;
        match resolve_tuple_element(elem, has_default) {
            ResolvedType::Type(ty) => self.resolve_type_at_path(ty, rest_target),
            other => other,
        }
    }

    fn resolve_rest_tuple(
        &self,
        spec: (Ty, &[SyntaxResult<AnyTsTupleTypeElement>]),
        ctx: (usize, PathTarget<'_>),
    ) -> ResolvedType {
        let (rest_ty, tail) = spec;
        let (offset, (path, depth)) = ctx;
        let Some((step, rest)) = path.split_first() else {
            return ResolvedType::Unknown;
        };
        let Some(next) = depth.checked_sub(1) else {
            return ResolvedType::Unsupported;
        };
        let mut shifted = Vec::with_capacity(rest.len() + 1);
        shifted.push(AccessStep::Index(offset, step.has_default()));
        shifted.extend(rest.iter().cloned());
        if tail.is_empty() {
            return self.resolve_type_at_path(rest_ty, (&shifted, next));
        }
        let fold_ctx = RestTailCtx {
            offset,
            bounds: self.tuple_spread_bounds(&rest_ty, next),
            step,
            shifted: &shifted,
            rest,
            depth: next,
        };
        self.fold_rest_with_tail((rest_ty, tail), &fold_ctx)
    }

    fn fold_rest_with_tail(
        &self,
        spec: (Ty, &[SyntaxResult<AnyTsTupleTypeElement>]),
        ctx: &RestTailCtx<'_>,
    ) -> ResolvedType {
        let (rest_ty, tail) = spec;
        let mut state = UnionAcc::default();
        if let Some(early) = self.push_reachable_spread(&mut state, (rest_ty, ctx)) {
            return early;
        }
        for (k, item) in tail.iter().enumerate() {
            if let Some(early) = self.push_reachable_tail(&mut state, (k, item, ctx)) {
                return early;
            }
        }
        state.finish()
    }

    fn push_reachable_spread(
        &self,
        state: &mut UnionAcc,
        spec: (Ty, &RestTailCtx<'_>),
    ) -> Option<ResolvedType> {
        let (rest_ty, ctx) = spec;
        if !ctx.bounds.1.is_none_or(|max| ctx.offset < max) {
            return None;
        }
        state.push(self.eval_leaf_outcome(rest_ty, (ctx.shifted, ctx.depth)))
    }

    fn push_reachable_tail(
        &self,
        state: &mut UnionAcc,
        spec: (
            usize,
            &SyntaxResult<AnyTsTupleTypeElement>,
            &RestTailCtx<'_>,
        ),
    ) -> Option<ResolvedType> {
        let (k, item, ctx) = spec;
        let outcome = self.eval_tail_tuple_elem((k, item), ctx)?;
        state.push(outcome)
    }

    fn eval_tail_tuple_elem(
        &self,
        indexed: (usize, &SyntaxResult<AnyTsTupleTypeElement>),
        ctx: &RestTailCtx<'_>,
    ) -> Option<ResolvedType> {
        use ResolvedType as R;
        if !self.has_budget() {
            return Some(R::Unsupported);
        }
        let (k, item) = indexed;
        let Ok(elem) = item else {
            return Some(R::Unsupported);
        };
        if rest_tuple_inner_type(elem).is_some() {
            return Some(R::Unsupported);
        }
        if !can_tail_occupy_offset(k, (ctx.offset, ctx.bounds)) {
            return None;
        }
        Some(
            match resolve_tuple_element(elem.clone(), ctx.step.has_default()) {
                R::Type(ty) => self.eval_leaf_outcome(ty, (ctx.rest, ctx.depth)),
                other => other,
            },
        )
    }

    fn tuple_spread_bounds(&self, ty: &Ty, depth: u8) -> (usize, Option<usize>) {
        match unwrap_type_wrappers(ty.clone()) {
            Ty::TsTupleType(t) => self.sum_tuple_bounds(&t, depth),
            Ty::TsReferenceType(r) => self.alias_tuple_bounds(&r, depth),
            Ty::TsUnionType(u) => self.union_tuple_bounds(&u, depth),
            _ => (0, None),
        }
    }

    fn union_tuple_bounds(&self, union: &TsUnionType, depth: u8) -> (usize, Option<usize>) {
        let Some(next) = depth.checked_sub(1) else {
            return (0, None);
        };
        let mut iter = union.types().iter().flatten();
        let Some(first) = iter.next() else {
            return (0, None);
        };
        let (mut min_l, mut max_l) = self.tuple_spread_bounds(&first, next);
        for variant in iter {
            let (vmin, vmax) = self.tuple_spread_bounds(&variant, next);
            min_l = min_l.min(vmin);
            max_l = max_l.zip(vmax).map(|(a, b)| a.max(b));
        }
        (min_l, max_l)
    }

    fn alias_tuple_bounds(&self, r: &TsReferenceType, depth: u8) -> (usize, Option<usize>) {
        let Some(next) = depth.checked_sub(1).filter(|_| self.consume_step()) else {
            return (0, None);
        };
        let Some(id) = bare_type_ident(r) else {
            return (0, None);
        };
        let Some(Decl::TsTypeAliasDeclaration(a)) = self
            .analyzer
            .model
            .binding(&id)
            .and_then(|b| b.tree().declaration())
        else {
            return (0, None);
        };
        if a.type_parameters().is_some() {
            return (0, None);
        }
        a.ty()
            .ok()
            .map_or((0, None), |inner| self.tuple_spread_bounds(&inner, next))
    }

    fn sum_tuple_bounds(&self, tuple: &TsTupleType, depth: u8) -> (usize, Option<usize>) {
        let mut acc = (0usize, Some(0usize));
        for item in tuple.elements() {
            let Ok(elem) = item else {
                return (0, None);
            };
            let Some(updated) = self.accumulate_tuple_bound(&elem, (acc, depth)) else {
                return (0, None);
            };
            acc = updated;
        }
        acc
    }

    fn accumulate_tuple_bound(
        &self,
        elem: &AnyTsTupleTypeElement,
        state: ((usize, Option<usize>), u8),
    ) -> Option<(usize, Option<usize>)> {
        let ((min_len, max_len), depth) = state;
        if let Some(rest_ty) = rest_tuple_inner_type(elem) {
            let next = depth.checked_sub(1)?;
            let (smin, smax) = self.tuple_spread_bounds(&rest_ty, next);
            return Some((min_len + smin, max_len.zip(smax).map(|(a, b)| a + b)));
        }
        let next_min = if is_optional_tuple_elem(elem) {
            min_len
        } else {
            min_len + 1
        };
        Some((next_min, max_len.map(|m| m + 1)))
    }

    fn resolve_union_members(
        &self,
        members: impl Iterator<Item = Ty>,
        target: PathTarget<'_>,
    ) -> ResolvedType {
        let (path, depth) = target;
        let Some(next) = depth.checked_sub(1) else {
            return ResolvedType::Unsupported;
        };
        let mut state = UnionAcc::default();
        for member in members {
            if !self.has_budget() {
                return ResolvedType::Unsupported;
            }
            if let Some(early) = state.push(self.eval_leaf_outcome(member, (path, next))) {
                return early;
            }
        }
        state.finish()
    }

    fn resolve_intersection_members(
        &self,
        members: impl Iterator<Item = Ty>,
        target: PathTarget<'_>,
    ) -> ResolvedType {
        let (path, depth) = target;
        let Some(next) = depth.checked_sub(1) else {
            return ResolvedType::Unsupported;
        };
        let mut state = IntersectionAcc::default();
        for member in members {
            if !self.has_budget() {
                return ResolvedType::Unsupported;
            }
            if let Some(early) = state.push(self.eval_leaf_outcome(member, (path, next))) {
                return early;
            }
        }
        state.finish()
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
            return R::Unsupported;
        }
        if let Some(elem) = self.builtin_array_element(r) {
            return self.resolve_array_like_step(Some(elem), target);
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
        let own = find_property_in_members(blocks.iter().flat_map(|b| b.members().iter()), step);
        match own {
            R::Type(ty) => self.resolve_type_at_path(ty, (rest, depth)),
            R::Missing => self.resolve_inherited_interface_path(&blocks, target),
            other => other,
        }
    }

    fn resolve_inherited_interface_path(
        &self,
        blocks: &[TsInterfaceDeclaration],
        target: PathTarget<'_>,
    ) -> ResolvedType {
        use ResolvedType as R;
        let parents: Vec<_> = blocks
            .iter()
            .filter_map(TsInterfaceDeclaration::extends_clause)
            .flat_map(|ext| ext.types().iter().flatten())
            .collect();
        if parents.is_empty() {
            return R::Missing;
        }
        let (path, depth) = target;
        let Some(next) = depth.checked_sub(1) else {
            return R::Unsupported;
        };
        let mut saw_unknown = false;
        for parent in parents {
            if !self.has_budget() {
                return R::Unsupported;
            }
            match self.resolve_ref_type_path(&parent, (path, next)) {
                R::Missing => {}
                R::Unknown => saw_unknown = true,
                resolved => return resolved,
            }
        }
        if saw_unknown { R::Unknown } else { R::Missing }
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
            .filter_map(|c| matching_interface_decl(&c, &name))
            .collect();
        if merged.is_empty() {
            vec![primary.clone()]
        } else {
            merged
        }
    }
}

#[derive(Default)]
struct UnionAcc {
    saw_any: bool,
    has_numeric: bool,
    first_num: Option<Ty>,
}

impl UnionAcc {
    fn push(&mut self, outcome: ResolvedType) -> Option<ResolvedType> {
        self.saw_any = true;
        match outcome {
            ResolvedType::Numeric => {
                self.has_numeric = true;
                None
            }
            ResolvedType::Type(t) => {
                self.first_num.get_or_insert(t);
                None
            }
            ResolvedType::Missing
            | ResolvedType::Optional
            | ResolvedType::Unsupported
            | ResolvedType::Unknown => Some(ResolvedType::Unsupported),
        }
    }

    fn finish(self) -> ResolvedType {
        if !self.saw_any {
            return ResolvedType::Unsupported;
        }
        if let Some(t) = self.first_num {
            return ResolvedType::Type(t);
        }
        if self.has_numeric {
            ResolvedType::Numeric
        } else {
            ResolvedType::Unsupported
        }
    }
}

#[derive(Default)]
struct IntersectionAcc {
    has_numeric: bool,
    has_opt: bool,
    first_num: Option<Ty>,
}

impl IntersectionAcc {
    fn push(&mut self, outcome: ResolvedType) -> Option<ResolvedType> {
        match outcome {
            ResolvedType::Unsupported | ResolvedType::Unknown => Some(ResolvedType::Unsupported),
            ResolvedType::Optional => {
                self.has_opt = true;
                None
            }
            ResolvedType::Numeric => {
                self.has_numeric = true;
                None
            }
            ResolvedType::Type(t) => {
                self.first_num.get_or_insert(t);
                None
            }
            ResolvedType::Missing => None,
        }
    }

    fn finish(self) -> ResolvedType {
        if self.has_numeric {
            return ResolvedType::Numeric;
        }
        let fallback = if self.has_opt {
            ResolvedType::Optional
        } else {
            ResolvedType::Missing
        };
        self.first_num.map_or(fallback, ResolvedType::Type)
    }
}

fn is_builtin_number_ident(id: &biome_js_syntax::JsReferenceIdentifier) -> bool {
    id.value_token()
        .ok()
        .is_some_and(|t| t.text_trimmed() == "Number")
}

fn matching_interface_decl(candidate: &Binding, name: &str) -> Option<TsInterfaceDeclaration> {
    let Decl::TsInterfaceDeclaration(i) = candidate.tree().declaration()? else {
        return None;
    };
    let same_name = i
        .id()
        .ok()
        .is_some_and(|n| n.syntax().text_trimmed() == name);
    (i.type_parameters().is_none() && same_name).then_some(i)
}

fn can_tail_occupy_offset(k: usize, bounds: (usize, (usize, Option<usize>))) -> bool {
    let (offset, (min_len, max_len)) = bounds;
    k <= offset && offset - k >= min_len && max_len.is_none_or(|max| offset - k <= max)
}

fn is_optional_tuple_elem(elem: &AnyTsTupleTypeElement) -> bool {
    match elem {
        AnyTsTupleTypeElement::TsOptionalTupleTypeElement(_) => true,
        AnyTsTupleTypeElement::TsNamedTupleTypeElement(n) => n.question_mark_token().is_some(),
        _ => false,
    }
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

fn find_property_in_members(
    members: impl Iterator<Item = AnyTsTypeMember>,
    step: &AccessStep,
) -> ResolvedType {
    let key = step.as_property_name();
    let (mut saw_setter, mut saw_opaque) = (false, false);
    for member in members {
        match classify_type_member(&member, (key.as_ref(), step.has_default())) {
            MemberProbe::Hit(res) => return res,
            MemberProbe::SetterOnly => saw_setter = true,
            MemberProbe::Opaque => saw_opaque = true,
            MemberProbe::Miss => {}
        }
    }
    if saw_setter {
        ResolvedType::Unsupported
    } else if saw_opaque {
        ResolvedType::Unknown
    } else {
        ResolvedType::Missing
    }
}

enum MemberProbe {
    Hit(ResolvedType),
    SetterOnly,
    Opaque,
    Miss,
}

fn classify_type_member(member: &AnyTsTypeMember, target: (&str, bool)) -> MemberProbe {
    use AnyTsTypeMember as M;
    let (key, _) = target;
    match member {
        M::TsPropertySignatureTypeMember(p) => classify_property_signature(p, target),
        M::TsGetterSignatureTypeMember(g) => classify_getter_member(g, key),
        M::TsMethodSignatureTypeMember(m) => {
            classify_named_non_numeric(m.name(), (key, MemberProbe::Hit(ResolvedType::Unsupported)))
        }
        M::TsSetterSignatureTypeMember(s) => {
            classify_named_non_numeric(s.name(), (key, MemberProbe::SetterOnly))
        }
        M::TsIndexSignatureTypeMember(_) | M::JsBogusMember(_) | M::JsMetavariable(_) => {
            MemberProbe::Opaque
        }
        M::TsCallSignatureTypeMember(_) | M::TsConstructSignatureTypeMember(_) => MemberProbe::Miss,
    }
}

fn classify_property_signature(
    prop: &TsPropertySignatureTypeMember,
    target: (&str, bool),
) -> MemberProbe {
    let (key, has_default) = target;
    let Some(k) = prop.name().ok().and_then(|n| canonical_member_key(&n)) else {
        return MemberProbe::Opaque;
    };
    if k != key {
        return MemberProbe::Miss;
    }
    if prop.optional_token().is_some() && !has_default {
        return MemberProbe::Hit(ResolvedType::Optional);
    }
    let ty = prop
        .type_annotation()
        .and_then(|a| a.ty().ok())
        .map_or(ResolvedType::Unknown, ResolvedType::Type);
    MemberProbe::Hit(ty)
}

fn classify_getter_member(getter: &TsGetterSignatureTypeMember, key: &str) -> MemberProbe {
    let Some(k) = getter.name().ok().and_then(|n| canonical_member_key(&n)) else {
        return MemberProbe::Opaque;
    };
    if k != key {
        return MemberProbe::Miss;
    }
    let ty = getter
        .type_annotation()
        .and_then(|a| a.ty().ok())
        .map_or(ResolvedType::Unknown, ResolvedType::Type);
    MemberProbe::Hit(ty)
}

fn classify_named_non_numeric(
    name: SyntaxResult<AnyJsObjectMemberName>,
    on_match: (&str, MemberProbe),
) -> MemberProbe {
    let (key, hit) = on_match;
    let Some(k) = name.ok().and_then(|n| canonical_member_key(&n)) else {
        return MemberProbe::Opaque;
    };
    if k == key { hit } else { MemberProbe::Miss }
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
