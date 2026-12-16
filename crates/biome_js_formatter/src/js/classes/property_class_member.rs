use crate::context::Semicolons;
use crate::prelude::*;
use crate::utils::{AnyJsAssignmentLike, FormatSemicolon};
use biome_formatter::trivia::format_trailing_comments_from_slice;
use biome_formatter::{CstFormatContext, write};
use biome_js_syntax::{
    AnyJsClassMember, AnyJsClassMemberName, JsInitializerClause, JsPropertyClassMember,
    JsSyntaxToken, TsInitializedPropertySignatureClassMember, TsPropertySignatureClassMember,
};
use biome_rowan::{Direction, SyntaxResult, declare_node_union};

#[derive(Debug, Clone, Default)]
pub(crate) struct FormatJsPropertyClassMember;

impl FormatNodeRule<JsPropertyClassMember> for FormatJsPropertyClassMember {
    fn fmt_fields(&self, node: &JsPropertyClassMember, f: &mut JsFormatter) -> FormatResult<()> {
        let semicolon_token = node.semicolon_token();
        write!(
            f,
            [
                &AnyJsAssignmentLike::from(node.clone()),
                FormatClassPropertySemicolon {
                    semicolon: semicolon_token.as_ref(),
                    property: &AnyJsPropertyClassMember::from(node.clone())
                }
            ]
        )
    }

    fn fmt_trailing_comments(
        &self,
        _: &JsPropertyClassMember,
        _: &mut JsFormatter,
    ) -> FormatResult<()> {
        // Formatted by `FormatClassPropertySemicolon`
        Ok(())
    }
}

declare_node_union! {
    pub(crate) AnyJsPropertyClassMember = JsPropertyClassMember | TsPropertySignatureClassMember | TsInitializedPropertySignatureClassMember
}

impl AnyJsPropertyClassMember {
    fn name(&self) -> SyntaxResult<AnyJsClassMemberName> {
        match self {
            Self::JsPropertyClassMember(property) => property.name(),
            Self::TsPropertySignatureClassMember(property) => property.name(),
            Self::TsInitializedPropertySignatureClassMember(property) => property.name(),
        }
    }

    fn value(&self) -> Option<JsInitializerClause> {
        match self {
            Self::JsPropertyClassMember(property) => property.value(),
            Self::TsPropertySignatureClassMember(_) => None,
            Self::TsInitializedPropertySignatureClassMember(property) => property.value().ok(),
        }
    }

    fn has_property_annotation(&self) -> bool {
        match self {
            Self::JsPropertyClassMember(property) => property.property_annotation().is_some(),
            Self::TsPropertySignatureClassMember(property) => {
                property.property_annotation().is_some()
            }
            Self::TsInitializedPropertySignatureClassMember(_) => false,
        }
    }
}

/// Formats the `;` of a class property and the property's trailing comments.
pub(crate) struct FormatClassPropertySemicolon<'a> {
    property: &'a AnyJsPropertyClassMember,
    semicolon: Option<&'a JsSyntaxToken>,
}

impl<'a> FormatClassPropertySemicolon<'a> {
    pub fn new(
        property: &'a AnyJsPropertyClassMember,
        semicolon: Option<&'a JsSyntaxToken>,
    ) -> Self {
        Self {
            property,
            semicolon,
        }
    }
}

impl Format<JsFormatContext> for FormatClassPropertySemicolon<'_> {
    fn fmt(&self, f: &mut Formatter<JsFormatContext>) -> FormatResult<()> {
        let comments = f.context().comments().clone();
        let trailing_comments = comments.trailing_comments(self.property.syntax());

        if f.options().semicolons() == Semicolons::Always {
            return write!(
                f,
                [
                    FormatSemicolon::new(self.semicolon),
                    format_trailing_comments_from_slice(trailing_comments)
                ]
            );
        }

        if !needs_semicolon(self.property)? {
            if let Some(semicolon) = self.semicolon {
                write!(f, [format_removed(semicolon)])?;
            }
            return write!(f, [format_trailing_comments_from_slice(trailing_comments)]);
        }

        // Like Prettier, the comments before the `;` that separates the property from the next
        // member stay before it: `x /* comment */; [y]() {}`.
        let before_semicolon = match self.semicolon {
            Some(semicolon) => trailing_comments
                .iter()
                .take_while(|comment| {
                    comment.piece().text_range().end() <= semicolon.text_trimmed_range().start()
                })
                .count(),
            None => trailing_comments.len(),
        };
        let (before, after) = trailing_comments.split_at(before_semicolon);
        write!(
            f,
            [
                format_trailing_comments_from_slice(before),
                FormatSemicolon::new(self.semicolon),
                format_trailing_comments_from_slice(after)
            ]
        )
    }
}

fn needs_semicolon(property: &AnyJsPropertyClassMember) -> SyntaxResult<bool> {
    if let AnyJsClassMemberName::JsLiteralMemberName(name) = property.name()? {
        // `get;`, `set;` or `static`
        if matches!(name.value()?.text_trimmed(), "static" | "get" | "set")
            && property.value().is_none()
            && !property.has_property_annotation()
        {
            return Ok(true);
        }
    }

    // Empty members print no `;`, so the next member that isn't empty decides.
    let Some(next_member) = property
        .syntax()
        .siblings(Direction::Next)
        .skip(1)
        .filter_map(AnyJsClassMember::cast)
        .find(|member| !matches!(member, AnyJsClassMember::JsEmptyClassMember(_)))
    else {
        return Ok(false);
    };

    // a;
    // static b;
    if has_modifiers(&next_member) {
        return Ok(false);
    }

    // a = b;
    // instanceof;
    if property.value().is_some()
        && (next_member.has_name("instanceof")? || next_member.has_name("in")?)
    {
        return Ok(true);
    }

    Ok(match next_member {
        AnyJsClassMember::TsConstructorSignatureClassMember(_)
        | AnyJsClassMember::JsConstructorClassMember(_)
        | AnyJsClassMember::JsEmptyClassMember(_)
        // `get`, `set`, and `static` start with a keyword -> no need for semi
        | AnyJsClassMember::JsStaticInitializationBlockClassMember(_)
        | AnyJsClassMember::JsGetterClassMember(_)
        | AnyJsClassMember::TsGetterSignatureClassMember(_)
        | AnyJsClassMember::TsSetterSignatureClassMember(_)
        | AnyJsClassMember::JsSetterClassMember(_)
        | AnyJsClassMember::JsMetavariable(_) => false,

        // Computed members may be misinterpreted as array accessors/array types
        member @
(AnyJsClassMember::JsPropertyClassMember(_) |
AnyJsClassMember::TsPropertySignatureClassMember(_) |
AnyJsClassMember::TsInitializedPropertySignatureClassMember(_)) => match member.name()? {
            Some(name) => name.is_computed(),
            None => false,
        },

        // When the name starts with the generator token or `[`
        AnyJsClassMember::JsMethodClassMember(method) => {
            method.async_token().is_none()
                && (method.name()?.is_computed() || method.star_token().is_some())
        }

        // When the name starts with a `[`
        AnyJsClassMember::TsMethodSignatureClassMember(method) => {
            method.async_token().is_none() && method.name()?.is_computed()
        }

        // Keep it, just to be safe
        AnyJsClassMember::JsBogusMember(_) => true,

        AnyJsClassMember::TsIndexSignatureClassMember(_) => true,
    })
}

/// Tests if `member` has any modifiers
fn has_modifiers(member: &AnyJsClassMember) -> bool {
    let is_empty = match member {
        AnyJsClassMember::JsConstructorClassMember(constructor) => {
            constructor.modifiers().is_empty()
        }
        AnyJsClassMember::JsEmptyClassMember(_) => true,
        AnyJsClassMember::JsGetterClassMember(getter) => getter.modifiers().is_empty(),
        AnyJsClassMember::JsMethodClassMember(method) => method.modifiers().is_empty(),
        AnyJsClassMember::JsPropertyClassMember(property) => property.modifiers().is_empty(),
        AnyJsClassMember::JsSetterClassMember(setter) => setter.modifiers().is_empty(),
        AnyJsClassMember::JsStaticInitializationBlockClassMember(_) => true,
        AnyJsClassMember::JsBogusMember(_) | AnyJsClassMember::JsMetavariable(_) => true,
        AnyJsClassMember::TsConstructorSignatureClassMember(constructor) => {
            constructor.modifiers().is_empty()
        }
        AnyJsClassMember::TsGetterSignatureClassMember(getter) => getter.modifiers().is_empty(),
        AnyJsClassMember::TsIndexSignatureClassMember(index) => index.modifiers().is_empty(),
        AnyJsClassMember::TsMethodSignatureClassMember(method) => method.modifiers().is_empty(),
        AnyJsClassMember::TsPropertySignatureClassMember(property) => {
            property.modifiers().is_empty()
        }
        AnyJsClassMember::TsInitializedPropertySignatureClassMember(property) => {
            property.modifiers().is_empty()
        }
        AnyJsClassMember::TsSetterSignatureClassMember(setter) => setter.modifiers().is_empty(),
    };

    !is_empty
}
