use crate::prelude::*;
use crate::utils::jsx::{WrapState, can_line_comment_leave_jsx_tag, get_wrap_state};
use crate::utils::{
    AnyJsConditional, is_wrapped_jsx_chain_branch, single_member, single_member_type_inner,
    single_member_wrapper_top,
};
use crate::verbatim::{
    OpeningComments, SuppressedNodeParentheses, SuppressedParentheses, can_have_parentheses,
};
use biome_diagnostics_categories::category;
use biome_formatter::comments::is_alignable_comment;
use biome_formatter::{
    TransformSourceMap,
    comments::{
        CommentKind, CommentPlacement, CommentStyle, CommentSuppressionTarget, CommentTextPosition,
        Comments, DecoratedComment, SourceComment,
    },
    write,
};
use biome_js_syntax::JsSyntaxKind::JS_EXPORT;
use biome_js_syntax::binary_like_expression::AnyJsBinaryLikeExpression;
use biome_js_syntax::parentheses::NeedsParentheses;
use biome_js_syntax::{
    AnyJsClass, AnyJsExpression, AnyJsModuleItem, AnyJsModuleSource, AnyJsName, AnyJsRoot,
    AnyJsStatement, AnyJsxAttributeValue, AnyTsType, JsArrayHole, JsArrowFunctionExpression,
    JsAssignmentExpression, JsBlockStatement, JsCallArguments, JsCatchClause, JsDoWhileStatement,
    JsElseClause, JsEmptyStatement, JsFinallyClause, JsForInStatement, JsForOfStatement,
    JsForStatement, JsFormalParameter, JsFunctionBody, JsIdentifierExpression, JsIfStatement,
    JsImportAssertion, JsImportNamedClause, JsLabeledStatement, JsLanguage, JsLogicalExpression,
    JsLogicalOperator, JsNamedImportSpecifiers, JsParameters, JsPropertyObjectMember,
    JsSequenceExpression, JsSwitchStatement, JsSyntaxKind, JsSyntaxNode, JsSyntaxToken,
    JsTemplateExpression, JsVariableDeclarator, JsWhileStatement, JsWithStatement, JsYieldArgument,
    JsxAttribute, JsxAttributeInitializerClause, JsxAttributeList, JsxElement, JsxFragment,
    JsxTagExpression, JsxText, TsAsExpression, TsConstructSignatureTypeMember, TsEnumDeclaration,
    TsExtendsClause, TsFunctionType, TsImplementsClause, TsInterfaceDeclaration, TsMappedType,
    TsModuleBlock, TsPropertySignatureTypeMember, TsReturnTypeAnnotation, TsSatisfiesExpression,
    TsTypeAliasDeclaration, TsTypeAnnotation, TsTypeArguments, TsTypeConstraintClause, TsUnionType,
};
use biome_languages::JsFileSource;
use biome_rowan::{
    AstNode, Direction, SyntaxKind, SyntaxNodeOptionExt, SyntaxTriviaPieceComments, TextLen,
    TextRange,
};
use biome_suppression::{SuppressionKind, parse_suppression_comment};

pub type JsComments = Comments<JsLanguage>;

#[derive(Default)]
pub struct FormatJsLeadingComment;

impl FormatRule<SourceComment<JsLanguage>> for FormatJsLeadingComment {
    type Context = JsFormatContext;

    fn fmt(
        &self,
        comment: &SourceComment<JsLanguage>,
        f: &mut Formatter<Self::Context>,
    ) -> FormatResult<()> {
        if is_alignable_comment(comment.piece()) {
            let mut source_offset = comment.piece().text_range().start();

            let mut lines = comment.piece().text().lines();

            // SAFETY: Safe, `is_alignable_comment` only returns `true` for multiline comments
            let first_line = lines.next().unwrap();
            write!(f, [text(first_line.trim_end(), Some(source_offset))])?;

            source_offset += first_line.text_len();

            // Indent the remaining lines by one space so that all `*` are aligned.
            write!(
                f,
                [&format_once(|f| {
                    for line in lines {
                        write!(
                            f,
                            [
                                hard_line_break(),
                                token(" "),
                                text(line.trim(), Some(source_offset))
                            ]
                        )?;

                        source_offset += line.text_len();
                    }

                    Ok(())
                })]
            )
        } else {
            // `-->` starts a comment only at the start of a line. After other code on the same
            // line, it reads as `--` followed by `>`.
            if comment.piece().text().starts_with("-->") {
                write!(f, [hard_line_break()])?;
            }
            write!(f, [comment.piece().as_piece()])
        }
    }
}

#[derive(Copy, Clone, Debug, Default)]
pub struct JsCommentStyle<'a> {
    source_type: JsFileSource,
    source_map: Option<&'a TransformSourceMap>,
}

impl<'a> JsCommentStyle<'a> {
    pub fn new(source_type: JsFileSource) -> Self {
        Self {
            source_type,
            source_map: None,
        }
    }

    /// Places comments with the parentheses that the syntax rewriter removed in `source_map`.
    pub fn with_source_map(mut self, source_map: Option<&'a TransformSourceMap>) -> Self {
        self.source_map = source_map;
        self
    }

    pub(crate) fn is_suppression(text: &str) -> bool {
        parse_suppression_comment(text)
            .filter_map(Result::ok)
            .filter(|suppression| suppression.kind == SuppressionKind::Classic)
            .flat_map(|suppression| suppression.categories)
            .any(|(key, ..)| key == category!("format"))
    }
}

impl CommentStyle for JsCommentStyle<'_> {
    type Language = JsLanguage;

    fn get_comment_kind(comment: &SyntaxTriviaPieceComments<JsLanguage>) -> CommentKind {
        if comment.text().starts_with("/*") {
            if comment.has_newline() {
                CommentKind::Block
            } else {
                CommentKind::InlineBlock
            }
        } else {
            CommentKind::Line
        }
    }

    fn is_line_start_comment(comment: &SyntaxTriviaPieceComments<JsLanguage>) -> bool {
        comment.text().starts_with("-->")
    }

    fn suppression_target(
        &self,
        comment: &DecoratedComment<Self::Language>,
    ) -> CommentSuppressionTarget<Self::Language> {
        parenthesized_suppression(comment, self.source_map)
            .map(|suppression| suppression.target)
            .or_else(|| property_value_suppression_target(comment))
            .map_or(CommentSuppressionTarget::CommentPlacement, |target| {
                CommentSuppressionTarget::Node(target)
            })
    }

    fn place_comment(
        &self,
        comment: DecoratedComment<Self::Language>,
    ) -> CommentPlacement<Self::Language> {
        let comment = match handle_parenthesized_suppression_comment(comment, self.source_map) {
            CommentPlacement::Default(comment) => comment,
            placement => return placement,
        };

        match comment.text_position() {
            CommentTextPosition::EndOfLine => handle_jsx_closing_tag_comment(comment)
                .or_else(handle_jsx_attribute_initializer_comment)
                .or_else(|comment| handle_parenthesized_trailing_comment(comment, self.source_type))
                .or_else(handle_comment_before_semicolon)
                .or_else(handle_import_attributes_comment)
                .or_else(handle_statement_body_comment)
                .or_else(handle_empty_switch_comment)
                .or_else(handle_property_signature_comment)
                .or_else(handle_type_parameter_clause_comment)
                .or_else(handle_type_cast_expression_comment)
                .or_else(handle_statement_list_comment)
                .or_else(handle_type_alias_comment)
                .or_else(handle_type_leading_comment)
                .or_else(handle_nullish_type_cast_comment)
                .or_else(handle_template_tag_comment)
                .or_else(handle_getter_parens_comment)
                .or_else(handle_yield_argument_comment)
                .or_else(handle_typecast_comment)
                .or_else(handle_last_binary_operand_comment)
                .or_else(handle_binary_operator_comment)
                .or_else(handle_function_comment)
                .or_else(handle_conditional_comment)
                .or_else(handle_if_statement_comment)
                .or_else(handle_while_comment)
                .or_else(handle_try_comment)
                .or_else(handle_class_comment)
                .or_else(handle_declaration_body_comment)
                .or_else(handle_method_comment)
                .or_else(handle_for_comment)
                .or_else(handle_root_comments)
                .or_else(handle_binding_pattern_annotation_comment)
                .or_else(handle_variable_declarator_comment)
                .or_else(handle_parameter_comment)
                .or_else(handle_return_type_annotation_comment)
                .or_else(handle_labelled_statement_comment)
                .or_else(handle_call_expression_comment)
                .or_else(handle_continue_break_comment)
                .or_else(handle_mapped_type_comment)
                .or_else(handle_switch_default_case_comment)
                .or_else(handle_after_arrow_fat_arrow_comment)
                .or_else(handle_import_export_specifier_comment)
                .or_else(handle_import_named_clause_comments)
                .or_else(handle_array_hole_comment),
            CommentTextPosition::OwnLine => handle_jsx_closing_tag_comment(comment)
                .or_else(handle_jsx_attribute_initializer_comment)
                .or_else(|comment| handle_parenthesized_trailing_comment(comment, self.source_type))
                .or_else(handle_comment_before_semicolon)
                .or_else(handle_import_attributes_comment)
                .or_else(handle_statement_body_comment)
                .or_else(handle_empty_switch_comment)
                .or_else(handle_property_signature_comment)
                .or_else(handle_type_cast_expression_comment)
                .or_else(handle_type_alias_comment)
                .or_else(handle_nullish_type_cast_comment)
                .or_else(handle_template_tag_comment)
                .or_else(handle_getter_parens_comment)
                .or_else(handle_yield_argument_comment)
                .or_else(handle_member_expression_comment)
                .or_else(handle_function_comment)
                .or_else(handle_if_statement_comment)
                .or_else(handle_while_comment)
                .or_else(handle_try_comment)
                .or_else(handle_class_comment)
                .or_else(handle_declaration_body_comment)
                .or_else(handle_method_comment)
                .or_else(handle_for_comment)
                .or_else(handle_root_comments)
                .or_else(handle_binding_pattern_annotation_comment)
                .or_else(handle_parameter_comment)
                .or_else(handle_labelled_statement_comment)
                .or_else(handle_call_expression_comment)
                .or_else(handle_mapped_type_comment)
                .or_else(handle_continue_break_comment)
                .or_else(handle_union_type_comment)
                .or_else(handle_type_leading_comment)
                .or_else(handle_import_export_specifier_comment)
                .or_else(handle_specifier_list_comment)
                .or_else(handle_class_method_comment)
                .or_else(handle_import_named_clause_comments)
                .or_else(handle_array_hole_comment),
            CommentTextPosition::SameLine => handle_jsx_closing_tag_comment(comment)
                .or_else(handle_jsx_attribute_initializer_comment)
                .or_else(|comment| handle_parenthesized_trailing_comment(comment, self.source_type))
                .or_else(handle_comment_before_semicolon)
                .or_else(handle_import_attributes_comment)
                .or_else(handle_statement_body_comment)
                .or_else(handle_empty_switch_comment)
                .or_else(handle_mapped_type_comment)
                .or_else(handle_type_cast_expression_comment)
                .or_else(handle_statement_list_comment)
                .or_else(handle_type_alias_comment)
                .or_else(handle_type_leading_comment)
                .or_else(handle_nullish_type_cast_comment)
                .or_else(handle_template_tag_comment)
                .or_else(handle_getter_parens_comment)
                .or_else(handle_yield_argument_comment)
                .or_else(handle_if_statement_comment)
                .or_else(handle_while_comment)
                .or_else(handle_for_comment)
                .or_else(handle_root_comments)
                .or_else(handle_after_arrow_param_comment)
                .or_else(handle_binding_pattern_annotation_comment)
                .or_else(handle_signature_parameters_comment)
                .or_else(handle_return_type_annotation_comment)
                .or_else(handle_array_hole_comment)
                .or_else(handle_call_expression_comment)
                .or_else(handle_continue_break_comment)
                .or_else(handle_class_comment)
                .or_else(handle_declaration_body_comment)
                .or_else(handle_declare_comment)
                .or_else(handle_import_named_clause_comments),
        }
    }
}

/// A suppression comment after a `(` that the syntax rewriter removed, with the node in the
/// parentheses that it suppresses.
struct ParenthesizedSuppression {
    target: JsSyntaxNode,
    /// The node that the comments after the `(` lead.
    placement: JsSyntaxNode,
}

/// Returns the node in the parentheses that a suppression comment after their `(` suppresses.
/// Returns `None` unless `comment` is after such a `(`, a suppression comment is among the
/// comments there, and the node is the comment's following node or starts the following statement.
fn parenthesized_suppression(
    comment: &DecoratedComment<JsLanguage>,
    source_map: Option<&TransformSourceMap>,
) -> Option<ParenthesizedSuppression> {
    let node = comment.parenthesized_node_after()?;
    // Union members have their own rules for which member a suppression comment applies to.
    if node.parent().kind() == Some(JsSyntaxKind::TS_UNION_TYPE_VARIANT_LIST) {
        return None;
    }
    if !has_suppression_in_parentheses(comment) {
        return None;
    }

    // The parentheses belong to the outermost expression, assignment or type with the same range,
    // like the tag expression of a JSX element.
    let target = node
        .ancestors()
        .skip(1)
        .take_while(|ancestor| {
            ancestor.text_trimmed_range() == node.text_trimmed_range()
                && can_have_parentheses(ancestor.kind())
        })
        .last()
        .unwrap_or_else(|| node.clone());

    // A suppression comment before a union suppresses its first member, which the union only
    // knows about when the comment stays in its parentheses.
    if TsUnionType::cast_ref(&target).is_some_and(|union| !union.types().is_empty()) {
        return None;
    }

    // A binary expression formats the left operands that it flattens without checking whether
    // they're suppressed.
    let is_flattened_operand = AnyJsBinaryLikeExpression::can_cast(target.kind())
        && target
            .parent()
            .and_then(AnyJsBinaryLikeExpression::cast)
            .is_some_and(|parent| {
                parent.left().is_ok_and(|left| left.syntax() == &target)
                    && parent.can_flatten().unwrap_or(false)
            });
    if is_flattened_operand {
        return None;
    }

    let following = comment.following_node()?;
    if following == &target {
        return Some(ParenthesizedSuppression {
            placement: target.clone(),
            target,
        });
    }

    let starts_statement = AnyJsStatement::can_cast(following.kind())
        && following.text_trimmed_range().start() == target.text_trimmed_range().start()
        && starts_at_l_paren(comment, following);
    if !starts_statement {
        return None;
    }

    // The comments print before the statement, unless they print in the node's parentheses.
    let placement = match SuppressedNodeParentheses::new(
        &target,
        SuppressedParentheses::Source,
        true,
        source_map,
    )
    .opening_comments()
    {
        OpeningComments::Before => following.clone(),
        OpeningComments::Inside | OpeningComments::Block => target.clone(),
    };
    Some(ParenthesizedSuppression { target, placement })
}

/// Returns `true` if the source range of `node`, including parentheses, starts at the removed `(`
/// before `comment`.
fn starts_at_l_paren(comment: &DecoratedComment<JsLanguage>, node: &JsSyntaxNode) -> bool {
    comment
        .outermost_node_at_l_paren()
        .is_some_and(|outermost| node.ancestors().any(|ancestor| &ancestor == outermost))
}

/// Returns `true` if `comment` is after a `(` that the syntax rewriter removed and a suppression
/// comment is among the comments between that `(` and the next token.
fn has_suppression_in_parentheses(comment: &DecoratedComment<JsLanguage>) -> bool {
    let Some(l_paren_offset) = comment.removed_l_paren_offset() else {
        return false;
    };
    comment.following_token().is_some_and(|token| {
        token
            .leading_trivia()
            .pieces()
            .filter_map(|piece| piece.as_comments())
            .filter(|piece| piece.text_range().start() >= l_paren_offset)
            .any(|piece| JsCommentStyle::is_suppression(piece.text()))
    })
}

/// Returns the value of an object property when the suppression comment ends the line after the
/// `:`, as in `key: // biome-ignore format: reason`.
fn property_value_suppression_target(
    comment: &DecoratedComment<JsLanguage>,
) -> Option<JsSyntaxNode> {
    if !comment.text_position().is_end_of_line() {
        return None;
    }
    let member = JsPropertyObjectMember::cast_ref(comment.enclosing_node())?;
    let value = member.value().ok()?;
    let colon = member.colon_token().ok()?;
    (comment.preceding_node().is_some()
        && comment.following_node() == Some(value.syntax())
        && comment.piece().text_range().start() >= colon.text_trimmed_range().end())
    .then(|| value.into_syntax())
}

/// Places the comments in the parentheses, removed by the syntax rewriter, of a node that a
/// suppression comment in them suppresses. The comments after the `(` lead the node, or the
/// statement that it starts so that they print before the `(`:
///
/// ```javascript
/// (
///   // biome-ignore format: reason
///   a   +   b
/// ).c();
/// ```
///
/// The comments before the `)` trail the node, which prints them before the `)`.
fn handle_parenthesized_suppression_comment(
    comment: DecoratedComment<JsLanguage>,
    source_map: Option<&TransformSourceMap>,
) -> CommentPlacement<JsLanguage> {
    if let Some(suppression) = parenthesized_suppression(&comment, source_map) {
        return CommentPlacement::leading(suppression.placement, comment);
    }

    // A suppressed expression or statement whose source, with its parentheses, contains this
    // comment prints it as part of its source.
    if let (Some(following), Some(source_map)) = (comment.following_node(), source_map)
        && (AnyJsExpression::can_cast(following.kind())
            || AnyJsStatement::can_cast(following.kind()))
        && comment.text_position().is_end_of_line()
        && has_suppression_in_parentheses(&comment)
        && source_map.trimmed_source_range(following).start()
            <= source_map
                .source_range(comment.piece().text_range())
                .start()
    {
        return CommentPlacement::leading(following.clone(), comment);
    }

    // The parentheses around the expression of `yield (a)` and `(a)` without a `;` end with the
    // node that contains the expression.
    let preceding = comment
        .preceding_node()
        .and_then(|preceding| match preceding.kind() {
            JsSyntaxKind::JS_YIELD_ARGUMENT | JsSyntaxKind::JS_EXPRESSION_STATEMENT => {
                preceding.last_child()
            }
            _ => Some(preceding.clone()),
        });
    if let (Some(preceding), Some(source_map)) = (preceding, source_map)
        && comment.is_before_removed_r_paren()
        && has_suppression_comment(&preceding)
    {
        let comment_start = source_map
            .source_range(comment.piece().text_range())
            .start();
        if comment_start < source_map.trimmed_source_range(&preceding).end() {
            return CommentPlacement::trailing(preceding, comment);
        }
    }

    CommentPlacement::Default(comment)
}

/// An Astro `<!-- -->` between the last child and the closing tag leads the
/// closing tag; as a trailing line suffix it would flush inside `</name >`.
/// One attached to whitespace-only [`JsxText`] must move too, because the
/// child list elides such text without ever formatting it.
fn handle_jsx_closing_tag_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    if let Some(following) = comment.following_node()
        && matches!(
            following.kind(),
            JsSyntaxKind::JSX_CLOSING_ELEMENT | JsSyntaxKind::JSX_CLOSING_FRAGMENT
        )
    {
        return CommentPlacement::leading(following.clone(), comment);
    }

    let is_elided_text = |node: &JsSyntaxNode| {
        JsxText::cast_ref(node)
            .and_then(|text| text.value_token().ok())
            .is_some_and(|token| token.text_trimmed().trim().is_empty())
    };

    let is_stranded = comment.preceding_node().is_some_and(is_elided_text)
        || comment.following_node().is_some_and(is_elided_text)
        || is_elided_text(comment.enclosing_node());
    if is_stranded {
        let mut target = comment.following_node().cloned();
        while let Some(node) = &target
            && is_elided_text(node)
        {
            target = node.next_sibling();
        }
        if let Some(node) = target {
            return CommentPlacement::leading(node, comment);
        }
        let closing = comment.enclosing_node().ancestors().find_map(|node| {
            if let Some(element) = JsxElement::cast_ref(&node) {
                element.closing_element().ok().map(AstNode::into_syntax)
            } else if let Some(fragment) = JsxFragment::cast_ref(&node) {
                fragment.closing_fragment().ok().map(AstNode::into_syntax)
            } else {
                None
            }
        });
        if let Some(closing) = closing {
            return CommentPlacement::leading(closing, comment);
        }
    }

    CommentPlacement::Default(comment)
}

/// Moves the comments between a JSX attribute's `=` and a value on a later line before the `=`,
/// as dangling comments of the attribute. A line comment only moves if the value is a string and
/// the comment can't land in JSX text after the tag. Otherwise, all of these comments lead the
/// value.
///
/// ```jsx
/// <div attr= /* comment */
///   "foo" />;
/// ```
fn handle_jsx_attribute_initializer_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    let Some(initializer) = JsxAttributeInitializerClause::cast_ref(comment.enclosing_node())
    else {
        return CommentPlacement::Default(comment);
    };
    let (Ok(eq_token), Ok(value), Some(attribute)) = (
        initializer.eq_token(),
        initializer.value(),
        initializer.parent::<JsxAttribute>(),
    ) else {
        return CommentPlacement::Default(comment);
    };
    let Some(value_token) = value.syntax().first_token() else {
        return CommentPlacement::Default(comment);
    };

    let leading_trivia = value_token.leading_trivia();
    let is_value_on_later_line = leading_trivia
        .pieces()
        .rev()
        .take_while(|piece| !piece.is_comments())
        .any(|piece| piece.is_newline());
    if comment.preceding_node().is_some() || !is_value_on_later_line {
        return CommentPlacement::Default(comment);
    }

    let has_line_comment = eq_token
        .trailing_trivia()
        .pieces()
        .chain(leading_trivia.pieces())
        .filter_map(|piece| piece.as_comments())
        .any(|piece| JsCommentStyle::get_comment_kind(&piece).is_line());
    if has_line_comment {
        // The line comment breaks a tag with several attributes and prints before the next line
        // break in the tag. A tag with one attribute may stay on one line, so the comment prints
        // after it.
        let has_other_attributes = attribute
            .parent::<JsxAttributeList>()
            .is_some_and(|attributes| attributes.len() > 1);
        let stays_in_tag_or_can_leave = has_other_attributes
            || attribute
                .syntax()
                .grand_parent()
                .is_some_and(|tag| can_line_comment_leave_jsx_tag(&tag));
        if !matches!(value, AnyJsxAttributeValue::JsxString(_)) || !stays_in_tag_or_can_leave {
            return CommentPlacement::Default(comment);
        }
    }

    CommentPlacement::dangling(attribute.into_syntax(), comment)
}

/// Places a comment between two statements of a list. A comment followed by a statement on the
/// same line leads that statement. A comment after an empty statement trails the closest preceding
/// statement that isn't empty, unless other comments sit between them or before its `;`.
///
/// ```javascript
/// a; /* leads b */ b;
/// c; // trails c
/// ; // trails c
/// ```
fn handle_statement_list_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    let Some(preceding) = comment.preceding_node() else {
        return CommentPlacement::Default(comment);
    };
    let Some(list) = preceding.parent().filter(|parent| {
        matches!(
            parent.kind(),
            JsSyntaxKind::JS_STATEMENT_LIST | JsSyntaxKind::JS_MODULE_ITEM_LIST
        )
    }) else {
        return CommentPlacement::Default(comment);
    };

    let following_empty = comment
        .following_node()
        .is_some_and(|following| JsEmptyStatement::can_cast(following.kind()));

    match comment.text_position() {
        CommentTextPosition::SameLine if !following_empty => match comment.following_node() {
            Some(following) if following.parent().as_ref() == Some(&list) => {
                CommentPlacement::leading(following.clone(), comment)
            }
            _ => CommentPlacement::Default(comment),
        },
        CommentTextPosition::SameLine | CommentTextPosition::EndOfLine
            if following_empty || JsEmptyStatement::can_cast(preceding.kind()) =>
        {
            match statement_before_empty_statements(preceding) {
                // Own-line comments before the statement's `;` print after it on their own lines,
                // so the comment leads the next statement to stay on a line after them.
                Some(statement)
                    if statement
                        .last_token()
                        .filter(|token| token.kind() == JsSyntaxKind::SEMICOLON)
                        .is_some_and(|semicolon| semicolon.has_leading_comments())
                        && let Some(following) = comment
                            .following_node()
                            .filter(|following| following.parent().as_ref() == Some(&list)) =>
                {
                    CommentPlacement::leading(following.clone(), comment)
                }
                Some(statement) => CommentPlacement::trailing(statement, comment),
                None => CommentPlacement::Default(comment),
            }
        }
        _ => CommentPlacement::Default(comment),
    }
}

/// Places the comments between a statement's last token and its `;`, or before an empty statement,
/// so that they print after the `;`. A comment that starts its line leads the next statement or
/// member, unless other comments follow the `;` before it:
///
/// ```javascript
/// a = b /* trails the statement */;
/// a
/// /* leads b */ ;b
/// ```
fn handle_comment_before_semicolon(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    let (statement, semicolon) = match comment.following_node() {
        Some(following) if JsEmptyStatement::can_cast(following.kind()) => {
            let Some(semicolon) = following.first_token() else {
                return CommentPlacement::Default(comment);
            };
            (following.clone(), semicolon)
        }
        None => {
            let enclosing = comment.enclosing_node();
            let Some(semicolon) = comment
                .following_token()
                .filter(|token| token.kind() == JsSyntaxKind::SEMICOLON)
                .filter(|token| enclosing.last_token().as_ref() == Some(*token))
            else {
                return CommentPlacement::Default(comment);
            };
            // A bogus statement prints the comment as part of its source text. So does a suppressed
            // statement, unless its comments before the `;` print after the `;`.
            if ancestors_ending_with(enclosing, semicolon).any(|node| {
                node.kind().is_bogus()
                    || (has_suppression_comment(&node)
                        && statement_with_comments_after_semicolon(
                            semicolon,
                            comment.preceding_node(),
                        )
                        .is_none())
            }) {
                return CommentPlacement::Default(comment);
            }
            (
                outermost_ending_with(enclosing, semicolon),
                semicolon.clone(),
            )
        }
        Some(_) => return CommentPlacement::Default(comment),
    };

    // All comments in front of the `;` move together, and only if they start their line.
    let trivia = semicolon.leading_trivia();
    let starts_line = trivia
        .pieces()
        .take_while(|piece| !piece.is_comments())
        .any(|piece| piece.is_newline())
        || (comment.preceding_node().is_none() && JsEmptyStatement::can_cast(statement.kind()));
    let is_in_trivia = trivia
        .text_range()
        .contains_range(comment.piece().text_range());

    if !(starts_line && is_in_trivia) {
        if JsEmptyStatement::can_cast(statement.kind()) {
            return CommentPlacement::Default(comment);
        }
        return match statement_with_comments_after_semicolon(&semicolon, comment.preceding_node()) {
            Some(statement) => place_comment_after_semicolon(statement, comment),
            None => CommentPlacement::Default(comment),
        };
    }

    if !matches!(
        statement.parent().kind(),
        Some(
            JsSyntaxKind::JS_STATEMENT_LIST
                | JsSyntaxKind::JS_MODULE_ITEM_LIST
                | JsSyntaxKind::JS_DIRECTIVE_LIST
                | JsSyntaxKind::JS_CLASS_MEMBER_LIST
                | JsSyntaxKind::TS_TYPE_MEMBER_LIST
        )
    ) {
        return CommentPlacement::Default(comment);
    }

    let next = statement.siblings(Direction::Next).skip(1).find(|sibling| {
        !matches!(
            sibling.kind(),
            JsSyntaxKind::JS_EMPTY_STATEMENT | JsSyntaxKind::JS_EMPTY_CLASS_MEMBER
        ) || sibling
            .first_token()
            .is_some_and(|token| token.has_leading_comments())
    });
    if JsEmptyStatement::can_cast(statement.kind()) {
        return match next {
            Some(next) => CommentPlacement::leading(next, comment),
            None => CommentPlacement::Default(comment),
        };
    }

    // The comment trails the statement when other comments end the line of the `;` or of an empty
    // statement after it, or lead the next statement. That keeps all of them in order and on
    // their own lines. Like Prettier, the comments of a type member always trail it.
    if let Some(next) = next
        && statement.parent().kind() != Some(JsSyntaxKind::TS_TYPE_MEMBER_LIST)
        && !has_comments_before(&semicolon, &next)
    {
        return CommentPlacement::leading(next, comment);
    }

    // A `case` clause that ends with the statement is where the comment lands when formatted
    // again.
    let clause = statement
        .grand_parent()
        .filter(|clause| clause.last_token().as_ref() == Some(&semicolon))
        .filter(|clause| {
            matches!(
                clause.kind(),
                JsSyntaxKind::JS_CASE_CLAUSE | JsSyntaxKind::JS_DEFAULT_CLAUSE
            )
        });
    CommentPlacement::trailing(clause.unwrap_or(statement), comment)
}

/// Returns `true` if a comment ends the line of `semicolon`, follows an empty statement between
/// it and `next`, or leads `next`.
fn has_comments_before(semicolon: &JsSyntaxToken, next: &JsSyntaxNode) -> bool {
    let next_first_token = next.first_token();
    let mut token = semicolon.clone();
    while let Some(next_token) = token.next_token() {
        let counts_trailing = &token != semicolon
            || next_token
                .leading_trivia()
                .pieces()
                .take_while(|piece| !piece.is_comments())
                .any(|piece| piece.is_newline());
        if (token.has_trailing_comments() && counts_trailing) || next_token.has_leading_comments() {
            return true;
        }
        if next_first_token.as_ref() == Some(&next_token) {
            break;
        }
        token = next_token;
    }
    false
}

/// Returns the outermost statement or class member that `token` ends, if the comments before its
/// `;` print after the `;`. `token` is the `;`, or the last token of a statement without one.
/// `preceding` is the node before the comments.
fn statement_with_comments_after_semicolon(
    token: &JsSyntaxToken,
    preceding: Option<&JsSyntaxNode>,
) -> Option<JsSyntaxNode> {
    let parent = token.parent()?;
    let statement = outermost_ending_with(&parent, token);
    let is_exported = statement.kind() == JsSyntaxKind::JS_EXPORT;

    let prints = if token.kind() == JsSyntaxKind::SEMICOLON {
        prints_comments_after_semicolon(&parent, preceding, is_exported)
    } else {
        ancestors_ending_with(&parent, token)
            .any(|node| prints_comments_after_semicolon(&node, preceding, is_exported))
    };
    prints.then_some(statement)
}

/// Returns the statement or class member that `node` ends, if the comments after `node` print
/// after the statement's `;`.
fn statement_ending_with(node: &JsSyntaxNode) -> Option<JsSyntaxNode> {
    let last = node.last_token()?;
    let token = last
        .next_token()
        .filter(|token| token.kind() == JsSyntaxKind::SEMICOLON)
        .unwrap_or(last);
    statement_with_comments_after_semicolon(&token, Some(node))
}

/// Returns `true` if the comments before the `;` of `node` print after the `;`.
fn prints_comments_after_semicolon(
    node: &JsSyntaxNode,
    preceding: Option<&JsSyntaxNode>,
    is_exported: bool,
) -> bool {
    match node.kind() {
        JsSyntaxKind::JS_EXPRESSION_STATEMENT
        | JsSyntaxKind::JS_DIRECTIVE
        | JsSyntaxKind::JS_VARIABLE_STATEMENT
        | JsSyntaxKind::JS_VARIABLE_DECLARATION_CLAUSE
        | JsSyntaxKind::JS_RETURN_STATEMENT
        | JsSyntaxKind::JS_THROW_STATEMENT
        | JsSyntaxKind::JS_BREAK_STATEMENT
        | JsSyntaxKind::JS_CONTINUE_STATEMENT
        | JsSyntaxKind::JS_DEBUGGER_STATEMENT
        | JsSyntaxKind::JS_DO_WHILE_STATEMENT
        | JsSyntaxKind::JS_IMPORT
        | JsSyntaxKind::JS_EXPORT_DEFAULT_EXPRESSION_CLAUSE
        | JsSyntaxKind::JS_EXPORT_DEFAULT_DECLARATION_CLAUSE
        | JsSyntaxKind::JS_EXPORT_NAMED_CLAUSE
        | JsSyntaxKind::JS_EXPORT_FROM_CLAUSE
        | JsSyntaxKind::JS_EXPORT_NAMED_FROM_CLAUSE
        | JsSyntaxKind::JS_PROPERTY_CLASS_MEMBER
        | JsSyntaxKind::TS_PROPERTY_SIGNATURE_CLASS_MEMBER
        | JsSyntaxKind::TS_INITIALIZED_PROPERTY_SIGNATURE_CLASS_MEMBER
        | JsSyntaxKind::TS_METHOD_SIGNATURE_CLASS_MEMBER
        | JsSyntaxKind::TS_GETTER_SIGNATURE_CLASS_MEMBER
        | JsSyntaxKind::TS_SETTER_SIGNATURE_CLASS_MEMBER
        | JsSyntaxKind::TS_CONSTRUCTOR_SIGNATURE_CLASS_MEMBER => true,
        // Prettier keeps a comment after the return type of a signature before the `;`.
        JsSyntaxKind::TS_DECLARE_FUNCTION_DECLARATION
        | JsSyntaxKind::TS_DECLARE_FUNCTION_EXPORT_DEFAULT_DECLARATION
        | JsSyntaxKind::TS_METHOD_SIGNATURE_TYPE_MEMBER => {
            !preceding.is_some_and(|node| TsReturnTypeAnnotation::can_cast(node.kind()))
                || is_exported
        }
        JsSyntaxKind::TS_TYPE_ALIAS_DECLARATION => is_exported,
        _ => false,
    }
}

/// Returns `node`, or the tag expression of the JSX element `node`, if the formatter wraps it in
/// parentheses when it breaks: a JSX element in most positions, and a branch of a JSX chain.
fn wrapped_on_break(node: &JsSyntaxNode, source_type: JsFileSource) -> Option<JsSyntaxNode> {
    let node = node
        .parent()
        .filter(|parent| JsxTagExpression::can_cast(parent.kind()))
        .unwrap_or_else(|| node.clone());
    let is_wrapped = JsxTagExpression::cast_ref(&node)
        .is_some_and(|jsx| matches!(get_wrap_state(&jsx), WrapState::WrapOnBreak))
        || AnyJsExpression::cast_ref(&node)
            .is_some_and(|expression| is_wrapped_jsx_chain_branch(&expression, source_type));
    is_wrapped.then_some(node)
}

/// Makes `comment` a trailing comment of `statement`, which prints it after the statement's `;`.
/// A multi-line block comment after the consequent of an `if` with an `else` is printed before
/// the `else` instead, where it lands when formatted again.
fn place_comment_after_semicolon(
    statement: JsSyntaxNode,
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    if comment.kind().is_block()
        && let Some(if_statement) = statement.parent().and_then(JsIfStatement::cast)
        && if_statement.else_clause().is_some()
        && if_statement
            .consequent()
            .is_ok_and(|consequent| consequent.syntax() == &statement)
    {
        return CommentPlacement::dangling(if_statement.into_syntax(), comment);
    }
    CommentPlacement::trailing(statement, comment)
}

/// Returns `node` and its ancestors that end with `token`, up to the enclosing statement or member
/// list.
fn ancestors_ending_with(
    node: &JsSyntaxNode,
    token: &JsSyntaxToken,
) -> impl Iterator<Item = JsSyntaxNode> {
    let token = token.clone();
    node.ancestors().take_while(move |ancestor| {
        !matches!(
            ancestor.kind(),
            JsSyntaxKind::JS_STATEMENT_LIST
                | JsSyntaxKind::JS_MODULE_ITEM_LIST
                | JsSyntaxKind::JS_DIRECTIVE_LIST
                | JsSyntaxKind::JS_CLASS_MEMBER_LIST
                | JsSyntaxKind::TS_TYPE_MEMBER_LIST
        ) && ancestor.last_token().as_ref() == Some(&token)
    })
}

/// Returns the outermost node that contains `node` and ends with `token`, without leaving the
/// enclosing statement or member list. For the `;` of an `if` statement's body, that's the `if`
/// statement.
fn outermost_ending_with(node: &JsSyntaxNode, token: &JsSyntaxToken) -> JsSyntaxNode {
    ancestors_ending_with(node, token)
        .last()
        .unwrap_or_else(|| node.clone())
}

/// Returns `true` if a suppression comment precedes `node`.
fn has_suppression_comment(node: &JsSyntaxNode) -> bool {
    node.first_token().is_some_and(|token| {
        token
            .leading_trivia()
            .pieces()
            .filter_map(|piece| piece.as_comments())
            .any(|comment| JsCommentStyle::is_suppression(comment.text()))
    })
}

/// Places the comments around the `with` of import attributes. The comments before `with`, and
/// the comments after it when they're all block comments on its line, print before `with` as
/// trailing comments of the module source. The other comments after `with` print after the
/// statement, except that block comments before the `{` of non-empty attributes lead the first
/// entry.
fn handle_import_attributes_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    let Some(attributes) = comment
        .following_node()
        .and_then(JsImportAssertion::cast_ref)
        .or_else(|| JsImportAssertion::cast_ref(comment.enclosing_node()))
    else {
        return CommentPlacement::Default(comment);
    };
    let (Some(source), Ok(with_token), Ok(l_curly)) = (
        attributes
            .syntax()
            .prev_sibling()
            .filter(|node| AnyJsModuleSource::can_cast(node.kind())),
        attributes.with_token(),
        attributes.l_curly_token(),
    ) else {
        return CommentPlacement::Default(comment);
    };

    let start = comment.piece().text_range().start();
    let is_empty = attributes.assertions().is_empty();
    if !is_empty && start >= l_curly.text_trimmed_range().end() {
        return CommentPlacement::Default(comment);
    }
    if start < with_token.text_trimmed_range().start() {
        return CommentPlacement::trailing(source, comment);
    }

    match CommentsAfterWith::new(&attributes, &with_token, &l_curly) {
        CommentsAfterWith::OnLine => CommentPlacement::trailing(source, comment),
        CommentsAfterWith::BlockComments if !is_empty => CommentPlacement::Default(comment),
        CommentsAfterWith::BlockComments | CommentsAfterWith::LineComments => {
            match attributes.syntax().ancestors().find(|node| {
                matches!(
                    node.kind(),
                    JsSyntaxKind::JS_IMPORT | JsSyntaxKind::JS_EXPORT
                )
            }) {
                Some(statement) => CommentPlacement::trailing(statement, comment),
                None => CommentPlacement::Default(comment),
            }
        }
    }
}

/// The comments after the `with` of import attributes, up to its `{` or, for empty attributes, its
/// `}`.
enum CommentsAfterWith {
    /// Single-line block comments without a line break before them. They can move before `with`,
    /// which can't follow a line break.
    OnLine,
    /// Block comments, some after a line break or spanning lines.
    BlockComments,
    /// Comments that include a line comment.
    LineComments,
}

impl CommentsAfterWith {
    fn new(
        attributes: &JsImportAssertion,
        with_token: &JsSyntaxToken,
        l_curly: &JsSyntaxToken,
    ) -> Self {
        let r_curly = attributes
            .assertions()
            .is_empty()
            .then(|| attributes.r_curly_token().ok())
            .flatten();
        let inside_braces = r_curly.iter().flat_map(|r_curly| {
            l_curly
                .trailing_trivia()
                .pieces()
                .chain(r_curly.leading_trivia().pieces())
        });

        let mut result = Self::OnLine;
        let mut has_newline = false;
        for piece in with_token
            .trailing_trivia()
            .pieces()
            .chain(l_curly.leading_trivia().pieces())
            .chain(inside_braces)
        {
            if piece.is_newline() {
                has_newline = true;
            } else if let Some(comment) = piece.as_comments() {
                match JsCommentStyle::get_comment_kind(&comment) {
                    CommentKind::Line => return Self::LineComments,
                    CommentKind::InlineBlock if !has_newline => {}
                    CommentKind::InlineBlock | CommentKind::Block => result = Self::BlockComments,
                }
            }
        }
        result
    }
}

/// Returns `statement`, or the closest statement before it if it's an empty statement, as long as
/// no comment precedes the skipped empty statements.
fn statement_before_empty_statements(statement: &JsSyntaxNode) -> Option<JsSyntaxNode> {
    let mut current = statement.clone();
    while JsEmptyStatement::can_cast(current.kind()) {
        if current
            .first_token()
            .is_some_and(|token| token.has_leading_comments())
        {
            return None;
        }
        current = current.prev_sibling()?;
    }
    Some(current)
}

/// Makes a type cast comment before a `??` chain in a conditional a leading comment of the
/// chain's first operand, so that it stays inside the parentheses that the conditional adds around `??`:
/// `a ? b : (/** @type {A} */ (c) ?? d)`.
fn handle_nullish_type_cast_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    if !(is_type_comment(comment.piece()) || follows_type_comment(&comment))
        || comment.enclosing_node().kind() != JsSyntaxKind::JS_CONDITIONAL_EXPRESSION
    {
        return CommentPlacement::Default(comment);
    }

    let Some(mut chain) = comment.following_node().and_then(as_nullish_coalescing) else {
        return CommentPlacement::Default(comment);
    };
    let leftmost = loop {
        let Ok(left) = chain.left() else {
            return CommentPlacement::Default(comment);
        };
        match as_nullish_coalescing(left.syntax()) {
            Some(logical) => chain = logical,
            None => break left.into_syntax(),
        }
    };

    CommentPlacement::leading(leftmost, comment)
}

/// Returns `true` if a type cast comment precedes `comment` in the same gap before the following
/// node, so that the comments after a cast move with it.
fn follows_type_comment(comment: &DecoratedComment<JsLanguage>) -> bool {
    let Some(first_token) = comment.following_node().and_then(JsSyntaxNode::first_token) else {
        return false;
    };
    let start = comment.piece().text_range().start();
    first_token
        .prev_token()
        .iter()
        .flat_map(|token| token.trailing_trivia().pieces())
        .chain(first_token.leading_trivia().pieces())
        .filter_map(|piece| piece.as_comments())
        .take_while(|piece| piece.text_range().start() < start)
        .any(|piece| is_type_comment(&piece))
}

fn as_nullish_coalescing(node: &JsSyntaxNode) -> Option<JsLogicalExpression> {
    JsLogicalExpression::cast_ref(node)
        .filter(|logical| logical.operator() == Ok(JsLogicalOperator::NullishCoalescing))
}

/// Force end of line type cast comments to remain leading comments of the next node, if any
fn handle_typecast_comment(comment: DecoratedComment<JsLanguage>) -> CommentPlacement<JsLanguage> {
    match comment.following_node() {
        Some(following_node) if is_type_comment(comment.piece()) => {
            CommentPlacement::leading(following_node.clone(), comment)
        }
        _ => CommentPlacement::Default(comment),
    }
}

/// Makes comments after `=>` leading comments of the body.
fn handle_after_arrow_fat_arrow_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    if TsFunctionType::can_cast(comment.enclosing_node().kind()) {
        if let Some(following_node) = comment.following_node() {
            return CommentPlacement::leading(following_node.clone(), comment);
        }
        return CommentPlacement::Default(comment);
    }

    if let Some(arrow) = JsArrowFunctionExpression::cast_ref(comment.enclosing_node())
        && let Ok(fat_arrow) = arrow.fat_arrow_token()
        && comment.piece().text_range().start() >= fat_arrow.text_trimmed_range().end()
        && let Some(following) = comment.following_node()
    {
        return match JsFunctionBody::cast_ref(following) {
            Some(body) => place_function_body_comment(body, comment),
            None => CommentPlacement::leading(following.clone(), comment),
        };
    }

    CommentPlacement::Default(comment)
}

fn handle_after_arrow_param_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    let is_next_arrow = comment
        .following_token()
        .is_some_and(|token| token.kind() == JsSyntaxKind::FAT_ARROW);

    // Makes comments after the `(` and `=>` dangling comments
    // ```javascript
    // () /* comment */ => true
    // ```
    if JsArrowFunctionExpression::can_cast(comment.enclosing_node().kind()) && is_next_arrow {
        CommentPlacement::dangling(comment.enclosing_node().clone(), comment)
    } else {
        CommentPlacement::Default(comment)
    }
}

/// Places a comment whose preceding node is an array hole.
///
/// A hole has no tokens: its empty range sits right after the `,` before it, so every comment
/// up to the next element follows the hole.
/// - A comment after the hole's own `,` leads the next element, so it stays after that `,`.
///   When no element follows, an own-line comment gets the default placement and any other
///   comment leads the hole, so it prints before that `,`.
/// - An end-of-line comment before the hole's `,` trails the element before the hole, like
///   Prettier: `[a, // comment` followed by `, b]` keeps the comment after `a,`. When that
///   element is a hole too, a block comment leads the hole instead, so it stays between the
///   two commas.
/// - Otherwise, an end-of-line or own-line comment before the hole's `,` leads the first
///   element after the holes, like Prettier.
/// - A same-line comment before the hole's `,` leads the hole and stays before that `,`.
fn handle_array_hole_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    let Some(array_hole) = comment.preceding_node().and_then(JsArrayHole::cast_ref) else {
        return CommentPlacement::Default(comment);
    };
    let hole = array_hole.syntax();
    let is_after_separator = hole
        .next_sibling_or_token()
        .and_then(|element| element.into_token())
        .is_some_and(|separator| {
            separator.kind() == JsSyntaxKind::COMMA
                && separator.text_trimmed_range().end() <= comment.piece().text_range().start()
        });

    if is_after_separator {
        return match comment.following_node() {
            Some(following) => CommentPlacement::leading(following.clone(), comment),
            None if comment.text_position().is_own_line() => CommentPlacement::Default(comment),
            None => CommentPlacement::leading(hole.clone(), comment),
        };
    }

    match comment.text_position() {
        CommentTextPosition::SameLine => CommentPlacement::leading(hole.clone(), comment),
        text_position => {
            if text_position.is_end_of_line()
                && let Some(previous) = hole.prev_sibling()
            {
                // A block comment trailing a hole would print before that hole's `,`.
                if comment.kind().is_line() || !JsArrayHole::can_cast(previous.kind()) {
                    return CommentPlacement::trailing(previous, comment);
                }
                return CommentPlacement::leading(hole.clone(), comment);
            }

            let next_element = hole
                .siblings(Direction::Next)
                .skip(1)
                .find(|element| !JsArrayHole::can_cast(element.kind()));
            match next_element {
                Some(element) => CommentPlacement::leading(element, comment),
                None if text_position.is_own_line() => CommentPlacement::Default(comment),
                None => CommentPlacement::leading(hole.clone(), comment),
            }
        }
    }
}

/// Makes comments between a template's tag and its opening backtick dangling
/// comments of the template, so they print before the backtick.
fn handle_template_tag_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    if let Some(template) = JsTemplateExpression::cast_ref(comment.enclosing_node())
        && template.l_tick_token().ok().as_ref() == comment.following_token()
    {
        CommentPlacement::dangling(template.into_syntax(), comment)
    } else {
        CommentPlacement::Default(comment)
    }
}

/// Places comments between a signature's name, `?` or `new` and its `(`.
///
/// ```typescript
/// interface A {
///   m /* a */ ?(/* b */ x): string;
///   new /* c */ (): string; // printed as `new () /* c */ : string`
/// }
/// ```
fn handle_signature_parameters_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    let enclosing = comment.enclosing_node();

    if !matches!(
        enclosing.kind(),
        JsSyntaxKind::TS_METHOD_SIGNATURE_TYPE_MEMBER
            | JsSyntaxKind::TS_CONSTRUCT_SIGNATURE_TYPE_MEMBER
            | JsSyntaxKind::TS_CONSTRUCTOR_TYPE
    ) || comment
        .following_token()
        .is_none_or(|token| token.kind() != JsSyntaxKind::L_PAREN)
    {
        return CommentPlacement::Default(comment);
    }

    let Some(parameters) = comment.following_node().and_then(JsParameters::cast_ref) else {
        return CommentPlacement::Default(comment);
    };

    if let Some(first) = parameters.items().iter().next() {
        return match first {
            Ok(first) => CommentPlacement::leading(first.into_syntax(), comment),
            Err(_) => CommentPlacement::Default(comment),
        };
    }

    if let Some(preceding) = comment.preceding_node() {
        return CommentPlacement::trailing(preceding.clone(), comment);
    }

    let parameters = parameters.into_syntax();

    if let Some(annotation) = TsConstructSignatureTypeMember::cast_ref(enclosing)
        .and_then(|signature| signature.type_annotation())
    {
        CommentPlacement::leading(annotation.into_syntax(), comment)
    } else if enclosing.kind() == JsSyntaxKind::TS_CONSTRUCTOR_TYPE {
        CommentPlacement::trailing(parameters, comment)
    } else {
        CommentPlacement::dangling(parameters, comment)
    }
}

/// Places a block comment between the parameters and the return type annotation.
///
/// ```typescript
/// function f(a) /* c */ : string {}
/// // An end-of-line comment moves before `)`, or after the function's name without parameters.
/// function f(a /* c */): string {}
/// function f /* c */(): string {}
/// ```
fn handle_return_type_annotation_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    let Some(parameters) = comment.preceding_node().and_then(JsParameters::cast_ref) else {
        return CommentPlacement::Default(comment);
    };

    let Some(annotation) = comment.following_node().filter(|following| {
        TsReturnTypeAnnotation::can_cast(following.kind())
            || TsTypeAnnotation::can_cast(following.kind())
    }) else {
        return CommentPlacement::Default(comment);
    };

    if comment.kind().is_line() {
        return CommentPlacement::Default(comment);
    }

    if comment.text_position().is_end_of_line() {
        if let Some(last) = parameters.items().last() {
            return match last {
                Ok(last) => CommentPlacement::trailing(last.into_syntax(), comment),
                Err(_) => CommentPlacement::Default(comment),
            };
        }

        let has_name_before_parameters = matches!(
            comment.enclosing_node().kind(),
            JsSyntaxKind::JS_FUNCTION_DECLARATION
                | JsSyntaxKind::JS_FUNCTION_EXPRESSION
                | JsSyntaxKind::JS_FUNCTION_EXPORT_DEFAULT_DECLARATION
                | JsSyntaxKind::TS_DECLARE_FUNCTION_DECLARATION
                | JsSyntaxKind::TS_DECLARE_FUNCTION_EXPORT_DEFAULT_DECLARATION
                | JsSyntaxKind::TS_METHOD_SIGNATURE_TYPE_MEMBER
                | JsSyntaxKind::TS_METHOD_SIGNATURE_CLASS_MEMBER
        );

        if has_name_before_parameters && let Some(name) = parameters.syntax().prev_sibling() {
            return CommentPlacement::trailing(name, comment);
        }
    }

    CommentPlacement::leading(annotation.clone(), comment)
}

/// Makes comments inside a getter's `()` dangling comments of the getter.
fn handle_getter_parens_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    let is_getter = matches!(
        comment.enclosing_node().kind(),
        JsSyntaxKind::JS_GETTER_CLASS_MEMBER
            | JsSyntaxKind::JS_GETTER_OBJECT_MEMBER
            | JsSyntaxKind::TS_GETTER_SIGNATURE_CLASS_MEMBER
            | JsSyntaxKind::TS_GETTER_SIGNATURE_TYPE_MEMBER
    );

    if is_getter
        && comment
            .following_token()
            .is_some_and(|token| token.kind() == JsSyntaxKind::R_PAREN)
    {
        CommentPlacement::dangling(comment.enclosing_node().clone(), comment)
    } else {
        CommentPlacement::Default(comment)
    }
}

/// Makes a comment before the `)` of a parenthesized sequence or assignment a trailing comment
/// of its last operand, so that it stays inside the parentheses. When the formatter removes the
/// parentheses at the end of a statement, the comment trails the statement instead:
///
/// ```javascript
/// fn = () => (a, b /* comment */);
/// a = (b = c /* comment */); // prints `a = b = c; /* comment */`
/// ```
fn handle_parenthesized_trailing_comment(
    comment: DecoratedComment<JsLanguage>,
    source_type: JsFileSource,
) -> CommentPlacement<JsLanguage> {
    let (Some(preceding), None) = (comment.preceding_node(), comment.following_node()) else {
        return CommentPlacement::Default(comment);
    };

    if !comment.is_before_removed_r_paren() {
        return CommentPlacement::Default(comment);
    }

    // The parenthesized expression in `yield (a, b /* comment */)` and `(a, b /* comment */)`
    // without a `;` starts and ends with the node that contains it.
    let (preceding, enclosing) = match preceding.kind() {
        JsSyntaxKind::JS_YIELD_ARGUMENT | JsSyntaxKind::JS_EXPRESSION_STATEMENT => {
            match preceding.last_child() {
                Some(expression) => (expression, preceding.clone()),
                None => return CommentPlacement::Default(comment),
            }
        }
        _ => (preceding.clone(), comment.enclosing_node().clone()),
    };
    let preceding = &preceding;
    let enclosing = &enclosing;
    let is_last_child = enclosing.last_child().as_ref() == Some(preceding);

    // Comments before the `)` around JSX that include a line or own-line comment break the
    // parentheses that the formatter adds around it, and stay inside them together.
    if has_line_break_before_r_paren(&comment)
        && let Some(wrapped) = wrapped_on_break(preceding, source_type)
    {
        return CommentPlacement::trailing(wrapped, comment);
    }

    // The formatter drops the parentheses in `a = (b /* comment */);`, so the comment ends the
    // statement. Own-line comments already print after the `;`, unless they follow a moved
    // comment. So does a comment after the `)` of kept parentheses that end the statement:
    // `x || ((a, b) /* comment */);`. Like Prettier, a comment in the parentheses around a whole
    // expression statement also prints after the `;`: `(a, b); /* comment */`.
    let is_unary_argument = preceding.parent().kind() == Some(JsSyntaxKind::JS_UNARY_EXPRESSION);
    let keeps_own_parentheses = is_unary_argument
        || (matches!(
            preceding.kind(),
            JsSyntaxKind::JS_SEQUENCE_EXPRESSION | JsSyntaxKind::JS_ASSIGNMENT_EXPRESSION
        ) && keeps_parentheses(preceding)
            && enclosing.kind() != JsSyntaxKind::JS_EXPRESSION_STATEMENT
            && comment.parenthesized_node_before() != Some(preceding));

    // Like Prettier, the parentheses that `return` and `throw` print around a binary argument
    // that breaks keep the comments when one of them is a line or own-line comment.
    if matches!(
        enclosing.kind(),
        JsSyntaxKind::JS_RETURN_STATEMENT | JsSyntaxKind::JS_THROW_STATEMENT
    ) && AnyJsBinaryLikeExpression::can_cast(preceding.kind())
        && has_line_break_before_r_paren(&comment)
    {
        return CommentPlacement::trailing(preceding.clone(), comment);
    }

    if (!comment.text_position().is_own_line()
        || preceding
            .last_token()
            .is_some_and(|token| token.has_trailing_comments()))
        && !keeps_own_parentheses
        && let Some(statement) = statement_ending_with(preceding)
        && !preceding
            .ancestors()
            .skip(1)
            .take_while(|ancestor| ancestor != &statement)
            .any(|ancestor| keeps_parentheses(&ancestor))
    {
        return place_comment_after_semicolon(statement, comment);
    }

    let last_operand = if let Some(sequence) = JsSequenceExpression::cast_ref(preceding) {
        sequence.right()
    } else if let Some(assignment) = JsAssignmentExpression::cast_ref(preceding) {
        assignment.right()
    } else {
        return CommentPlacement::Default(comment);
    };

    // A line comment and the comments after it can't stay before the `)` when the parentheses
    // don't break around their content. Trailing the parent keeps them in order and stable:
    // `a = (b, c); // comment`.
    if comment.kind().is_line() || comment.text_position().is_own_line() {
        let parent = match enclosing.kind() {
            JsSyntaxKind::JS_ASSIGNMENT_EXPRESSION | JsSyntaxKind::JS_PROPERTY_OBJECT_MEMBER
                if is_last_child =>
            {
                Some(enclosing.clone())
            }
            // The head of an arrow chain, so that the chain stays on one line.
            JsSyntaxKind::JS_ARROW_FUNCTION_EXPRESSION
                if is_last_child && JsAssignmentExpression::can_cast(preceding.kind()) =>
            {
                enclosing
                    .ancestors()
                    .take_while(|node| node.kind() == JsSyntaxKind::JS_ARROW_FUNCTION_EXPRESSION)
                    .last()
            }
            JsSyntaxKind::JS_INITIALIZER_CLAUSE => enclosing.parent(),
            _ => None,
        };

        if let Some(parent) = parent {
            return CommentPlacement::trailing(parent, comment);
        }

        if comment.text_position().is_own_line() {
            return CommentPlacement::Default(comment);
        }
    }

    // The comment stays inside kept parentheses that end a statement, where it would otherwise
    // print before the `;`.
    let is_parenthesized_child = (keeps_own_parentheses
        && !is_unary_argument
        && !comment.kind().is_line()
        && statement_ending_with(preceding).is_some())
        || match enclosing.kind() {
            JsSyntaxKind::JS_ARROW_FUNCTION_EXPRESSION
            | JsSyntaxKind::JS_RETURN_STATEMENT
            | JsSyntaxKind::JS_ASSIGNMENT_EXPRESSION => is_last_child,
            JsSyntaxKind::JS_INITIALIZER_CLAUSE => enclosing
                .parent()
                .is_some_and(|parent| parent.kind() == JsSyntaxKind::JS_VARIABLE_DECLARATOR),
            _ => false,
        };

    match last_operand {
        Ok(last_operand) if is_parenthesized_child => {
            CommentPlacement::trailing(last_operand.into_syntax(), comment)
        }
        _ => CommentPlacement::Default(comment),
    }
}

/// Returns `true` if `comment`, or another comment in the same trivia before a removed `)`, is a
/// line comment or starts its line.
fn has_line_break_before_r_paren(comment: &DecoratedComment<JsLanguage>) -> bool {
    if comment.kind().is_line() || comment.text_position().is_own_line() {
        return true;
    }
    let Some(r_paren_offset) = comment.removed_r_paren_offset() else {
        return false;
    };
    let mut starts_line = false;
    comment
        .piece()
        .as_piece()
        .token()
        .trailing_trivia()
        .pieces()
        .take_while(|piece| piece.text_range().end() <= r_paren_offset)
        .any(|piece| {
            starts_line |= piece.is_newline();
            piece.as_comments().is_some_and(|comment| {
                starts_line || JsCommentStyle::get_comment_kind(&comment).is_line()
            })
        })
}

/// Returns `true` if the formatter prints parentheses around `node`. The argument of a unary
/// expression keeps them when it has comments.
fn keeps_parentheses(node: &JsSyntaxNode) -> bool {
    if node.parent().kind() == Some(JsSyntaxKind::JS_UNARY_EXPRESSION) {
        return true;
    }
    if JsSequenceExpression::can_cast(node.kind())
        && node.parent().kind().is_some_and(|kind| {
            matches!(
                kind,
                JsSyntaxKind::JS_RETURN_STATEMENT
                    | JsSyntaxKind::JS_THROW_STATEMENT
                    | JsSyntaxKind::JS_YIELD_ARGUMENT
                    | JsSyntaxKind::JS_ARROW_FUNCTION_EXPRESSION
            )
        })
    {
        return true;
    }
    match AnyTsType::cast_ref(node) {
        Some(AnyTsType::TsConditionalType(ty)) => ty.needs_parentheses(),
        Some(AnyTsType::TsConstructorType(ty)) => ty.needs_parentheses(),
        Some(AnyTsType::TsFunctionType(ty)) => ty.needs_parentheses(),
        Some(AnyTsType::TsInferType(ty)) => ty.needs_parentheses(),
        Some(AnyTsType::TsIntersectionType(ty)) => ty.needs_parentheses(),
        Some(AnyTsType::TsTypeOperatorType(ty)) => ty.needs_parentheses(),
        Some(AnyTsType::TsTypeofType(ty)) => ty.needs_parentheses(),
        Some(AnyTsType::TsUnionType(ty)) => ty.needs_parentheses(),
        Some(_) => false,
        None => {
            AnyJsExpression::cast_ref(node).is_some_and(|expression| expression.needs_parentheses())
        }
    }
}

/// Makes comments after `yield` leading comments of its argument, so that the space after `yield`
/// precedes them.
fn handle_yield_argument_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    match comment
        .following_node()
        .and_then(JsYieldArgument::cast_ref)
        .and_then(|argument| argument.expression().ok())
    {
        Some(expression) => CommentPlacement::leading(expression.into_syntax(), comment),
        None => CommentPlacement::Default(comment),
    }
}

fn handle_call_expression_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    // Comments between the callee and `(` stay before `(` when the call has no
    // arguments or when they share the callee's line with a line comment, which the
    // call follows with a line break.
    // ```javascript
    // a /* first */ // second
    // (b);
    // a /* comment */();
    // ```
    // Other comments become leading comments of the first argument.
    // ```javascript
    // a /* comment */ (b)
    // ```
    if let Some(arguments) = comment.following_node().and_then(JsCallArguments::cast_ref) {
        return match (arguments.args().first(), comment.preceding_node()) {
            (Some(Ok(_)), Some(preceding))
                if is_on_line_ending_with_line_comment(&comment, preceding, &arguments) =>
            {
                CommentPlacement::trailing(preceding.clone(), comment)
            }
            (Some(Ok(first)), _) => CommentPlacement::leading(first.into_syntax(), comment),
            (None, Some(preceding)) => CommentPlacement::trailing(preceding.clone(), comment),
            _ => CommentPlacement::dangling(arguments.into_syntax(), comment),
        };
    }

    // An own-line comment before the type arguments stays on its own line after the callee.
    // As a leading comment of the type arguments, it would print right after the callee
    // and become an end-of-line comment when formatted again.
    // ```typescript
    // a
    // // comment
    // <T>()
    // ```
    if comment.text_position().is_own_line()
        && matches!(
            comment.enclosing_node().kind(),
            JsSyntaxKind::JS_CALL_EXPRESSION | JsSyntaxKind::JS_NEW_EXPRESSION
        )
        && comment
            .following_node()
            .is_some_and(|following| TsTypeArguments::can_cast(following.kind()))
        && let Some(callee) = comment.preceding_node()
    {
        return CommentPlacement::trailing(callee.clone(), comment);
    }

    CommentPlacement::Default(comment)
}

/// Returns `true` if no line break separates `preceding` from `comment`, and the
/// last comment before the next line break, up to the `(` of `arguments`, is a
/// line comment.
///
/// A line break followed by a comment that must start a line doesn't end the line when
/// comments precede it, because the formatter moves such a comment to its own line:
/// `a /* b */ --> c` prints as `a /* b */` followed by `--> c` on the next line.
fn is_on_line_ending_with_line_comment(
    comment: &DecoratedComment<JsLanguage>,
    preceding: &JsSyntaxNode,
    arguments: &JsCallArguments,
) -> bool {
    let (Some(first_token), Ok(l_paren)) = (preceding.last_token(), arguments.l_paren_token())
    else {
        return false;
    };

    let mut pieces = first_token.trailing_trivia().pieces().collect::<Vec<_>>();
    let mut token = first_token.next_token();
    while let Some(current) = token {
        pieces.extend(current.leading_trivia().pieces());
        if current == l_paren {
            break;
        }
        pieces.extend(current.trailing_trivia().pieces());
        token = current.next_token();
    }

    let comment_range = comment.piece().text_range();
    let mut has_comment = false;
    let mut is_after_comment = false;
    let mut last_comment_is_line = false;

    for (index, piece) in pieces.iter().enumerate() {
        if piece.is_newline() {
            let is_before_line_start_comment = pieces[index + 1..]
                .iter()
                .find(|next| !next.is_whitespace())
                .and_then(|next| next.as_comments())
                .is_some_and(|next| JsCommentStyle::is_line_start_comment(&next));
            if has_comment && is_before_line_start_comment {
                continue;
            }
            break;
        }
        if let Some(piece_comment) = piece.as_comments() {
            has_comment = true;
            is_after_comment |= piece_comment.text_range() == comment_range;
            last_comment_is_line = JsCommentStyle::get_comment_kind(&piece_comment).is_line();
        }
    }

    is_after_comment && last_comment_is_line
}

fn handle_continue_break_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    // Make comments between `continue`/`break` and the label, leading comments of the label.
    // ```javascript
    // continue /* comment */ a;
    // ```
    if let Some(next) = comment.following_node()
        && next.kind() == JsSyntaxKind::JS_LABEL
    {
        return CommentPlacement::leading(next.clone(), comment);
    }

    let enclosing = comment.enclosing_node();

    if let (Some(preceding), Some(parent)) =
        (comment.preceding_node(), comment.enclosing_node().parent())
        && preceding.kind() == JsSyntaxKind::JS_LABEL
        && parent.kind() != JsSyntaxKind::JS_FOR_STATEMENT
    {
        return CommentPlacement::trailing(preceding.clone(), comment);
    }

    // Make comments between the `continue` and label token trailing comments
    // ```javascript
    // continue /* comment */ a;
    // ```
    // This differs from Prettier because other ASTs use an identifier for the label whereas Biome uses
    // a token.
    match enclosing.kind() {
        JsSyntaxKind::JS_CONTINUE_STATEMENT | JsSyntaxKind::JS_BREAK_STATEMENT => {
            match enclosing.parent() {
                // Make it the trailing of the parent if this is a single-statement body
                // to prevent that the comment becomes a trailing comment of the parent when re-formatting
                // ```javascript
                // for (;;) continue /* comment */;
                // ```
                Some(parent)
                    if matches!(
                        parent.kind(),
                        JsSyntaxKind::JS_FOR_STATEMENT
                            | JsSyntaxKind::JS_FOR_OF_STATEMENT
                            | JsSyntaxKind::JS_FOR_IN_STATEMENT
                            | JsSyntaxKind::JS_WHILE_STATEMENT
                            | JsSyntaxKind::JS_DO_WHILE_STATEMENT
                            | JsSyntaxKind::JS_IF_STATEMENT
                            | JsSyntaxKind::JS_WITH_STATEMENT
                            | JsSyntaxKind::JS_LABELED_STATEMENT
                    ) =>
                {
                    CommentPlacement::trailing(parent, comment)
                }
                _ => CommentPlacement::trailing(enclosing.clone(), comment),
            }
        }
        _ => CommentPlacement::Default(comment),
    }
}

/// Moves line comments after the `default` keyword into the block statement:
///
/// ```javascript
/// switch (x) {
///     default: // comment
///     {
///         break;
///     }
/// ```
///
/// All other same line comments will use `Default` placement if they have a preceding node.
/// ```javascript
/// switch(x) {
///     default:
///         a(); // asd
///         break;
/// }
/// ```
///
/// All other comments become `Dangling` comments that are handled inside of the default case
/// formatting.
fn handle_switch_default_case_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    if comment.enclosing_node().kind() != JsSyntaxKind::JS_DEFAULT_CLAUSE {
        return CommentPlacement::Default(comment);
    }

    if !comment.kind().is_line() {
        return CommentPlacement::dangling(comment.enclosing_node().clone(), comment);
    }

    let Some(block) = comment
        .following_node()
        .and_then(JsBlockStatement::cast_ref)
    else {
        if comment.preceding_node().is_some() {
            return CommentPlacement::Default(comment);
        }
        return CommentPlacement::dangling(comment.enclosing_node().clone(), comment);
    };

    place_block_statement_comment(block, comment)
}

fn handle_labelled_statement_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    match comment.enclosing_node().kind() {
        JsSyntaxKind::JS_LABELED_STATEMENT => {
            CommentPlacement::leading(comment.enclosing_node().clone(), comment)
        }
        _ => CommentPlacement::Default(comment),
    }
}

/// Moves comments in declaration statements to behind the identifier
///
/// ```javascript
/// declare module /* comment */ A {}
/// declare /* module */ global {}
/// ```
fn handle_declare_comment(comment: DecoratedComment<JsLanguage>) -> CommentPlacement<JsLanguage> {
    match (comment.enclosing_node().kind(), comment.following_node()) {
        // Check if it is a declare statement
        (JsSyntaxKind::TS_DECLARE_STATEMENT, Some(following)) => {
            match following.kind() {
                JsSyntaxKind::TS_GLOBAL_DECLARATION => {
                    // Global declarations have no identifier, so keep at default
                    CommentPlacement::Default(comment)
                }
                JsSyntaxKind::TS_MODULE_DECLARATION
                | JsSyntaxKind::TS_ENUM_DECLARATION
                | JsSyntaxKind::TS_INTERFACE_DECLARATION
                | JsSyntaxKind::TS_DECLARE_FUNCTION_DECLARATION
                | JsSyntaxKind::TS_TYPE_ALIAS_DECLARATION => {
                    // Move comment after the module keyword
                    // This is the first child of the module declaration which is the identifier
                    if let Some(first_child) = following.first_child() {
                        return CommentPlacement::leading(first_child.clone(), comment);
                    }
                    CommentPlacement::Default(comment)
                }
                JsSyntaxKind::JS_CLASS_DECLARATION => {
                    if let Some(first_child) = following.first_child()
                        && let Some(second_child) = first_child.next_sibling()
                    {
                        return CommentPlacement::leading(second_child.clone(), comment);
                    }
                    CommentPlacement::Default(comment)
                }
                JsSyntaxKind::JS_VARIABLE_DECLARATION_CLAUSE => {
                    let first_identifier = following
                        .descendants()
                        .find(|node| node.kind() == JsSyntaxKind::JS_IDENTIFIER_BINDING);
                    if let Some(first_identifier_exists) = first_identifier {
                        return CommentPlacement::leading(first_identifier_exists.clone(), comment);
                    }
                    CommentPlacement::Default(comment)
                }
                _ => CommentPlacement::Default(comment),
            }
        }
        _ => CommentPlacement::Default(comment),
    }
}

fn handle_class_comment(comment: DecoratedComment<JsLanguage>) -> CommentPlacement<JsLanguage> {
    // Make the comments after the `extends` or `implements` keyword trailing comments of the
    // preceding clause, type parameters, or id. Own line comments before an indented type list
    // lead the first type instead.
    // ```javascript
    // class a9 extends
    //   /* comment */
    // b {
    //   constructor() {}
    // }
    // ```
    if matches!(
        comment.enclosing_node().kind(),
        JsSyntaxKind::JS_EXTENDS_CLAUSE
            | JsSyntaxKind::TS_IMPLEMENTS_CLAUSE
            | JsSyntaxKind::TS_EXTENDS_CLAUSE
    ) {
        let moves_before_keyword = match comment.text_position() {
            CommentTextPosition::EndOfLine => true,
            CommentTextPosition::OwnLine => !has_indented_heritage_types(comment.enclosing_node()),
            CommentTextPosition::SameLine => false,
        };

        // An anonymous class without type parameters has only its decorators before the
        // clause, so the comment stays after the keyword.
        if moves_before_keyword
            && comment.preceding_node().is_none()
            && let Some(sibling) = comment
                .enclosing_node()
                .prev_sibling()
                .filter(|sibling| sibling.kind() != JsSyntaxKind::JS_DECORATOR_LIST)
        {
            return CommentPlacement::trailing(sibling, comment);
        }

        return CommentPlacement::Default(comment);
    }

    // ```javascript
    // @decorator
    // // comment
    // class Foo {}
    // ```
    if ((AnyJsClass::can_cast(comment.enclosing_node().kind())
        && comment
            .following_token()
            .is_some_and(|token| token.kind() == JsSyntaxKind::CLASS_KW))
        // ```javascript
        // @decorator
        // // comment
        // export class Foo {}
        // ```
        || comment.enclosing_node().kind() == JS_EXPORT)
        && let Some(preceding) = comment.preceding_node()
        && preceding.kind() == JsSyntaxKind::JS_DECORATOR
    {
        return CommentPlacement::trailing(preceding.clone(), comment);
    }

    let first_member = if let Some(class) = AnyJsClass::cast_ref(comment.enclosing_node()) {
        class.members().first().map(AstNode::into_syntax)
    } else if let Some(interface) = TsInterfaceDeclaration::cast_ref(comment.enclosing_node()) {
        interface.members().first().map(AstNode::into_syntax)
    } else {
        return CommentPlacement::Default(comment);
    };

    if comment.text_position().is_same_line() {
        // Handle same line comments in empty class bodies
        // ```javascript
        // class Test { /* comment */ }
        // ```
        if comment
            .following_token()
            .is_some_and(|token| token.kind() == JsSyntaxKind::R_CURLY)
            && first_member.is_none()
        {
            return CommentPlacement::dangling(comment.enclosing_node().clone(), comment);
        } else {
            return CommentPlacement::Default(comment);
        }
    }

    if let Some(following) = comment.following_node() {
        // Make comments preceding the first member leading comments of the member
        // ```javascript
        // class Test { /* comment */
        //      prop;
        // }
        // ```
        if let Some(member) = first_member
            && following == &member
        {
            return CommentPlacement::leading(member, comment);
        }

        if let Some(preceding) = comment.preceding_node() {
            // Make all comments between the id/type parameters and the extends clause trailing comments
            // of the id/type parameters
            //
            // ```javascript
            // class Test
            //
            // /* comment */ extends B {}
            // ```
            if matches!(
                following.kind(),
                JsSyntaxKind::JS_EXTENDS_CLAUSE
                    | JsSyntaxKind::TS_IMPLEMENTS_CLAUSE
                    | JsSyntaxKind::TS_EXTENDS_CLAUSE
            ) && !comment.text_position().is_same_line()
            {
                return CommentPlacement::trailing(preceding.clone(), comment);
            }
        }
    } else if first_member.is_none() {
        // Handle the case where there are no members, attach the comments as dangling comments.
        // ```javascript
        // class Test // comment
        // {
        // }
        // ```
        return CommentPlacement::dangling(comment.enclosing_node().clone(), comment);
    }

    CommentPlacement::Default(comment)
}

/// Returns `true` if the heritage `clause` prints its types on indented lines when they break,
/// which is the case when the declaration inherits from more than one type.
fn has_indented_heritage_types(clause: &JsSyntaxNode) -> bool {
    if let Some(clause) = TsImplementsClause::cast_ref(clause) {
        clause.types().len() > 1
            || clause
                .syntax()
                .prev_sibling()
                .is_some_and(|sibling| sibling.kind() == JsSyntaxKind::JS_EXTENDS_CLAUSE)
    } else if let Some(clause) = TsExtendsClause::cast_ref(clause) {
        clause.types().len() > 1
    } else {
        false
    }
}

/// Moves the comments before the `{` of an enum, namespace, or module into the body,
/// and keeps the comments of an empty enum inside its braces:
///
/// ```typescript
/// enum E // leads A
/// { A }
/// namespace N // leads a
/// { a }
/// ```
fn handle_declaration_body_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    if let Some(declaration) = TsEnumDeclaration::cast_ref(comment.enclosing_node()) {
        let members = declaration.members();
        let following_kind = comment.following_token().map(|token| token.kind());
        return match members.first() {
            None if following_kind == Some(JsSyntaxKind::R_CURLY)
                || (following_kind == Some(JsSyntaxKind::L_CURLY)
                    && !comment.text_position().is_same_line()) =>
            {
                CommentPlacement::dangling(declaration.into_syntax(), comment)
            }
            Some(Ok(member))
                if !comment.text_position().is_same_line()
                    && comment.following_node() == Some(member.syntax()) =>
            {
                CommentPlacement::leading(member.into_syntax(), comment)
            }
            _ => CommentPlacement::Default(comment),
        };
    }

    if comment.text_position().is_same_line()
        || !matches!(
            comment.enclosing_node().kind(),
            JsSyntaxKind::TS_MODULE_DECLARATION
                | JsSyntaxKind::TS_GLOBAL_DECLARATION
                | JsSyntaxKind::TS_EXTERNAL_MODULE_DECLARATION
        )
    {
        return CommentPlacement::Default(comment);
    }

    let Some(block) = comment.following_node().and_then(TsModuleBlock::cast_ref) else {
        return CommentPlacement::Default(comment);
    };

    let items = block.items();
    let first_non_empty = items.iter().find(|item| {
        !matches!(
            item,
            AnyJsModuleItem::AnyJsStatement(AnyJsStatement::JsEmptyStatement(_))
        )
    });

    match first_non_empty.or_else(|| items.first()) {
        Some(item) => CommentPlacement::leading(item.into_syntax(), comment),
        None => CommentPlacement::dangling(block.into_syntax(), comment),
    }
}

fn handle_method_comment(comment: DecoratedComment<JsLanguage>) -> CommentPlacement<JsLanguage> {
    let enclosing = comment.enclosing_node();

    let is_method = matches!(
        enclosing.kind(),
        JsSyntaxKind::JS_METHOD_CLASS_MEMBER
            | JsSyntaxKind::JS_METHOD_OBJECT_MEMBER
            | JsSyntaxKind::JS_SETTER_CLASS_MEMBER
            | JsSyntaxKind::JS_GETTER_CLASS_MEMBER
            | JsSyntaxKind::JS_SETTER_OBJECT_MEMBER
            | JsSyntaxKind::JS_GETTER_OBJECT_MEMBER
            | JsSyntaxKind::JS_CONSTRUCTOR_CLASS_MEMBER
    );

    if !is_method {
        return CommentPlacement::Default(comment);
    }

    // Move end of line and own line comments before the method body into the function
    // ```javascript
    // class Test {
    //   method() /* test */
    //  {}
    // }
    // ```
    if let Some(following) = comment.following_node()
        && let Some(body) = JsFunctionBody::cast_ref(following)
    {
        return place_function_body_comment(body, comment);
    }

    CommentPlacement::Default(comment)
}

/// Handle a all comments document.
/// See `blank.js`
fn handle_root_comments(comment: DecoratedComment<JsLanguage>) -> CommentPlacement<JsLanguage> {
    if let Some(root) = AnyJsRoot::cast_ref(comment.enclosing_node()) {
        let is_blank = match &root {
            AnyJsRoot::JsExpressionSnippet(_) => false,
            AnyJsRoot::JsExpressionTemplateRoot(_) => false,
            AnyJsRoot::JsSvelteDeclarationRoot(_) => false,
            AnyJsRoot::JsSvelteAwaitBindingRoot(_) => false,
            AnyJsRoot::JsSvelteEachBindingRoot(_) => false,
            AnyJsRoot::JsSvelteLegacyConstRoot(_) => false,
            AnyJsRoot::JsSvelteSnippetRoot(_) => false,
            AnyJsRoot::JsVueSlotPropsRoot(_) => false,
            AnyJsRoot::JsVueGenericRoot(_) => false,
            AnyJsRoot::JsxSingleTagRoot(_) => false,
            AnyJsRoot::JsModule(module) => {
                module.directives().is_empty() && module.items().is_empty()
            }
            AnyJsRoot::JsScript(script) => {
                script.directives().is_empty() && script.statements().is_empty()
            }
            AnyJsRoot::TsDeclarationModule(module) => {
                module.directives().is_empty() && module.items().is_empty()
            }
        };

        if is_blank {
            return CommentPlacement::leading(root.into_syntax(), comment);
        }
    }

    CommentPlacement::Default(comment)
}

fn handle_member_expression_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    let following = match comment.following_node() {
        Some(following)
            if matches!(
                comment.enclosing_node().kind(),
                JsSyntaxKind::JS_STATIC_MEMBER_EXPRESSION
                    | JsSyntaxKind::JS_COMPUTED_MEMBER_EXPRESSION
            ) =>
        {
            following
        }
        _ => return CommentPlacement::Default(comment),
    };

    // ```javascript
    // a
    // /* comment */.b
    // a
    // /* comment */[b]
    // ```
    if AnyJsName::can_cast(following.kind()) || JsIdentifierExpression::can_cast(following.kind()) {
        CommentPlacement::leading(comment.enclosing_node().clone(), comment)
    } else {
        CommentPlacement::Default(comment)
    }
}

fn handle_function_comment(comment: DecoratedComment<JsLanguage>) -> CommentPlacement<JsLanguage> {
    if !matches!(
        comment.enclosing_node().kind(),
        JsSyntaxKind::JS_FUNCTION_DECLARATION
            | JsSyntaxKind::JS_FUNCTION_EXPORT_DEFAULT_DECLARATION
            | JsSyntaxKind::JS_FUNCTION_EXPRESSION
    ) || !comment.kind().is_line()
    {
        return CommentPlacement::Default(comment);
    };

    let Some(body) = comment.following_node().and_then(JsFunctionBody::cast_ref) else {
        return CommentPlacement::Default(comment);
    };

    // Make line comments between the `)` token and the function body leading comments
    // of the first statement or dangling comments of the body.
    // ```javascript
    // function test() // comment
    // {
    //  console.log("Hy");
    // }
    // ```
    match body.statements().first() {
        Some(first) => CommentPlacement::leading(first.into_syntax(), comment),
        None => CommentPlacement::dangling(body.into_syntax(), comment),
    }
}

fn handle_conditional_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    let enclosing = comment.enclosing_node();

    let (conditional, following) = match (
        AnyJsConditional::cast_ref(enclosing),
        comment.following_node(),
    ) {
        (Some(conditional), Some(following)) => (conditional, following),
        _ => {
            return CommentPlacement::Default(comment);
        }
    };

    // Make end of line comments that come after an operator at the start of a line leading comments
    // of the consequent / alternate. After an operator on the line of the preceding operand, they
    // trail that operand.
    // ```javascript
    // a
    //   ? { x: 5 }
    //   : // becomes leading of alternate
    // 	{};
    //
    // a ? // remains trailing of `a`
    //   { x: 5 } : {};
    //
    // a // remains trailing, because it directly follows the node
    //   ? { x: 5 }
    //   : {};
    // ```
    let token = comment.piece().as_piece().token();
    let is_after_operator = conditional.colon_token().as_ref() == Ok(&token)
        || conditional.question_mark_token().as_ref() == Ok(&token);

    if is_after_operator && token.has_leading_newline() {
        return CommentPlacement::leading(following.clone(), comment);
    }

    CommentPlacement::Default(comment)
}

/// Makes a comment after a binary operator a leading comment of the right operand when a line
/// comment precedes the operator. Both comments then print before the operand at its indentation:
///
/// ```javascript
/// a = b + // 1
///   // 2
///   c;
/// ```
fn handle_binary_operator_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    let (Some(binary), Some(following)) = (
        AnyJsBinaryLikeExpression::cast_ref(comment.enclosing_node()),
        comment.following_node(),
    ) else {
        return CommentPlacement::Default(comment);
    };

    let Ok(operator) = binary.operator_token() else {
        return CommentPlacement::Default(comment);
    };

    let follows_line_comment = operator.prev_token().is_some_and(|token| {
        token
            .trailing_trivia()
            .pieces()
            .filter_map(|piece| piece.as_comments())
            .any(|comment| JsCommentStyle::get_comment_kind(&comment).is_line())
    });

    if follows_line_comment && comment.piece().as_piece().token() == operator {
        CommentPlacement::leading(following.clone(), comment)
    } else {
        CommentPlacement::Default(comment)
    }
}

fn handle_last_binary_operand_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    if comment.enclosing_node().kind() != JsSyntaxKind::JS_UNARY_EXPRESSION
        || comment.following_node().is_some()
        || !comment.kind().is_line()
        || comment.lines_before() > 0
        || comment.suppression_kind().is_some()
    {
        return CommentPlacement::Default(comment);
    }

    let Some(binary) = comment
        .preceding_node()
        .and_then(AnyJsBinaryLikeExpression::cast_ref)
    else {
        return CommentPlacement::Default(comment);
    };
    let Ok(right) = binary.right() else {
        return CommentPlacement::Default(comment);
    };

    // Crossing another comment would reorder comments. A newline can also belong
    // to a removed closing parenthesis, whose comment must stay outside.
    let follows_right = right.syntax().last_trailing_trivia().is_some_and(|trivia| {
        trivia
            .pieces()
            .find(|piece| !piece.is_whitespace())
            .is_some_and(|piece| piece.text_range() == comment.piece().text_range())
    });
    if !follows_right {
        return CommentPlacement::Default(comment);
    }

    let binary_start = binary.syntax().text_trimmed_range().start();
    let right_start = right.syntax().text_trimmed_range().start();
    let is_multiline = binary
        .syntax()
        .descendants_tokens(Direction::Next)
        .take_while(|token| token.text_trimmed_range().start() <= right_start)
        .any(|token| {
            token
                .leading_trivia()
                .pieces()
                .chain(token.trailing_trivia().pieces())
                .any(|piece| {
                    piece.is_newline()
                        && piece.text_range().start() >= binary_start
                        && piece.text_range().end() <= right_start
                })
                || (token.text_trimmed_range().start() < right_start
                    && matches!(
                        token.kind(),
                        JsSyntaxKind::JS_STRING_LITERAL | JsSyntaxKind::TEMPLATE_CHUNK
                    )
                    && (token.text_trimmed().contains('\n') || token.text_trimmed().contains('\r')))
        });

    // Keep a last-operand comment inside the precedence parentheses of a multiline
    // unary argument instead of attaching it to the whole binary expression.
    if is_multiline {
        return CommentPlacement::trailing(right.into_syntax(), comment);
    }

    CommentPlacement::Default(comment)
}

/// Places the comments before an `if` statement's `)` and before its `else`. A comment before
/// `else` trails a consequent that isn't a block when it is a single-line comment on the
/// consequent's line. Otherwise, it is a dangling comment of the `if` statement, which prints it
/// between the consequent and `else`:
///
/// ```javascript
/// if (a) b; // trails `b;`
/// else c;
/// if (a) {} /* dangling */ else {}
/// ```
fn handle_if_statement_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    let (Some(if_statement), Some(preceding), Some(following)) = (
        JsIfStatement::cast_ref(comment.enclosing_node()),
        comment.preceding_node(),
        comment.following_node(),
    ) else {
        return CommentPlacement::Default(comment);
    };

    if comment
        .following_token()
        .is_some_and(|token| token.kind() == JsSyntaxKind::R_PAREN)
    {
        return CommentPlacement::trailing(preceding.clone(), comment);
    }

    if following.kind() != JsSyntaxKind::JS_ELSE_CLAUSE {
        return CommentPlacement::Default(comment);
    }

    let trails_consequent = !JsBlockStatement::can_cast(preceding.kind())
        && !comment.kind().is_block()
        && !comment.text_position().is_own_line();
    if trails_consequent {
        CommentPlacement::trailing(preceding.clone(), comment)
    } else {
        CommentPlacement::dangling(if_statement.into_syntax(), comment)
    }
}

/// Makes a comment before the `)` of a `while` or `with` statement a trailing comment of the
/// condition or object.
fn handle_while_comment(comment: DecoratedComment<JsLanguage>) -> CommentPlacement<JsLanguage> {
    if let (Some(preceding), Some(_)) = (comment.preceding_node(), comment.following_node())
        && matches!(
            comment.enclosing_node().kind(),
            JsSyntaxKind::JS_WHILE_STATEMENT | JsSyntaxKind::JS_WITH_STATEMENT
        )
        && comment
            .following_token()
            .is_some_and(|token| token.kind() == JsSyntaxKind::R_PAREN)
    {
        return CommentPlacement::trailing(preceding.clone(), comment);
    }

    CommentPlacement::Default(comment)
}

/// Makes a comment between the head of a control-flow statement and its body a leading comment of
/// the body, which prints it after the head: `if (a) /* comment */ {}`. The head ends with `)`,
/// `else`, or `do`. In a `for` statement without clauses, the comments before the `)` lead the
/// body as well. After a label, only a comment on the line of an empty body leads it:
/// `label: /* comment */ ;`.
fn handle_statement_body_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    let Some(following) = comment.following_node() else {
        return CommentPlacement::Default(comment);
    };
    let enclosing = comment.enclosing_node();
    let (head_end, body) = if let Some(node) = JsIfStatement::cast_ref(enclosing) {
        (node.r_paren_token(), node.consequent())
    } else if let Some(node) = JsElseClause::cast_ref(enclosing) {
        (node.else_token(), node.alternate())
    } else if let Some(node) = JsWhileStatement::cast_ref(enclosing) {
        (node.r_paren_token(), node.body())
    } else if let Some(node) = JsWithStatement::cast_ref(enclosing) {
        (node.r_paren_token(), node.body())
    } else if let Some(node) = JsDoWhileStatement::cast_ref(enclosing) {
        (node.do_token(), node.body())
    } else if let Some(node) = JsForStatement::cast_ref(enclosing) {
        (node.r_paren_token(), node.body())
    } else if let Some(node) = JsForInStatement::cast_ref(enclosing) {
        (node.r_paren_token(), node.body())
    } else if let Some(node) = JsForOfStatement::cast_ref(enclosing) {
        (node.r_paren_token(), node.body())
    } else if let Some(node) = JsLabeledStatement::cast_ref(enclosing)
        && JsEmptyStatement::can_cast(following.kind())
        && comment.text_position().is_same_line()
    {
        (node.colon_token(), node.body())
    } else {
        return CommentPlacement::Default(comment);
    };

    let (Ok(head_end), Ok(body)) = (head_end, body) else {
        return CommentPlacement::Default(comment);
    };
    if body.syntax() != following {
        return CommentPlacement::Default(comment);
    }

    let is_after_head = comment.piece().text_range().start() >= head_end.text_trimmed_range().end();
    let is_in_empty_for_head =
        JsForStatement::can_cast(enclosing.kind()) && comment.preceding_node().is_none();
    if is_after_head || is_in_empty_for_head {
        CommentPlacement::leading(body.into_syntax(), comment)
    } else {
        CommentPlacement::Default(comment)
    }
}

fn handle_try_comment(comment: DecoratedComment<JsLanguage>) -> CommentPlacement<JsLanguage> {
    let following = match comment.following_node() {
        Some(following)
            if matches!(
                comment.enclosing_node().kind(),
                JsSyntaxKind::JS_TRY_STATEMENT | JsSyntaxKind::JS_TRY_FINALLY_STATEMENT
            ) =>
        {
            // Move comments before the `catch` or `finally` inside of the body
            // ```javascript
            // try {
            // }
            //  catch(e) {
            // }
            // // Comment 7
            // finally {}
            // ```
            let body = if let Some(catch) = JsCatchClause::cast_ref(following) {
                catch.body()
            } else if let Some(finally) = JsFinallyClause::cast_ref(following) {
                finally.body()
            } else {
                // Use an err, so that the following code skips over it
                Err(biome_rowan::SyntaxError::MissingRequiredChild)
            };

            //
            // ```javascript
            // try {
            // } /* comment catch {
            // }
            // ```
            if let Ok(body) = body {
                return place_block_statement_comment(body, comment);
            }

            following
        }
        Some(following)
            if matches!(
                comment.enclosing_node().kind(),
                JsSyntaxKind::JS_CATCH_CLAUSE | JsSyntaxKind::JS_FINALLY_CLAUSE
            ) =>
        {
            following
        }
        _ => return CommentPlacement::Default(comment),
    };

    // Move comments coming before the `{` inside of the block
    //
    // ```javascript
    // try /* test */ {
    // }
    // ```
    if let Some(block) = JsBlockStatement::cast_ref(following) {
        return place_block_statement_comment(block, comment);
    }

    CommentPlacement::Default(comment)
}

/// Makes a comment between the `{` and `}` of a `switch` statement without cases a dangling comment
/// of the statement, which prints it inside the braces.
fn handle_empty_switch_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    match JsSwitchStatement::cast_ref(comment.enclosing_node()) {
        Some(switch)
            if switch.cases().is_empty()
                && comment.following_node().is_none()
                && switch.l_curly_token().is_ok_and(|l_curly| {
                    comment.piece().text_range().start() >= l_curly.text_trimmed_range().end()
                }) =>
        {
            CommentPlacement::dangling(switch.into_syntax(), comment)
        }
        _ => CommentPlacement::Default(comment),
    }
}

/// Places the comments in the head of a `for`, `for...in`, or `for...of` statement. A comment
/// between the two sides of `in` or `of` trails the left side if it comes before the keyword, and
/// leads the right side otherwise. A comment before the `)` trails the clause before it, except
/// that an own-line comment, or a line comment before a body that isn't empty, leads the body of
/// a `for...in` or `for...of`:
///
/// ```javascript
/// for (a /* trails a */ of /* leads b */ b);
/// for (;; a /* trails a */);
/// for (a of b // leads the body
/// ) {}
/// ```
fn handle_for_comment(comment: DecoratedComment<JsLanguage>) -> CommentPlacement<JsLanguage> {
    let enclosing = comment.enclosing_node();
    let is_for_in_or_of = matches!(
        enclosing.kind(),
        JsSyntaxKind::JS_FOR_OF_STATEMENT | JsSyntaxKind::JS_FOR_IN_STATEMENT
    );
    if !is_for_in_or_of && enclosing.kind() != JsSyntaxKind::JS_FOR_STATEMENT {
        return CommentPlacement::Default(comment);
    }
    let (Some(preceding), Some(following)) = (comment.preceding_node(), comment.following_node())
    else {
        return CommentPlacement::Default(comment);
    };

    if is_for_in_or_of
        && let Some(keyword) = preceding
            .last_token()
            .and_then(|token| token.next_token())
            .filter(|token| matches!(token.kind(), JsSyntaxKind::IN_KW | JsSyntaxKind::OF_KW))
            .filter(|token| token.parent().as_ref() == Some(enclosing))
    {
        return if comment.piece().text_range().start() >= keyword.text_trimmed_range().end() {
            CommentPlacement::leading(following.clone(), comment)
        } else {
            CommentPlacement::trailing(preceding.clone(), comment)
        };
    }

    if enclosing.last_child().as_ref() != Some(following) {
        return CommentPlacement::Default(comment);
    }

    // Trailing the right side of `in` or `of` prints these comments after the `)`, from where
    // they move into the body when formatted again.
    let leads_body = is_for_in_or_of
        && (comment.text_position().is_own_line()
            || (comment.kind().is_line() && !JsEmptyStatement::can_cast(following.kind())));
    if leads_body {
        CommentPlacement::leading(following.clone(), comment)
    } else {
        CommentPlacement::trailing(preceding.clone(), comment)
    }
}

/// Keeps comments after the expression of an `as` or `satisfies` expression from breaking the
/// line before the keyword, which would end the statement. A multi-line block comment leads the
/// type. When the type is `const`, which doesn't print comments, it trails the whole expression,
/// or prints after the `;` of the statement that the expression ends. Other comments before
/// `const` trail the expression before `as`:
///
/// ```typescript
/// a as
///   /*
///    * comment
///    */
///   Type;
/// a as const; /*
///  * comment
///  */
/// a /* comment */ as const;
/// ```
fn handle_type_cast_expression_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    let enclosing = comment.enclosing_node();
    let (expression, ty) = if let Some(as_expression) = TsAsExpression::cast_ref(enclosing) {
        (as_expression.expression(), as_expression.ty())
    } else if let Some(satisfies) = TsSatisfiesExpression::cast_ref(enclosing) {
        (satisfies.expression(), satisfies.ty())
    } else {
        return CommentPlacement::Default(comment);
    };
    let (Ok(expression), Ok(ty)) = (expression, ty) else {
        return CommentPlacement::Default(comment);
    };
    if comment.preceding_node() != Some(expression.syntax()) {
        return CommentPlacement::Default(comment);
    }

    let is_const = TsAsExpression::can_cast(enclosing.kind())
        && matches!(&ty, AnyTsType::TsReferenceType(reference)
            if reference.syntax().text_trimmed() == "const");
    match (comment.kind(), is_const) {
        (CommentKind::Block, true) => {
            // The outermost expression that ends with `const` is where the comment lands when
            // formatted again.
            let last_token = enclosing.last_token();
            let target = enclosing
                .ancestors()
                .take_while(|node| {
                    node.last_token() == last_token && AnyJsExpression::can_cast(node.kind())
                })
                .last()
                .unwrap_or_else(|| enclosing.clone());
            match statement_ending_with(&target) {
                Some(statement) => place_comment_after_semicolon(statement, comment),
                None => CommentPlacement::trailing(target, comment),
            }
        }
        (CommentKind::Block, false) => CommentPlacement::leading(ty.into_syntax(), comment),
        (_, true) => CommentPlacement::trailing(expression.into_syntax(), comment),
        (_, false) => CommentPlacement::Default(comment),
    }
}

/// Returns the node that holds the type a comment comes before, and that type. A comment after
/// the `|` or `&` of a single-member union or intersection comes before the outermost such
/// wrapper, which prints only its member.
fn type_comment_container(
    comment: &DecoratedComment<JsLanguage>,
) -> Option<(JsSyntaxNode, AnyTsType)> {
    if comment.preceding_node().is_some() {
        return None;
    }
    let enclosing = comment.enclosing_node();
    if let Some(wrapper) = AnyTsType::cast_ref(enclosing)
        && single_member(&wrapper).is_some()
    {
        let top = single_member_wrapper_top(enclosing);
        return Some((top.parent()?, AnyTsType::cast(top)?));
    }
    let ty = comment.following_node().and_then(AnyTsType::cast_ref)?;
    Some((enclosing.clone(), ty))
}

/// Moves a line comment after the `:` of a property signature to the end of the member's line,
/// as a dangling comment of the member. This applies only to the single comment before a type that
/// has no comments after it; a union or intersection keeps the comment on its own line before it.
///
/// ```typescript
/// interface A {
///   property: B; // comment
/// }
/// ```
fn handle_property_signature_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    if !comment.kind().is_line() || JsCommentStyle::is_suppression(comment.piece().text()) {
        return CommentPlacement::Default(comment);
    }
    let Some((container, ty)) = type_comment_container(&comment) else {
        return CommentPlacement::Default(comment);
    };
    let Some(annotation) = TsTypeAnnotation::cast(container) else {
        return CommentPlacement::Default(comment);
    };
    let (Some(member), Ok(colon)) = (
        annotation.parent::<TsPropertySignatureTypeMember>(),
        annotation.colon_token(),
    ) else {
        return CommentPlacement::Default(comment);
    };
    let inner = single_member_type_inner(ty);
    if matches!(
        inner,
        AnyTsType::TsUnionType(_) | AnyTsType::TsIntersectionType(_)
    ) {
        return CommentPlacement::Default(comment);
    }

    // Moving one of several comments would reorder them, and printing it at the end of the line
    // would merge it with a line comment that the type or member ends with.
    let gap = TextRange::new(
        colon.text_trimmed_range().end(),
        inner.syntax().text_trimmed_range().start(),
    );
    let comment_start = comment.piece().text_range().start();
    let has_other_comments = member
        .syntax()
        .descendants_tokens(Direction::Next)
        .flat_map(|token| {
            token
                .leading_trivia()
                .pieces()
                .chain(token.trailing_trivia().pieces())
        })
        .filter_map(|piece| piece.as_comments())
        .any(|other| {
            let range = other.text_range();
            range.start() != comment_start
                && (gap.contains_range(range) || range.start() > comment_start)
        });
    if has_other_comments {
        return CommentPlacement::Default(comment);
    }

    CommentPlacement::dangling(member.into_syntax(), comment)
}

/// Makes an end-of-line comment after the `extends` or `=` of a type parameter a trailing comment
/// of the name or constraint type before it, so that the type moves to the next line:
///
/// ```typescript
/// function f<
///   T extends // comment
///     A | B,
/// >() {}
/// ```
fn handle_type_parameter_clause_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    let Some((clause, _)) = type_comment_container(&comment) else {
        return CommentPlacement::Default(comment);
    };
    if !matches!(
        clause.kind(),
        JsSyntaxKind::TS_TYPE_CONSTRAINT_CLAUSE | JsSyntaxKind::TS_DEFAULT_TYPE_CLAUSE
    ) || clause.parent().kind() != Some(JsSyntaxKind::TS_TYPE_PARAMETER)
    {
        return CommentPlacement::Default(comment);
    }
    let preceding = match clause.prev_sibling() {
        Some(preceding) => match TsTypeConstraintClause::cast(preceding) {
            Some(constraint) => constraint.ty().ok().map(AstNode::into_syntax),
            None => clause.prev_sibling(),
        },
        None => None,
    };
    match preceding {
        Some(preceding) => CommentPlacement::trailing(preceding, comment),
        None => CommentPlacement::Default(comment),
    }
}

/// Makes a comment between a destructuring pattern and its type annotation a leading comment of
/// the annotation, so that it stays before the `:`:
///
/// ```typescript
/// const [] // comment
/// : Foo = expr;
/// ```
fn handle_binding_pattern_annotation_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    match (comment.preceding_node(), comment.following_node()) {
        (Some(preceding), Some(following))
            if matches!(
                preceding.kind(),
                JsSyntaxKind::JS_OBJECT_BINDING_PATTERN | JsSyntaxKind::JS_ARRAY_BINDING_PATTERN
            ) && matches!(
                following.kind(),
                JsSyntaxKind::TS_TYPE_ANNOTATION | JsSyntaxKind::TS_DEFINITE_VARIABLE_ANNOTATION
            ) =>
        {
            CommentPlacement::leading(following.clone(), comment)
        }
        _ => CommentPlacement::Default(comment),
    }
}

fn handle_variable_declarator_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    let following = match comment.following_node() {
        Some(following) => following,
        None => return CommentPlacement::Default(comment),
    };

    fn is_complex_value(value: &JsSyntaxNode) -> bool {
        matches!(
            value.kind(),
            JsSyntaxKind::JS_OBJECT_EXPRESSION
                | JsSyntaxKind::JS_ARRAY_EXPRESSION
                | JsSyntaxKind::JS_TEMPLATE_EXPRESSION
                | JsSyntaxKind::TS_OBJECT_TYPE
                | JsSyntaxKind::TS_UNION_TYPE
        )
    }

    let enclosing = comment.enclosing_node();
    match enclosing.kind() {
        JsSyntaxKind::JS_ASSIGNMENT_EXPRESSION | JsSyntaxKind::TS_TYPE_ALIAS_DECLARATION
            // Makes all comments preceding objects/arrays/templates or block comments leading comments of these nodes.
            // ```javascript
            // let a = // comment
            // { };
            // ```
            if (is_complex_value(following) || !comment.kind().is_line()) => {
                return CommentPlacement::leading(following.clone(), comment);
            }
        JsSyntaxKind::JS_VARIABLE_DECLARATOR => {
            let variable_declarator = JsVariableDeclarator::unwrap_cast(enclosing.clone());

            match variable_declarator.initializer() {
                // ```javascript
                // let obj2 // Comment
                // = {
                //   key: 'val'
                // }
                // ```
                Some(initializer)
                    if initializer.syntax() == following
                        && initializer
                            .expression()
                            .is_ok_and(|expression| is_complex_value(expression.syntax())) =>
                {
                    return CommentPlacement::leading(initializer.into_syntax(), comment);
                }
                // Moves a block comment before `=` after it: `let a /* c */ = 1` becomes `let a = /* c */ 1`.
                Some(initializer)
                    if initializer.syntax() == following && !comment.kind().is_line() =>
                {
                    if let Ok(expression) = initializer.expression() {
                        return CommentPlacement::leading(expression.into_syntax(), comment);
                    }
                }
                _ => {
                    // fall through
                }
            }
        }
        JsSyntaxKind::JS_INITIALIZER_CLAUSE => {
            let parent_kind = enclosing.parent().kind();

            if matches!(
                parent_kind,
                Some(JsSyntaxKind::JS_VARIABLE_DECLARATOR | JsSyntaxKind::JS_PROPERTY_CLASS_MEMBER)
            ) {
                // When a line comment ends the line before `=`, a comment after `=` leads a
                // complex class property value, so that it prints on its own line before the value.
                let has_line_comment_before_eq = enclosing
                    .first_token()
                    .and_then(|eq| eq.prev_token())
                    .is_some_and(|token| {
                        token
                            .trailing_trivia()
                            .pieces()
                            .filter_map(|piece| piece.as_comments())
                            .any(|comment| JsCommentStyle::get_comment_kind(&comment).is_line())
                    });
                let not_complex = !is_complex_value(following)
                    || (parent_kind == Some(JsSyntaxKind::JS_PROPERTY_CLASS_MEMBER)
                        && !has_line_comment_before_eq);

                // Keep trailing comments with the id for variable declarators. Necessary because the value is wrapped
                // inside of an initializer clause.
                // ```javascript
                // let a = // comment
                //      b;
                // ```
                if not_complex
                    && !comment.suppression_kind().is_some_and(SuppressionKind::is_classic)
                    && comment.kind().is_line()
                    && comment.preceding_node().is_none()
                    && let Some(prev_node) = enclosing.prev_sibling()
                {
                    return CommentPlacement::trailing(prev_node, comment);
                }
            }
        }
        _ => {
            // fall through
        }
    }

    CommentPlacement::Default(comment)
}

fn handle_parameter_comment(comment: DecoratedComment<JsLanguage>) -> CommentPlacement<JsLanguage> {
    // Make all own line comments leading comments of the parameter
    // ```javascript
    // function a(
    //   b
    //   // comment
    //   = c
    // )
    // ```
    match comment.enclosing_node().kind() {
        JsSyntaxKind::JS_FORMAL_PARAMETER | JsSyntaxKind::TS_PROPERTY_PARAMETER => {
            // Keep decorator comments near the decorator
            // Attach leading parameter comments to the last decorator
            // ```javascript
            // class Foo {
            // 	method(
            // 	//leading own line
            // 	/*leading same line*/ @Decorator /*trailing*/
            // 	//leading own line between
            // 	/*leading same line between*/ @dec //trailing
            // 	/*leading parameter*/
            // 	parameter
            // 	) {}
            // }
            // ```
            if let Some(preceding_node) = comment.preceding_node() {
                if comment.following_node().kind() != Some(JsSyntaxKind::JS_DECORATOR) {
                    return CommentPlacement::trailing(preceding_node.clone(), comment);
                }
            } else if comment.text_position().is_own_line() {
                return CommentPlacement::leading(comment.enclosing_node().clone(), comment);
            }
        }
        JsSyntaxKind::JS_INITIALIZER_CLAUSE => {
            if let Some(parameter) = comment
                .enclosing_node()
                .parent()
                .and_then(JsFormalParameter::cast)
            {
                // Keep end of line comments after the `=` trailing comments of the id
                // ```javascript
                // function a(
                //   b = // test
                //     c
                // )
                // ```
                if comment.text_position().is_end_of_line() && comment.preceding_node().is_none() {
                    if let Ok(binding) = parameter.binding() {
                        return CommentPlacement::trailing(binding.into_syntax(), comment);
                    }
                } else if comment.text_position().is_own_line() {
                    return CommentPlacement::leading(parameter.into_syntax(), comment);
                }
            }
        }
        _ => {
            // fall through
        }
    }

    CommentPlacement::Default(comment)
}

/// Places comments in mapped types:
/// - before `[`: dangling comments of the mapped type, printed before the member;
/// - suppressions before the key, or before a key type on a later line: dangling comments, which
///   suppress the whole mapped type;
/// - other comments on their own line before the key type: trailing comments of the key type;
/// - after the key type or `as` clause, including after `]` on the same line: trailing comments
///   of it;
/// - on their own line between `]` and `:`: leading comments of the type after `:`.
///
/// ```typescript
/// type A = {
///   /* comment */
///   [a in A /* comment */]: string;
/// }
/// ```
fn handle_mapped_type_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    let Some(mapped_type) = TsMappedType::cast_ref(comment.enclosing_node()) else {
        return CommentPlacement::Default(comment);
    };

    let is_before_l_brack = mapped_type.l_brack_token().is_ok_and(|l_brack| {
        comment.piece().text_range().end() <= l_brack.text_trimmed_range().start()
    });
    let is_suppression_before_key = comment.following_node().kind()
        == Some(JsSyntaxKind::TS_TYPE_PARAMETER_NAME)
        && JsCommentStyle::is_suppression(comment.piece().text());
    if is_before_l_brack || is_suppression_before_key {
        return CommentPlacement::dangling(comment.enclosing_node().clone(), comment);
    }

    if !comment.text_position().is_same_line()
        && comment.preceding_node().kind() == Some(JsSyntaxKind::TS_TYPE_PARAMETER_NAME)
        && let Ok(keys_type) = mapped_type.keys_type()
        && comment.following_node() == Some(keys_type.syntax())
    {
        if JsCommentStyle::is_suppression(comment.piece().text()) {
            return CommentPlacement::dangling(comment.enclosing_node().clone(), comment);
        }
        if comment.text_position().is_own_line() {
            return CommentPlacement::trailing(keys_type.into_syntax(), comment);
        }
    }

    if let Some(preceding) = comment.preceding_node()
        && (preceding.kind() == JsSyntaxKind::TS_MAPPED_TYPE_AS_CLAUSE
            || mapped_type
                .keys_type()
                .is_ok_and(|keys_type| keys_type.syntax() == preceding))
    {
        let is_after_r_brack = mapped_type.r_brack_token().is_ok_and(|r_brack| {
            comment.piece().text_range().start() >= r_brack.text_trimmed_range().end()
        });
        if is_after_r_brack
            && comment.text_position().is_own_line()
            && let Some(ty) = mapped_type
                .mapped_type()
                .and_then(|annotation| annotation.ty().ok())
        {
            return CommentPlacement::leading(single_member_type_inner(ty).into_syntax(), comment);
        }
        return CommentPlacement::trailing(preceding.clone(), comment);
    }

    CommentPlacement::Default(comment)
}

/// Makes a comment before a type a leading comment of the node that prints it: the member of a
/// union or intersection with a single member, or the first member of a union for a single-line
/// block comment on the same line as the union:
///
/// ```typescript
/// type A =
///   | /* leads B */ B
///   | C;
/// ```
fn handle_type_leading_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    let Some(ty) = comment.following_node().and_then(AnyTsType::cast_ref) else {
        return CommentPlacement::Default(comment);
    };
    // Only comments that lead the following node by default.
    let leads_following = match comment.text_position() {
        CommentTextPosition::OwnLine => true,
        CommentTextPosition::EndOfLine => comment.preceding_node().is_none(),
        CommentTextPosition::SameLine => comment.preceding_node().is_none_or(|preceding| {
            preceding.text_range_with_trivia().end()
                != comment.piece().as_piece().token().text_range().end()
        }),
    };
    if !leads_following {
        return CommentPlacement::Default(comment);
    }
    let target = type_leading_comment_target(ty.clone(), &comment);
    if target == ty {
        CommentPlacement::Default(comment)
    } else {
        CommentPlacement::leading(target.into_syntax(), comment)
    }
}

/// Makes a comment after the `=` of a type alias a leading comment of the type, so that the type
/// moves to the next line after a line comment:
///
/// ```typescript
/// type A =
///   // comment
///   B;
/// ```
fn handle_type_alias_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    let Some(alias) = TsTypeAliasDeclaration::cast_ref(comment.enclosing_node()) else {
        return CommentPlacement::Default(comment);
    };
    let (Ok(eq_token), Ok(ty)) = (alias.eq_token(), alias.ty()) else {
        return CommentPlacement::Default(comment);
    };
    if comment.following_node() != Some(ty.syntax())
        || comment.piece().text_range().start() < eq_token.text_trimmed_range().end()
    {
        return CommentPlacement::Default(comment);
    }
    let target = type_leading_comment_target(ty, &comment);
    CommentPlacement::leading(target.into_syntax(), comment)
}

/// Returns the type that prints a comment placed directly before `ty`.
fn type_leading_comment_target(ty: AnyTsType, comment: &DecoratedComment<JsLanguage>) -> AnyTsType {
    let ty = single_member_type_inner(ty);
    let AnyTsType::TsUnionType(union) = &ty else {
        return ty;
    };
    if comment.kind() != CommentKind::InlineBlock
        || JsCommentStyle::is_suppression(comment.piece().text())
    {
        return ty;
    }
    let Some(following) = comment.following_node() else {
        return ty;
    };

    let top = single_member_wrapper_top(following);
    // A member of a union or intersection, or a parenthesized union, prints the comment outside
    // of the leading `|` or the parentheses.
    if matches!(
        top.parent().kind(),
        Some(
            JsSyntaxKind::TS_UNION_TYPE_VARIANT_LIST
                | JsSyntaxKind::TS_INTERSECTION_TYPE_ELEMENT_LIST
        )
    ) || TsUnionType::cast(top).is_some_and(|top| top.needs_parentheses())
    {
        return ty;
    }

    let Some(first_token) = following.first_token() else {
        return ty;
    };
    let prev_token = first_token.prev_token();
    let mut gap = prev_token
        .iter()
        .flat_map(|token| token.trailing_trivia().pieces())
        .chain(first_token.leading_trivia().pieces())
        .skip_while(|piece| piece.text_range() != comment.piece().text_range());
    let is_directly_before = gap.next().is_some() && gap.all(|piece| !piece.is_newline());

    match union.types().first() {
        Some(Ok(first)) if is_directly_before => single_member_type_inner(first),
        _ => ty,
    }
}

fn handle_union_type_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    match (comment.enclosing_node().kind(), comment.preceding_node()) {
        (JsSyntaxKind::TS_UNION_TYPE, Some(preceding)) => {
            CommentPlacement::trailing(preceding.clone(), comment)
        }
        _ => CommentPlacement::Default(comment),
    }
}

fn handle_import_export_specifier_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    let enclosing_node = comment.enclosing_node();

    match enclosing_node.kind() {
        // Make end of line or own line comments in the middle of an import specifier leading comments of that specifier
        // ```javascript
        // import { a //comment1
        // //comment2
        // //comment3
        // as b} from "";
        // ```
        JsSyntaxKind::JS_NAMED_IMPORT_SPECIFIER
        | JsSyntaxKind::JS_EXPORT_NAMED_SPECIFIER
        | JsSyntaxKind::JS_EXPORT_NAMED_SHORTHAND_SPECIFIER
        | JsSyntaxKind::JS_EXPORT_NAMED_FROM_SPECIFIER => {
            CommentPlacement::leading(enclosing_node.clone(), comment)
        }
        JsSyntaxKind::JS_EXPORT_AS_CLAUSE => {
            if let Some(parent) = enclosing_node.parent() {
                CommentPlacement::leading(parent, comment)
            } else {
                CommentPlacement::Default(comment)
            }
        }

        JsSyntaxKind::JS_EXPORT_NAMED_FROM_CLAUSE => {
            if let Some(following_token) = comment.following_token() {
                // if we are at the end of a list of import specifiers
                // and encounter a comment
                // ```javascript
                // import {
                //   MULTI,
                //   LINE,
                //   THING,
                //   // some comment here
                // } from 'foo'
                // - then attach it as a trailing comment to `THING`
                if matches!(following_token.kind(), JsSyntaxKind::R_CURLY)
                    && let Some(preceding) = comment.preceding_node()
                {
                    return CommentPlacement::trailing(preceding.clone(), comment);
                }
            }
            CommentPlacement::Default(comment)
        }

        _ => CommentPlacement::Default(comment),
    }
}

/// Makes the comments after an import or export specifier trailing comments of the specifier when
/// a line break follows them, unless only a blank line after them separates them from the next
/// specifier. Trailing
/// comments on their own line keep the blank line before them.
fn handle_specifier_list_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    // Comments after the braces of a named import trail its last specifier, like those after the
    // braces of a named export.
    let preceding = comment.preceding_node().and_then(|preceding| {
        match JsNamedImportSpecifiers::cast_ref(preceding) {
            Some(specifiers) => specifiers
                .specifiers()
                .last()
                .and_then(Result::ok)
                .map(AstNode::into_syntax),
            None => is_module_specifier(preceding.kind()).then(|| preceding.clone()),
        }
    });
    let (Some(preceding), Some(following_token)) = (preceding, comment.following_token()) else {
        return CommentPlacement::Default(comment);
    };

    let end = comment.piece().text_range().end();
    let mut has_line_break_after = false;
    let mut has_blank_line_before_comment = false;
    let mut lines = 0;
    for piece in following_token.leading_trivia().pieces() {
        if piece.is_newline() {
            lines += 1;
            if piece.text_range().start() >= end {
                has_line_break_after = true;
            }
        } else if piece.is_comments() {
            has_blank_line_before_comment |= lines > 1;
            lines = 0;
        }
    }

    // Leading comments keep a blank line between the comments and the next specifier, and
    // trailing comments keep the blank lines before and between the comments. The blank lines
    // before the comments win when there are both.
    let is_before_blank_line_and_specifier = lines > 1
        && !has_blank_line_before_comment
        && comment
            .following_node()
            .is_some_and(|following| is_module_specifier(following.kind()));
    if has_line_break_after && !is_before_blank_line_and_specifier {
        CommentPlacement::trailing(preceding, comment)
    } else {
        CommentPlacement::Default(comment)
    }
}

fn is_module_specifier(kind: JsSyntaxKind) -> bool {
    matches!(
        kind,
        JsSyntaxKind::JS_SHORTHAND_NAMED_IMPORT_SPECIFIER
            | JsSyntaxKind::JS_NAMED_IMPORT_SPECIFIER
            | JsSyntaxKind::JS_EXPORT_NAMED_SHORTHAND_SPECIFIER
            | JsSyntaxKind::JS_EXPORT_NAMED_SPECIFIER
            | JsSyntaxKind::JS_EXPORT_NAMED_FROM_SPECIFIER
    )
}

/// Attach comments before the `async` keyword or `*` token to the preceding node if it exists
/// to ensure these comments are placed before the `async` keyword or `*` token.
/// ```javascript
/// class Foo {
///    @decorator()
///    // comment
///    async method() {}
/// }
fn handle_class_method_comment(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    let enclosing_node = comment.enclosing_node();
    match enclosing_node.kind() {
        JsSyntaxKind::JS_METHOD_CLASS_MEMBER => {
            if let Some(following_token) = comment.following_token()
                && matches!(
                    following_token.kind(),
                    JsSyntaxKind::ASYNC_KW | JsSyntaxKind::STAR
                )
                && let Some(preceding) = comment.preceding_node()
            {
                return CommentPlacement::trailing(preceding.clone(), comment);
            }
            CommentPlacement::Default(comment)
        }
        _ => CommentPlacement::Default(comment),
    }
}

fn handle_import_named_clause_comments(
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    if let Some(source) = source_after_empty_named_specifiers(&comment) {
        return CommentPlacement::leading(source.into_syntax(), comment);
    }

    if comment.enclosing_node().kind() != JsSyntaxKind::JS_IMPORT_NAMED_CLAUSE {
        return CommentPlacement::Default(comment);
    }
    let Some(import_specifiers) = comment
        .preceding_node()
        .and_then(JsNamedImportSpecifiers::cast_ref)
    else {
        return CommentPlacement::Default(comment);
    };

    if comment.text_position() == CommentTextPosition::EndOfLine {
        // attach comments to the last specifier as trailing comments if comments are at the end of the line
        // ```javascript
        // import { a } from // comment
        // "foo"
        // ```
        if let Some(Ok(last_specifier)) = import_specifiers.specifiers().last() {
            return CommentPlacement::trailing(last_specifier.into_syntax(), comment);
        }
    } else {
        // attach comments to the import specifier as leading comments if comments are placed after the from keyword
        // ```javascript
        // import { a } from /* comment */
        // "foo"
        // ```
        let is_after_from_keyword = comment
            .following_token()
            .is_none_or(|token| token.kind() != JsSyntaxKind::FROM_KW);
        if is_after_from_keyword && let Some(following_node) = comment.following_node() {
            return CommentPlacement::leading(following_node.clone(), comment);
        }
    }
    CommentPlacement::Default(comment)
}

/// Returns the source of `import {} from "a"` or `import type {} from "a"` if `comment` is before
/// it, after `import`. Those comments lead the source: `import {} from /* comment */ "a"`.
fn source_after_empty_named_specifiers(
    comment: &DecoratedComment<JsLanguage>,
) -> Option<AnyJsModuleSource> {
    let enclosing = comment.enclosing_node();
    let clause = JsImportNamedClause::cast_ref(enclosing)
        .or_else(|| {
            comment
                .following_node()
                .and_then(JsImportNamedClause::cast_ref)
        })
        .or_else(|| {
            JsNamedImportSpecifiers::can_cast(enclosing.kind())
                .then(|| enclosing.parent().and_then(JsImportNamedClause::cast))
                .flatten()
        })?;

    let source = clause.source().ok()?;
    let is_empty = clause
        .named_specifiers()
        .is_ok_and(|specifiers| specifiers.specifiers().is_empty());
    let is_before_source =
        comment.piece().text_range().end() <= source.syntax().text_trimmed_range().start();
    (is_empty && is_before_source).then_some(source)
}

/// Makes `comment` a leading comment of the body's first directive or statement,
/// or a dangling comment of an empty body.
fn place_function_body_comment(
    body: JsFunctionBody,
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    if let Some(directive) = body.directives().first() {
        return CommentPlacement::leading(directive.into_syntax(), comment);
    }

    let first_non_empty = body
        .statements()
        .iter()
        .find(|statement| !matches!(statement, AnyJsStatement::JsEmptyStatement(_)));

    match first_non_empty {
        None => CommentPlacement::dangling(body.into_syntax(), comment),
        Some(statement) => CommentPlacement::leading(statement.into_syntax(), comment),
    }
}

fn place_block_statement_comment(
    block_statement: JsBlockStatement,
    comment: DecoratedComment<JsLanguage>,
) -> CommentPlacement<JsLanguage> {
    let first_non_empty = block_statement
        .statements()
        .iter()
        .find(|statement| !matches!(statement, AnyJsStatement::JsEmptyStatement(_)));

    match first_non_empty {
        None => CommentPlacement::dangling(block_statement.into_syntax(), comment),
        Some(statement) => CommentPlacement::leading(statement.into_syntax(), comment),
    }
}

/// Returns `true` if `comment` is a [Closure type comment](https://github.com/google/closure-compiler/wiki/Types-in-the-Closure-Type-System)
/// or [TypeScript type comment](https://www.typescriptlang.org/docs/handbook/jsdoc-supported-types.html#type)
pub(crate) fn is_type_comment(comment: &SyntaxTriviaPieceComments<JsLanguage>) -> bool {
    let text = comment.text();

    // Must be a `/**` comment
    if !text.starts_with("/**") {
        return false;
    }

    text.trim_start_matches("/**")
        .trim_end_matches("*/")
        .split_whitespace()
        .any(|word| {
            match word
                .strip_prefix("@type")
                .or_else(|| word.strip_prefix("@satisfies"))
            {
                Some(after) => after.is_empty() || after.starts_with('{'),
                None => false,
            }
        })
}
