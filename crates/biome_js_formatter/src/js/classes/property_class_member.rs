use crate::context::Semicolons;
use crate::prelude::*;
use crate::utils::{AnyJsAssignmentLike, FormatSemicolon};
use biome_formatter::trivia::format_trailing_comments_from_slice;
use biome_formatter::{CstFormatContext, write};
use biome_js_syntax::{
    AnyJsClassMember, AnyJsClassMemberName, JsInitializerClause, JsPropertyClassMember,
    JsSyntaxToken, TsInitializedPropertySignatureClassMember, TsPropertySignatureClassMember,
};
use biome_rowan::{SyntaxResult, declare_node_union};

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
        node: &JsPropertyClassMember,
        f: &mut JsFormatter,
    ) -> FormatResult<()> {
        FormatClassPropertyTrailingComments::new(&AnyJsPropertyClassMember::from(node.clone()))
            .fmt(f)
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

    fn semicolon_token(&self) -> Option<JsSyntaxToken> {
        match self {
            Self::JsPropertyClassMember(property) => property.semicolon_token(),
            Self::TsPropertySignatureClassMember(property) => property.semicolon_token(),
            Self::TsInitializedPropertySignatureClassMember(property) => property.semicolon_token(),
        }
    }

    /// Returns how many of the property's trailing comments print before the `;` that separates
    /// it from the next member: `x /* comment */; [y]() {}`. That's only with
    /// `semicolons: asNeeded`, like Prettier.
    fn trailing_comments_before_semicolon(&self, f: &JsFormatter) -> SyntaxResult<usize> {
        if f.options().semicolons() != Semicolons::AsNeeded || !needs_semicolon(self)? {
            return Ok(0);
        }
        let comments = f.context().comments().trailing_comments(self.syntax());
        Ok(match self.semicolon_token() {
            Some(semicolon) => comments
                .iter()
                .take_while(|comment| {
                    comment.piece().text_range().end() <= semicolon.text_trimmed_range().start()
                })
                .count(),
            None => comments.len(),
        })
    }
}

/// Formats the trailing comments of a class property that print before or after its `;`.
pub(crate) struct FormatClassPropertyTrailingComments<'a> {
    property: &'a AnyJsPropertyClassMember,
    before_semicolon: bool,
}

impl<'a> FormatClassPropertyTrailingComments<'a> {
    /// Formats the comments that print after the `;`.
    pub(crate) fn new(property: &'a AnyJsPropertyClassMember) -> Self {
        Self {
            property,
            before_semicolon: false,
        }
    }

    /// Formats the comments that print before the `;`.
    fn new_before_semicolon(property: &'a AnyJsPropertyClassMember) -> Self {
        Self {
            property,
            before_semicolon: true,
        }
    }
}

impl Format<JsFormatContext> for FormatClassPropertyTrailingComments<'_> {
    fn fmt(&self, f: &mut Formatter<JsFormatContext>) -> FormatResult<()> {
        let split = self.property.trailing_comments_before_semicolon(f)?;
        let comments = f.context().comments().clone();
        let (before, after) = comments
            .trailing_comments(self.property.syntax())
            .split_at(split);
        let comments = if self.before_semicolon { before } else { after };
        format_trailing_comments_from_slice(comments).fmt(f)
    }
}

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
        match f.options().semicolons() {
            Semicolons::Always => FormatSemicolon::new(self.semicolon).fmt(f),
            Semicolons::AsNeeded => match (self.semicolon, needs_semicolon(self.property)?) {
                (None, false) => Ok(()),
                (Some(semicolon), true) => {
                    write!(
                        f,
                        [FormatClassPropertyTrailingComments::new_before_semicolon(
                            self.property
                        )]
                    )?;
                    semicolon.format().fmt(f)
                }

                (Some(semicolon), false) => format_removed(semicolon).fmt(f),
                (None, true) => {
                    write!(
                        f,
                        [FormatClassPropertyTrailingComments::new_before_semicolon(
                            self.property
                        )]
                    )?;
                    FormatSemicolon::new(self.semicolon).fmt(f)
                }
            },
        }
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

    let Some(next_member) = property
        .syntax()
        .next_sibling()
        .and_then(AnyJsClassMember::cast)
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
