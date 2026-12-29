use crate::js::auxiliary::metavariable::FormatJsMetavariable;
use crate::prelude::*;
use crate::ts::auxiliary::call_signature_type_member::FormatTsCallSignatureTypeMember;
use crate::ts::auxiliary::construct_signature_type_member::FormatTsConstructSignatureTypeMember;
use crate::ts::auxiliary::getter_signature_type_member::FormatTsGetterSignatureTypeMember;
use crate::ts::auxiliary::index_signature_type_member::FormatTsIndexSignatureTypeMember;
use crate::ts::auxiliary::method_signature_type_member::FormatTsMethodSignatureTypeMember;
use crate::ts::auxiliary::property_signature_type_member::FormatTsPropertySignatureTypeMember;
use crate::ts::auxiliary::setter_signature_type_member::FormatTsSetterSignatureTypeMember;
use biome_formatter::{Buffer, write};
use biome_js_syntax::{AnyTsTypeMember, JsLanguage, TsTypeMemberList};

use crate::context::Semicolons;
use biome_rowan::{AstNode, AstNodeList};

#[derive(Debug, Clone, Default)]
pub struct FormatTsTypeMemberList;

impl FormatRule<TsTypeMemberList> for FormatTsTypeMemberList {
    type Context = JsFormatContext;

    fn fmt(&self, node: &TsTypeMemberList, f: &mut JsFormatter) -> FormatResult<()> {
        let items = node.iter();
        let last_index = items.len().saturating_sub(1);

        let mut joiner = f.join_nodes_with_soft_line();

        for (index, member) in items.enumerate() {
            joiner.entry(
                member.syntax(),
                &TsTypeMemberItem {
                    last: index == last_index,
                    member: &member,
                },
            )
        }

        joiner.finish()
    }
}

struct TsTypeMemberItem<'a> {
    last: bool,
    member: &'a AnyTsTypeMember,
}

impl Format<JsFormatContext> for TsTypeMemberItem<'_> {
    fn fmt(&self, f: &mut JsFormatter) -> FormatResult<()> {
        let mut is_verbatim = false;

        let comments = f.comments().clone();
        let syntax = self.member.syntax();
        // Leading comments print outside of the member's group, so that a line break after
        // them follows the enclosing object type. Trailing comments print after the separator.
        let prints_comments = (comments.has_leading_comments(syntax)
            || comments.has_trailing_comments(syntax))
            && !comments.is_suppressed(syntax)
            && !comments.is_global_suppressed(syntax)
            && !matches!(self.member, AnyTsTypeMember::JsBogusMember(_));

        if prints_comments {
            write!(f, [format_leading_comments(syntax)])?;
        }

        write!(
            f,
            [group(&format_once(|f| {
                let mut recording = f.start_recording();
                if prints_comments {
                    write!(
                        recording,
                        [FormatTypeMemberWithoutComments {
                            member: self.member
                        }]
                    )?;
                } else {
                    write!(recording, [self.member.format()])?;
                }

                // Only a member printed as a whole verbatim includes its separator. A verbatim
                // type at the end of the member doesn't.
                let recorded = recording.stop();
                is_verbatim = matches!(
                    recorded.first(),
                    Some(FormatElement::Tag(Tag::StartVerbatim(_)))
                ) && recorded.end_tag(TagKind::Verbatim).is_some();

                Ok(())
            }))]
        )?;

        if !is_verbatim {
            // Children don't format the separator on purpose, so it's up to the parent - this node,
            // to decide to print their separator
            match f.options().semicolons() {
                Semicolons::Always => {
                    if self.last {
                        write!(f, [if_group_breaks(&token(";"))])?;
                    } else {
                        token(";").fmt(f)?;
                    }
                }
                Semicolons::AsNeeded => {
                    if !self.last {
                        write!(f, [if_group_fits_on_line(&token(";"))])?;
                    }
                }
            }
        }

        if prints_comments {
            write!(f, [format_trailing_comments(syntax)])?;
        }

        Ok(())
    }
}

/// Formats a type member, except for its leading and trailing comments.
struct FormatTypeMemberWithoutComments<'a> {
    member: &'a AnyTsTypeMember,
}

impl Format<JsFormatContext> for FormatTypeMemberWithoutComments<'_> {
    fn fmt(&self, f: &mut JsFormatter) -> FormatResult<()> {
        match self.member {
            AnyTsTypeMember::JsMetavariable(node) => {
                fmt_without_comments(FormatJsMetavariable, node, f)
            }
            AnyTsTypeMember::TsCallSignatureTypeMember(node) => {
                fmt_without_comments(FormatTsCallSignatureTypeMember, node, f)
            }
            AnyTsTypeMember::TsConstructSignatureTypeMember(node) => {
                fmt_without_comments(FormatTsConstructSignatureTypeMember, node, f)
            }
            AnyTsTypeMember::TsGetterSignatureTypeMember(node) => {
                fmt_without_comments(FormatTsGetterSignatureTypeMember, node, f)
            }
            AnyTsTypeMember::TsIndexSignatureTypeMember(node) => {
                fmt_without_comments(FormatTsIndexSignatureTypeMember, node, f)
            }
            AnyTsTypeMember::TsMethodSignatureTypeMember(node) => {
                fmt_without_comments(FormatTsMethodSignatureTypeMember, node, f)
            }
            AnyTsTypeMember::TsPropertySignatureTypeMember(node) => {
                fmt_without_comments(FormatTsPropertySignatureTypeMember, node, f)
            }
            AnyTsTypeMember::TsSetterSignatureTypeMember(node) => {
                fmt_without_comments(FormatTsSetterSignatureTypeMember, node, f)
            }
            AnyTsTypeMember::JsBogusMember(node) => write!(f, [node.format()]),
        }
    }
}

fn fmt_without_comments<N, R>(rule: R, node: &N, f: &mut JsFormatter) -> FormatResult<()>
where
    N: AstNode<Language = JsLanguage> + std::fmt::Debug,
    R: FormatNodeRule<N>,
{
    rule.fmt_node(node, f)?;
    rule.fmt_dangling_comments(node, f)
}
