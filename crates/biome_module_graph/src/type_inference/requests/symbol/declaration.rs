//! Source locations for selected symbols. Traversal is confined to the
//! declaration owner chosen by inference.

use super::{Symbol, SymbolKey};
use crate::js_module_info::MemberSites;
use crate::{JsModuleInfo, ModuleInfo};
use biome_js_semantic::Binding;
use biome_js_syntax::{
    AnyJsClass, AnyJsClassMember, AnyJsConstructorParameter, AnyTsTypeMember, ClassMemberName,
    JsObjectExpression, JsStaticModifier, JsSyntaxKind, JsSyntaxNode, JsSyntaxNodePtr,
    TsInterfaceDeclaration, TsObjectType, TsTypeAliasDeclaration,
};
use biome_rowan::{AstNode, TextRange};

/// A single site in its owning module. The pointer and tree always come from
/// the same snapshot, including after an edit that leaves the type unchanged.
#[derive(Clone, Copy)]
pub struct Declaration<'db> {
    module: ModuleInfo,
    info: &'db JsModuleInfo,
    pointer: JsSyntaxNodePtr,
}

impl Declaration<'_> {
    pub fn module(&self) -> ModuleInfo {
        self.module
    }

    pub fn kind(&self) -> JsSyntaxKind {
        self.pointer.kind()
    }

    pub fn range_with_trivia(&self) -> TextRange {
        self.pointer.text_range()
    }

    /// Resolves the original syntax with its enclosing nodes and trivia.
    pub fn syntax(&self) -> JsSyntaxNode {
        self.pointer
            .to_node(self.info.semantic_model.root().syntax())
    }
}

impl<'db> Symbol<'db> {
    /// Yields sites in source order. Imports and exports expose their own
    /// specifiers. Function and method overloads include every signature and
    /// the implementation when present. No call signature is implicitly chosen.
    pub fn declarations(&self) -> impl Iterator<Item = Declaration<'db>> + '_ {
        std::iter::once_with(move || {
            let info = self.module.kind(self.navigation.db).as_js_module_info()?;
            let sites = match &self.key {
                SymbolKey::Binding(binding) => binding_sites(info, binding),
                SymbolKey::Export(name) => vec![*info.export_sites.get(name.text())?],
                SymbolKey::Property {
                    owner,
                    name,
                    is_static,
                } => {
                    let index = info
                        .declaration_owners
                        .binary_search_by_key(&owner.index(), |(id, _)| id.index())
                        .ok()?;
                    let entries = info.member_sites.get_or_init(|| {
                        info.declaration_owners
                            .iter()
                            .map(|_| Default::default())
                            .collect()
                    });
                    let sites = entries[index]
                        .get_or_init(|| member_sites(info, info.declaration_owners[index].1));
                    sites.get(&(name.clone(), *is_static))?.clone()
                }
            };
            Some(sites.into_iter().map(move |pointer| Declaration {
                module: self.module,
                info,
                pointer,
            }))
        })
        .flatten()
        .flatten()
    }
}

fn binding_sites(info: &JsModuleInfo, binding: &Binding) -> Vec<JsSyntaxNodePtr> {
    let overloads = binding.overloads();
    if !overloads.is_empty() {
        return overloads
            .iter()
            .filter_map(|id| {
                let binding = info.semantic_model.binding_by_id(*id)?;
                Some(JsSyntaxNodePtr::new(binding.tree().declaration()?.syntax()))
            })
            .collect();
    }
    binding
        .tree()
        .declaration()
        .map(|node| JsSyntaxNodePtr::new(node.syntax()))
        .into_iter()
        .collect()
}

fn member_sites(info: &JsModuleInfo, range: TextRange) -> MemberSites {
    let mut sites = MemberSites::default();
    let model = &info.semantic_model;
    let owner = model
        .as_binding_by_range(range)
        .filter(|binding| binding.range() == range)
        .and_then(|binding| binding.tree().declaration())
        .map(AstNode::into_syntax)
        .or_else(|| {
            model
                .root()
                .syntax()
                .covering_element(range)
                .ancestors()
                .find(|node| {
                    (JsObjectExpression::can_cast(node.kind())
                        || AnyJsClass::can_cast(node.kind())
                        || TsObjectType::can_cast(node.kind()))
                        && node.text_trimmed_range() == range
                })
        });
    let Some(owner) = owner else {
        return sites;
    };
    if let Some(class) = AnyJsClass::cast_ref(&owner) {
        for member in class.members() {
            if let AnyJsClassMember::JsConstructorClassMember(constructor) = &member
                && let Ok(params) = constructor.parameters()
            {
                for param in params.as_fields().parameters.into_iter().flatten() {
                    if let AnyJsConstructorParameter::TsPropertyParameter(property) = param
                        && let Ok(formal) = property.formal_parameter()
                        && let Some(formal) = formal.as_js_formal_parameter()
                        && let Ok(binding) = formal.binding()
                        && let Some(id) = binding
                            .as_any_js_binding()
                            .and_then(|binding| binding.as_js_identifier_binding())
                        && let Ok(token) = id.name_token()
                    {
                        sites
                            .entry((token.token_text_trimmed().into(), false))
                            .or_default()
                            .push(JsSyntaxNodePtr::new(property.syntax()));
                    }
                }
            }

            if let Some(ClassMemberName::Public(name)) =
                member.name().ok().flatten().and_then(|n| n.name())
                && let Some(is_static) = is_static_member(&member)
            {
                sites
                    .entry((name.into(), is_static))
                    .or_default()
                    .push(JsSyntaxNodePtr::new(member.syntax()));
            }
        }
        return sites;
    }
    if let Some(object) = JsObjectExpression::cast_ref(&owner) {
        for member in object.members().into_iter().flatten() {
            if let Some(name) = member.name() {
                sites
                    .entry((name.into(), false))
                    .or_default()
                    .push(JsSyntaxNodePtr::new(member.syntax()));
            }
        }
        return sites;
    }
    let members = if let Some(interface) = TsInterfaceDeclaration::cast_ref(&owner) {
        interface.members()
    } else if let Some(object) = TsObjectType::cast_ref(&owner) {
        object.members()
    } else if let Some(alias) = TsTypeAliasDeclaration::cast_ref(&owner)
        && let Ok(ty) = alias.ty()
        && let Some(object) = ty.omit_parentheses().as_ts_object_type()
    {
        object.members()
    } else {
        return sites;
    };
    for member in members {
        let key = match &member {
            AnyTsTypeMember::TsMethodSignatureTypeMember(m) => {
                m.name().ok().and_then(|name| name.name())
            }
            AnyTsTypeMember::TsPropertySignatureTypeMember(m) => {
                m.name().ok().and_then(|name| name.name())
            }
            AnyTsTypeMember::TsGetterSignatureTypeMember(m) => {
                m.name().ok().and_then(|name| name.name())
            }
            AnyTsTypeMember::TsSetterSignatureTypeMember(m) => {
                m.name().ok().and_then(|name| name.name())
            }
            _ => None,
        };
        if let Some(name) = key {
            sites
                .entry((name.into(), false))
                .or_default()
                .push(JsSyntaxNodePtr::new(member.syntax()));
        }
    }
    sites
}

fn is_static_member(member: &AnyJsClassMember) -> Option<bool> {
    let modifiers = match member {
        AnyJsClassMember::JsMethodClassMember(m) => m.modifiers().into_syntax(),
        AnyJsClassMember::JsPropertyClassMember(m) => m.modifiers().into_syntax(),
        AnyJsClassMember::JsGetterClassMember(m) => m.modifiers().into_syntax(),
        AnyJsClassMember::JsSetterClassMember(m) => m.modifiers().into_syntax(),
        AnyJsClassMember::TsMethodSignatureClassMember(m) => m.modifiers().into_syntax(),
        AnyJsClassMember::TsPropertySignatureClassMember(m) => m.modifiers().into_syntax(),
        AnyJsClassMember::TsInitializedPropertySignatureClassMember(m) => {
            m.modifiers().into_syntax()
        }
        AnyJsClassMember::TsGetterSignatureClassMember(m) => m.modifiers().into_syntax(),
        AnyJsClassMember::TsSetterSignatureClassMember(m) => m.modifiers().into_syntax(),
        _ => return None,
    };
    Some(
        modifiers
            .children()
            .any(|m| JsStaticModifier::can_cast(m.kind())),
    )
}
