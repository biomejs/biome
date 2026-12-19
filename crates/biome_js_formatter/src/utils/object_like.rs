use crate::JsFormatContext;
use crate::prelude::*;
use crate::utils::allow_inline_parent;
use biome_formatter::{Expand, write};
use biome_formatter::{Format, FormatResult};
use biome_js_syntax::{
    JsFormalParameter, JsObjectExpression, JsParameterList, JsSyntaxToken, TsObjectType,
    TsTypeAnnotation,
};
use biome_rowan::{AstNode, AstNodeList, AstSeparatedList, SyntaxResult, declare_node_union};

declare_node_union! {
    pub (crate) JsObjectLike = JsObjectExpression | TsObjectType
}
impl JsObjectLike {
    fn l_curly_token(&self) -> SyntaxResult<JsSyntaxToken> {
        match self {
            Self::JsObjectExpression(oe) => oe.l_curly_token(),
            Self::TsObjectType(ot) => ot.l_curly_token(),
        }
    }
    fn r_curly_token(&self) -> SyntaxResult<JsSyntaxToken> {
        match self {
            Self::JsObjectExpression(oe) => oe.r_curly_token(),
            Self::TsObjectType(ot) => ot.r_curly_token(),
        }
    }

    fn members_have_leading_newline(&self) -> bool {
        match self {
            Self::JsObjectExpression(oe) => oe.members().syntax().has_leading_newline(),
            Self::TsObjectType(ot) => ot.members().syntax().has_leading_newline(),
        }
    }

    fn members_len(&self) -> usize {
        match self {
            Self::JsObjectExpression(oe) => oe.members().len(),
            Self::TsObjectType(ot) => ot.members().len(),
        }
    }

    fn write_members(&self, f: &mut JsFormatter) -> FormatResult<()> {
        match self {
            Self::JsObjectExpression(oe) => {
                write!(f, [oe.members().format()])
            }
            Self::TsObjectType(ot) => {
                write!(f, [ot.members().format()])
            }
        }
    }
}

impl Format<JsFormatContext> for JsObjectLike {
    fn fmt(&self, f: &mut JsFormatter) -> FormatResult<()> {
        let members = format_with(|f| self.write_members(f));

        write!(f, [self.l_curly_token().format(),])?;

        let members_len = self.members_len();
        let expand = f.options().expand();
        let spacing = f.options().bracket_spacing().value();

        // If the object type is the type annotation of the only parameter in a function,
        // try to hug the parameter; we don't create a group and inline the contents here.
        //
        // For example:
        // ```ts
        // const fn = ({ foo }: { foo: string }) => { ... };
        //                      ^ do not break properties here
        // ```
        let should_hug = self.parent::<TsTypeAnnotation>().is_some_and(|node| {
            node.parent::<JsFormalParameter>().is_some_and(|node| {
                node.parent::<JsParameterList>()
                    .is_some_and(|node| node.len() == 1)
            })
        });

        if should_hug && members_len > 0 && expand != Expand::WhenMultiple {
            write!(f, [soft_block_indent_with_maybe_space(&members, spacing)])?;
        } else {
            write!(
                f,
                [FormatCollection {
                    node: self.syntax(),
                    members,
                    len: members_len,
                    expand,
                    spacing,
                    allow_inline_parent: allow_inline_parent(self.syntax(), f),
                    group_id: None,
                    should_break: expand == Expand::Auto && self.members_have_leading_newline(),
                }]
            )?;
        }

        write!(f, [self.r_curly_token().format()])
    }
}
