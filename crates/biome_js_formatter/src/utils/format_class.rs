use crate::{prelude::*, ts::bindings::type_parameters::FormatTsTypeParametersOptions};
use biome_formatter::{format_args, write};
use biome_js_syntax::{
    AnyJsClass, AnyJsExpression, AnyTsName, JsLanguage, JsSyntaxKind, TsTypeList, TsTypeParameters,
};
use biome_rowan::AstNode;

pub struct FormatClass<'a> {
    class: &'a AnyJsClass,
}

impl FormatClass<'_> {
    fn has_multiple_heritage(&self) -> bool {
        let implements_count = self
            .class
            .implements_clause()
            .map_or(0, |clause| clause.types().len());
        usize::from(self.class.extends_clause().is_some()) + implements_count > 1
    }

    /// Returns `true` if the heritage clauses go in a group that breaks before each clause.
    fn should_group(&self, comments: &JsComments) -> bool {
        if self
            .class
            .id()
            .is_some_and(|id| comments.has_trailing_comments(id.syntax()))
            || self
                .class
                .type_parameters()
                .is_some_and(|parameters| comments.has_trailing_comments(parameters.syntax()))
            || self.has_multiple_heritage()
        {
            return true;
        }

        if let Some(extends) = self.class.extends_clause() {
            let Ok(super_class) = extends.super_class() else {
                return false;
            };

            if comments.has_comments(super_class.syntax())
                || comments.has_trailing_comments(extends.syntax())
                || extends
                    .type_arguments()
                    .is_some_and(|arguments| comments.has_trailing_comments(arguments.syntax()))
            {
                return true;
            }

            let is_assigned = self
                .class
                .syntax()
                .parent()
                .is_some_and(|parent| parent.kind() == JsSyntaxKind::JS_ASSIGNMENT_EXPRESSION);

            return !is_assigned
                && extends.type_arguments().is_none()
                && is_member_expression(super_class);
        }

        self.class
            .implements_clause()
            .is_some_and(|clause| starts_with_qualified_name(&clause.types()))
    }
}

impl<'a> From<&'a AnyJsClass> for FormatClass<'a> {
    fn from(class: &'a AnyJsClass) -> Self {
        Self { class }
    }
}

impl Format<JsFormatContext> for FormatClass<'_> {
    fn fmt(&self, f: &mut Formatter<JsFormatContext>) -> FormatResult<()> {
        // The decorators after `export /* comment */` stay on the line of `class` when the whole
        // class fits on one line.
        let decorators_follow_export_comment = !self.class.decorators().is_empty()
            && f.comments().has_leading_comments(self.class.syntax())
            && self.class.syntax().parent().is_some_and(|parent| {
                matches!(
                    parent.kind(),
                    JsSyntaxKind::JS_EXPORT | JsSyntaxKind::JS_EXPORT_DEFAULT_DECLARATION_CLAUSE
                )
            });

        if decorators_follow_export_comment {
            write!(f, [group(&format_with(|f| self.fmt_class(f)))])
        } else {
            self.fmt_class(f)
        }
    }
}

impl FormatClass<'_> {
    fn fmt_class(&self, f: &mut Formatter<JsFormatContext>) -> FormatResult<()> {
        let decorators = self.class.decorators();
        let abstract_token = self.class.abstract_token();
        let id = self.class.id();
        let extends = self.class.extends_clause();
        let implements_clause = self.class.implements_clause();
        let type_parameters = self.class.type_parameters();
        let class_token = self.class.class_token()?;
        let members = self.class.members();

        let group_mode = self.should_group(f.comments());
        let has_multiple_heritage = self.has_multiple_heritage();

        write!(f, [decorators.format()])?;

        if let Some(abstract_token) = abstract_token {
            write!(f, [abstract_token.format(), space()])?;
        }

        write!(f, [class_token.format()])?;

        let head = format_with(|f| {
            if let Some(id) = &id {
                write!(f, [space(), FormatHeritageId { id }])?;
            }

            if let Some(type_parameters) = &type_parameters {
                write!(
                    f,
                    [FormatHeritageTypeParameters {
                        type_parameters,
                        is_interface: false
                    }]
                )?;
            }

            Ok(())
        });

        let heritage_clauses = format_with(|f| {
            if let Some(extends) = &extends {
                write!(f, [FormatHeritageClause::new(extends, group_mode, false)])?;
            }

            if let Some(implements_clause) = &implements_clause {
                write!(
                    f,
                    [FormatHeritageClause::new(
                        implements_clause,
                        group_mode,
                        has_multiple_heritage
                    )]
                )?;
            }

            Ok(())
        });

        if group_mode {
            let heritage_id = f.group_id("heritageGroup");
            write!(
                f,
                [group(&format_args![head, indent(&heritage_clauses)])
                    .with_group_id(Some(heritage_id))]
            )?;

            if members.is_empty() {
                write!(f, [space()])?;
            } else {
                write!(
                    f,
                    [
                        if_group_breaks(&hard_line_break()).with_group_id(Some(heritage_id)),
                        if_group_fits_on_line(&space()).with_group_id(Some(heritage_id))
                    ]
                )?;
            }
        } else {
            write!(f, [head, heritage_clauses, space()])?;
        }

        if members.is_empty() {
            write!(
                f,
                [
                    self.class.l_curly_token().format(),
                    format_dangling_comments(self.class.syntax()).with_block_indent(),
                    self.class.r_curly_token().format()
                ]
            )
        } else {
            write![
                f,
                [
                    self.class.l_curly_token().format(),
                    block_indent(&members.format()),
                    self.class.r_curly_token().format()
                ]
            ]
        }
    }
}

/// Formats the name of a class or interface, indented like the heritage clauses so that its
/// trailing comments line up with them. A name after a leading comment isn't indented.
pub(crate) struct FormatHeritageId<'a, N> {
    pub(crate) id: &'a N,
}

impl<N> Format<JsFormatContext> for FormatHeritageId<'_, N>
where
    N: AstNode<Language = JsLanguage> + crate::AsFormat<JsFormatContext>,
{
    fn fmt(&self, f: &mut Formatter<JsFormatContext>) -> FormatResult<()> {
        if f.comments().has_leading_comments(self.id.syntax()) {
            write!(f, [self.id.format()])
        } else {
            write!(f, [indent(&self.id.format())])
        }
    }
}

/// Formats the type parameters of a class or interface. Their `>` stays at the indentation
/// of the declaration, and their trailing comments are indented like the heritage clauses.
pub(crate) struct FormatHeritageTypeParameters<'a> {
    pub(crate) type_parameters: &'a TsTypeParameters,
    pub(crate) is_interface: bool,
}

impl Format<JsFormatContext> for FormatHeritageTypeParameters<'_> {
    fn fmt(&self, f: &mut Formatter<JsFormatContext>) -> FormatResult<()> {
        write!(
            f,
            [self
                .type_parameters
                .format()
                .with_options(FormatTsTypeParametersOptions {
                    is_type_or_interface_decl: self.is_interface,
                    indent_trailing_comments: true,
                })]
        )
    }
}

/// Formats an `extends` or `implements` clause of a class or interface, with the separator
/// before it.
pub(crate) struct FormatHeritageClause<'a, N> {
    clause: &'a N,
    group_mode: bool,
    has_multiple_heritage: bool,
}

impl<'a, N> FormatHeritageClause<'a, N> {
    pub(crate) fn new(clause: &'a N, group_mode: bool, has_multiple_heritage: bool) -> Self {
        Self {
            clause,
            group_mode,
            has_multiple_heritage,
        }
    }
}

impl<N> Format<JsFormatContext> for FormatHeritageClause<'_, N>
where
    N: crate::AsFormat<JsFormatContext>,
{
    fn fmt(&self, f: &mut Formatter<JsFormatContext>) -> FormatResult<()> {
        // With several heritage types, the clause groups its types itself.
        if self.has_multiple_heritage {
            write!(f, [soft_line_break_or_space(), self.clause.format()])
        } else if self.group_mode {
            write!(
                f,
                [soft_line_break_or_space(), group(&self.clause.format())]
            )
        } else {
            write!(f, [space(), self.clause.format()])
        }
    }
}

/// Formats the types of an `extends` or `implements` clause after the keyword. With several
/// heritage types, the types either fit after the keyword or each go on their own line.
pub(crate) struct FormatHeritageTypes<'a> {
    types: &'a TsTypeList,
    has_multiple_heritage: bool,
}

impl<'a> FormatHeritageTypes<'a> {
    /// `follows_other_heritage` is `true` if the declaration inherits from another type before `types`.
    pub(crate) fn new(types: &'a TsTypeList, follows_other_heritage: bool) -> Self {
        Self {
            types,
            has_multiple_heritage: follows_other_heritage || types.len() > 1,
        }
    }
}

impl Format<JsFormatContext> for FormatHeritageTypes<'_> {
    fn fmt(&self, f: &mut Formatter<JsFormatContext>) -> FormatResult<()> {
        if self.has_multiple_heritage {
            write!(
                f,
                [group(&indent(&format_args![
                    soft_line_break_or_space(),
                    self.types.format()
                ]))]
            )
        } else {
            write!(f, [space(), self.types.format()])
        }
    }
}

/// Returns `true` if `expression`, without its non-null assertions, is a member expression.
fn is_member_expression(mut expression: AnyJsExpression) -> bool {
    while let AnyJsExpression::TsNonNullAssertionExpression(non_null) = &expression {
        match non_null.expression() {
            Ok(inner) => expression = inner,
            Err(_) => return false,
        }
    }

    matches!(
        expression,
        AnyJsExpression::JsStaticMemberExpression(_)
            | AnyJsExpression::JsComputedMemberExpression(_)
    )
}

/// Returns `true` if the first type of `types` is a qualified name without type arguments: `a.B`.
pub(crate) fn starts_with_qualified_name(types: &TsTypeList) -> bool {
    types.first().and_then(Result::ok).is_some_and(|reference| {
        reference.type_arguments().is_none()
            && matches!(reference.name(), Ok(AnyTsName::TsQualifiedName(_)))
    })
}
