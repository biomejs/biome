use crate::prelude::*;
use biome_formatter::CstFormatContext;
use biome_js_syntax::{AnyTsType, JsSyntaxNode};
use biome_rowan::AstSeparatedList;

/// Returns the member of a union or intersection that has a single member. The formatter prints
/// only the member of such a type:
///
/// ```ts
/// type A = | B;
/// type C = & D;
/// ```
pub(crate) fn single_member(ty: &AnyTsType) -> Option<AnyTsType> {
    let member = match ty {
        AnyTsType::TsUnionType(union) if union.types().len() == 1 => union.types().first(),
        AnyTsType::TsIntersectionType(intersection) if intersection.types().len() == 1 => {
            intersection.types().first()
        }
        _ => None,
    };
    member?.ok()
}

/// Returns `ty` followed by the types that it wraps with single-member unions and intersections,
/// from the outermost to the innermost.
pub(crate) fn single_member_chain(ty: AnyTsType) -> impl Iterator<Item = AnyTsType> {
    std::iter::successors(Some(ty), single_member)
}

/// Returns the innermost type that `ty` wraps with single-member unions and intersections, or
/// `ty` itself.
pub(crate) fn single_member_type_inner(ty: AnyTsType) -> AnyTsType {
    let mut inner = ty.clone();
    for member in single_member_chain(ty) {
        inner = member;
    }
    inner
}

/// Returns the outermost single-member union or intersection that wraps `node`, or `node`
/// itself.
///
/// ```ts
/// type A = | (& (B | C));
/// //       ^^^^^^^^^^^^^ the top of `B | C`
/// ```
pub(crate) fn single_member_wrapper_top(node: &JsSyntaxNode) -> JsSyntaxNode {
    let mut top = node.clone();
    while let Some(wrapper) = top.grand_parent().and_then(AnyTsType::cast)
        && single_member(&wrapper).is_some()
    {
        top = wrapper.into_syntax();
    }
    top
}

/// Utility function that checks if the current type is object like type
/// ```ts
///     type A = {};
///     type B = {
///         [key in A]: number;
///     };
/// ```
pub(crate) fn is_object_like_type(ty: &AnyTsType) -> bool {
    matches!(ty, AnyTsType::TsMappedType(_) | AnyTsType::TsObjectType(_))
}

/// Utility function that checks if the current type is can categorized as "simple"
pub(crate) fn is_simple_type(ty: &AnyTsType) -> bool {
    if matches!(
        ty,
        AnyTsType::TsAnyType(_)
            | AnyTsType::TsNullLiteralType(_)
            | AnyTsType::TsThisType(_)
            | AnyTsType::TsVoidType(_)
            | AnyTsType::TsNumberType(_)
            | AnyTsType::TsNumberLiteralType(_)
            | AnyTsType::TsBooleanType(_)
            | AnyTsType::TsBooleanLiteralType(_)
            | AnyTsType::TsBigintType(_)
            | AnyTsType::TsBigintLiteralType(_)
            | AnyTsType::TsStringType(_)
            | AnyTsType::TsStringLiteralType(_)
            | AnyTsType::TsSymbolType(_)
            | AnyTsType::TsTemplateLiteralType(_)
            | AnyTsType::TsNeverType(_)
            | AnyTsType::TsNonPrimitiveType(_)
            | AnyTsType::TsUndefinedType(_)
            | AnyTsType::TsUnknownType(_)
    ) {
        return true;
    }

    if let AnyTsType::TsReferenceType(reference) = ty {
        return reference.type_arguments().is_none();
    }

    false
}

/// Logic ported from [prettier], function `shouldHugType`
///
/// [prettier]: https://github.com/prettier/prettier/blob/main/src/language-js/print/type-annotation.js#L27-L56
pub(crate) fn should_hug_type(ty: &AnyTsType, f: &Formatter<JsFormatContext>) -> bool {
    let comments = f.context().comments();

    if is_simple_type(ty) || is_object_like_type(ty) {
        return true;
    }

    // Checking for unions where all types but one are "void types", so things like `TypeName | null | void`
    if let AnyTsType::TsUnionType(union_type) = ty {
        let mut iter = union_type.types().iter();

        let has_object_type = iter.any(|ty| {
            matches!(
                ty,
                Ok(AnyTsType::TsObjectType(_) | AnyTsType::TsReferenceType(_))
            )
        });

        let successful = union_type
            .types()
            .iter()
            .filter_map(|node: Result<AnyTsType, biome_rowan::SyntaxError>| node.ok());

        let comments = union_type
            .types()
            .iter()
            .filter_map(|node: Result<AnyTsType, biome_rowan::SyntaxError>| node.ok())
            .filter(|node| comments.has_comments(node.syntax()))
            .count();

        let void_count = union_type
            .types()
            .iter()
            .filter(|node| {
                matches!(
                    node,
                    Ok(AnyTsType::TsVoidType(_) | AnyTsType::TsNullLiteralType(_))
                )
            })
            .count();

        union_type.types().len() - 1 == void_count && has_object_type && comments == 0
            || successful.count() == 1
    } else {
        false
    }
}
