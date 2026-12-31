use crate::utils::batch::JsBatchMutation;
use biome_analyze::{ApplySuppression, SuppressionAction};
use biome_js_factory::make::{jsx_expression_child, jsx_ident, jsx_text, token};
use biome_js_syntax::jsx_ext::AnyJsxElement;
use biome_js_syntax::{
    AnyJsxChild, JsLanguage, JsSyntaxKind, JsSyntaxToken, JsxChildList, JsxElement,
    JsxOpeningElement, JsxSelfClosingElement, JsxText, T,
};
use biome_rowan::{AstNode, BatchMutation, TextRange, TriviaPieceKind};

/// Inserts `jsx_comment` before the line containing `byte_offset` inside `jsx_text_node`,
/// preserving existing indentation and line endings. Returns `false` when no newline
/// precedes `byte_offset` inside the text node.
fn insert_suppression_before_line_in_jsx_text(
    mutation: &mut BatchMutation<JsLanguage>,
    jsx_text_node: &JsxText,
    byte_offset: usize,
    jsx_comment: AnyJsxChild,
) -> bool {
    let Ok(value_token) = jsx_text_node.value_token() else {
        return false;
    };
    let text = value_token.text();
    let bytes = text.as_bytes();
    let end = byte_offset.min(bytes.len());
    // Search raw bytes so offsets derived from ASCII delimiters stay on UTF-8 boundaries.
    let Some(nl_idx) = bytes[..end].iter().rposition(|&b| b == b'\n') else {
        return false;
    };
    let line_end_before = if nl_idx > 0 && bytes[nl_idx - 1] == b'\r' {
        nl_idx - 1
    } else {
        nl_idx
    };
    let line_start = nl_idx + 1;
    let indent_len = bytes[line_start..]
        .iter()
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .count();
    let new_children = [
        AnyJsxChild::JsxText(jsx_text(JsSyntaxToken::new_detached(
            JsSyntaxKind::JSX_TEXT_LITERAL,
            &text[..line_start + indent_len],
            [],
            [],
        ))),
        jsx_comment,
        AnyJsxChild::JsxText(jsx_text(JsSyntaxToken::new_detached(
            JsSyntaxKind::JSX_TEXT_LITERAL,
            &text[line_end_before..],
            [],
            [],
        ))),
    ];
    mutation.add_jsx_elements_replacing_element(
        &AnyJsxChild::JsxText(jsx_text_node.clone()),
        new_children,
    )
}

/// Walks backwards within the current line to insert `jsx_comment` before the line's
/// leading indentation in an earlier `JsxText` sibling inside a `JsxChildList`.
fn insert_suppression_in_preceding_jsx_text_line(
    mutation: &mut BatchMutation<JsLanguage>,
    mut token: JsSyntaxToken,
    jsx_comment: &AnyJsxChild,
) -> bool {
    while let Some(prev) = token.prev_token() {
        if prev
            .trailing_trivia()
            .pieces()
            .any(|piece| piece.is_newline() || piece.text().contains('\n'))
        {
            return false;
        }
        if let Some(prev_jsx_text) = prev.parent().and_then(JsxText::cast)
            && prev_jsx_text
                .syntax()
                .parent()
                .is_some_and(|gp| JsxChildList::can_cast(gp.kind()))
            && insert_suppression_before_line_in_jsx_text(
                mutation,
                &prev_jsx_text,
                prev.text().len(),
                jsx_comment.clone(),
            )
        {
            return true;
        }
        if prev.kind() != JsSyntaxKind::JSX_TEXT_LITERAL && prev.text_trimmed().contains('\n') {
            return false;
        }
        if prev
            .leading_trivia()
            .pieces()
            .any(|piece| piece.is_newline() || piece.text().contains('\n'))
        {
            return false;
        }
        token = prev;
    }
    false
}

/// Creates a new [JsxText], where its content are the computed spaces from `current_element`.
///
/// This new element will serve as trailing "newline" for the suppression comment.
fn make_indentation_from_jsx_element(current_element: &JsxText) -> JsxText {
    if let Ok(text) = current_element.value_token() {
        let bytes = text.text().bytes();
        let mut newlines = 0;
        let mut spaces = 0;
        let mut string_found = false;
        for byte in bytes {
            if byte == b'\"' {
                if string_found {
                    string_found = false;
                } else {
                    string_found = true;
                    continue;
                }
            }
            if string_found {
                continue;
            }

            if matches!(byte, b'\r' | b'\n') {
                newlines += 1;
            }
            if matches!(byte, b' ') && newlines == 1 && !string_found {
                spaces += 1;
            }
        }

        let content = format!("\n{}", " ".repeat(spaces));
        jsx_text(jsx_ident(content.as_str()))
    } else {
        jsx_text(jsx_ident("\n"))
    }
}

pub struct JsSuppressionAction;

impl SuppressionAction for JsSuppressionAction {
    type Language = JsLanguage;

    fn find_token_for_inline_suppression(
        &self,
        token: JsSyntaxToken,
    ) -> Option<ApplySuppression<Self::Language>> {
        let mut apply_suppression = ApplySuppression {
            token_has_trailing_comments: false,
            token_to_apply_suppression: token.clone(),
            should_insert_leading_newline: false,
        };
        let mut current_token = token;
        let mut should_insert_leading_newline = loop {
            let trivia = current_token.leading_trivia();
            // There are some tokens that might contains newlines in their tokens, only
            // few nodes matches this criteria. If the token is inside one of those nodes,
            // then we check its content.
            let nodes_that_might_contain_newlines = current_token.parent().is_some_and(|node| {
                matches!(
                    node.kind(),
                    JsSyntaxKind::JSX_TEXT
                        | JsSyntaxKind::JS_STRING_LITERAL
                        | JsSyntaxKind::TEMPLATE_CHUNK
                )
            });
            if current_token
                .trailing_trivia()
                .pieces()
                .any(|trivia| trivia.kind().is_multiline_comment())
            {
                break true;
            } else if trivia.pieces().any(|trivia| trivia.is_newline())
                || (nodes_that_might_contain_newlines
                    && current_token.text_trimmed().contains(['\n', '\r']))
            {
                break false;
            } else if matches!(current_token.kind(), JsSyntaxKind::DOLLAR_CURLY) {
                if let Some(next_token) = current_token.next_token() {
                    current_token = next_token;
                    break false;
                }
            } else if let Some(token) = current_token.prev_token() {
                current_token = token;
            } else {
                break true;
            }
        };
        // If the flag has been set to `true`, it means we are at the beginning of the file.
        if !should_insert_leading_newline {
            // Still, if there's a multiline comment, we want to try to attach the suppression comment
            // to the existing multiline comment without newlines.
            should_insert_leading_newline = current_token
                .leading_trivia()
                .pieces()
                .all(|piece| !piece.kind().is_multiline_comment());
        }

        apply_suppression.should_insert_leading_newline = should_insert_leading_newline;
        apply_suppression.token_has_trailing_comments = current_token
            .trailing_trivia()
            .pieces()
            .any(|trivia| trivia.kind().is_multiline_comment());
        apply_suppression.token_to_apply_suppression = current_token;

        Some(apply_suppression)
    }

    /// Considering that the detection of suppression comments in the linter is "line based", the function starts
    /// querying the node covered by the text range of the diagnostic, until it finds the first token that has a newline
    /// among its leading trivia.
    ///
    /// There are some edge cases:
    /// - JSX elements might have newlines in their content;
    /// - JS templates are an exception to the rule. JS templates might contain expressions inside their
    ///   content, and those expressions can contain diagnostics. The function uses the token `${` as boundary
    ///   and tries to place the suppression comment after it;
    fn apply_inline_suppression(
        &self,
        mutation: &mut BatchMutation<Self::Language>,
        apply_suppression: ApplySuppression<Self::Language>,
        suppression_text: &str,
        suppression_reason: &str,
        diagnostic_text_range: &TextRange,
    ) {
        let ApplySuppression {
            token_to_apply_suppression,
            token_has_trailing_comments,
            should_insert_leading_newline,
        } = apply_suppression;

        let leading_trivia: Vec<_> = token_to_apply_suppression
            .leading_trivia()
            .pieces()
            .collect();
        if let Some(comment_index) = leading_trivia.iter().position(|piece| {
            piece.is_comments() && piece.text_range().contains_range(*diagnostic_text_range)
        }) {
            let comment = format!("// {suppression_text}: {suppression_reason}");
            let indentation_start = leading_trivia[..comment_index]
                .iter()
                .rposition(|piece| !piece.is_whitespace())
                .map_or(0, |index| index + 1);
            let mut trivia: Vec<_> = leading_trivia[..comment_index]
                .iter()
                .map(|piece| (piece.kind(), piece.text()))
                .collect();
            trivia.extend([
                (TriviaPieceKind::SingleLineComment, comment.as_str()),
                (TriviaPieceKind::Newline, "\n"),
            ]);
            trivia.extend(
                leading_trivia[indentation_start..comment_index]
                    .iter()
                    .map(|piece| (piece.kind(), piece.text())),
            );
            trivia.extend(
                leading_trivia[comment_index..]
                    .iter()
                    .map(|piece| (piece.kind(), piece.text())),
            );

            let new_token = token_to_apply_suppression
                .clone()
                .with_leading_trivia(trivia);
            mutation.replace_token_discard_trivia(token_to_apply_suppression, new_token);
            return;
        }

        // we check if the token that has the newline is inside a JSX element: JsxOpeningElement or JsxSelfClosingElement
        let current_jsx_element = token_to_apply_suppression.parent().filter(|parent| {
            AnyJsxElement::can_cast(parent.kind()) || JsxText::can_cast(parent.kind())
        });

        // When inside a JSX element, we have to apply different logics when applying suppression comments.
        // Newlines are inside JsxText.
        if let Some(current_jsx_element) = current_jsx_element {
            // quick check is the element is inside a list
            if current_jsx_element
                .parent()
                .is_some_and(|p| JsxChildList::can_cast(p.kind()))
            {
                let jsx_comment = jsx_expression_child(
                    token(T!['{']).with_trailing_trivia([(
                        TriviaPieceKind::SingleLineComment,
                        format!("/** {suppression_text}: {suppression_reason} */").as_str(),
                    )]),
                    token(T!['}']),
                )
                .build();
                if let Some(current_element) = JsxOpeningElement::cast_ref(&current_jsx_element) {
                    if let Some(parent) = current_element.parent::<JsxElement>() {
                        mutation.add_jsx_elements_before_element(
                            &parent.into(),
                            [AnyJsxChild::JsxExpressionChild(jsx_comment)],
                        );
                    }
                } else if let Some(current_element) =
                    JsxSelfClosingElement::cast_ref(&current_jsx_element)
                {
                    mutation.add_jsx_elements_before_element(
                        &AnyJsxChild::JsxSelfClosingElement(current_element),
                        [AnyJsxChild::JsxExpressionChild(jsx_comment)],
                    );
                } else if let Some(current_element) = JsxText::cast_ref(&current_jsx_element) {
                    // Diagnostics inside the text node must be suppressed before
                    // the offending line rather than after the whole node, or
                    // the inserted comment never covers them.
                    if let Ok(value_token) = current_element.value_token()
                        && value_token
                            .text_range()
                            .contains(diagnostic_text_range.start())
                    {
                        let text = value_token.text();
                        let rel_start = usize::from(
                            diagnostic_text_range.start() - value_token.text_range().start(),
                        );
                        let jsx_comment = AnyJsxChild::JsxExpressionChild(jsx_comment);
                        if insert_suppression_before_line_in_jsx_text(
                            mutation,
                            &current_element,
                            rel_start,
                            jsx_comment.clone(),
                        ) {
                            return;
                        }
                        // Keep leading horizontal whitespace attached to the previous
                        // JSX sibling instead of inserting a newline that would trim it.
                        if text
                            .as_bytes()
                            .first()
                            .is_some_and(|b| matches!(b, b' ' | b'\t'))
                            && insert_suppression_in_preceding_jsx_text_line(
                                mutation,
                                value_token.clone(),
                                &jsx_comment,
                            )
                        {
                            return;
                        }
                        let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
                        let new_children = [
                            jsx_comment,
                            AnyJsxChild::JsxText(jsx_text(JsSyntaxToken::new_detached(
                                JsSyntaxKind::JSX_TEXT_LITERAL,
                                &format!("{newline}{text}"),
                                [],
                                [],
                            ))),
                        ];
                        mutation.add_jsx_elements_replacing_element(
                            &AnyJsxChild::JsxText(current_element),
                            new_children,
                        );
                    } else {
                        // We want to add an additional JsxText to keep the indentation
                        let indentation_text = make_indentation_from_jsx_element(&current_element);
                        mutation.add_jsx_elements_after_element(
                            &AnyJsxChild::JsxText(current_element),
                            [
                                AnyJsxChild::JsxExpressionChild(jsx_comment),
                                AnyJsxChild::JsxText(indentation_text),
                            ],
                        );
                    }
                }
            } else {
                let mut new_token = token_to_apply_suppression.clone();
                if !should_insert_leading_newline {
                    new_token = new_token
                        .with_leading_trivia([
                            (TriviaPieceKind::Newline, "\n"),
                            (
                                TriviaPieceKind::SingleLineComment,
                                format!("// {suppression_text}: {suppression_reason}").as_str(),
                            ),
                            (TriviaPieceKind::Newline, "\n"),
                        ])
                        .with_trailing_trivia([])
                } else {
                    new_token = new_token
                        .with_leading_trivia([
                            (
                                TriviaPieceKind::SingleLineComment,
                                format!("// {suppression_text}: {suppression_reason}").as_str(),
                            ),
                            (TriviaPieceKind::Newline, "\n"),
                        ])
                        .with_trailing_trivia([])
                };
                mutation.replace_token_transfer_trivia(token_to_apply_suppression, new_token);
            }
        } else {
            let mut new_token = token_to_apply_suppression.clone();
            if !should_insert_leading_newline {
                if token_has_trailing_comments {
                    new_token = new_token
                        .with_trailing_trivia([
                            (TriviaPieceKind::Newline, "\n"),
                            (
                                TriviaPieceKind::SingleLineComment,
                                format!("// {suppression_text}: {suppression_reason}").as_str(),
                            ),
                            (TriviaPieceKind::Newline, "\n"),
                        ])
                        .with_leading_trivia([])
                } else {
                    new_token = new_token
                        .with_leading_trivia([
                            (
                                TriviaPieceKind::SingleLineComment,
                                format!("// {suppression_text}: {suppression_reason}").as_str(),
                            ),
                            (TriviaPieceKind::Newline, "\n"),
                        ])
                        .with_trailing_trivia([])
                }
            } else if token_has_trailing_comments {
                new_token = new_token
                    .with_trailing_trivia([
                        (
                            TriviaPieceKind::SingleLineComment,
                            format!("// {suppression_text}: {suppression_reason}").as_str(),
                        ),
                        (TriviaPieceKind::Newline, "\n"),
                    ])
                    .with_leading_trivia([])
            } else {
                let comment = format!("// {suppression_text}: {suppression_reason}");
                let mut trivia = vec![
                    (TriviaPieceKind::SingleLineComment, comment.as_str()),
                    (TriviaPieceKind::Newline, "\n"),
                ];
                let leading_whitespace: Vec<_> = new_token
                    .leading_trivia()
                    .pieces()
                    .filter(|p| p.is_whitespace())
                    .collect();

                for w in leading_whitespace.iter() {
                    trivia.push((TriviaPieceKind::Whitespace, w.text()));
                }
                new_token = new_token
                    .with_leading_trivia(trivia)
                    .with_trailing_trivia([]);
            };
            mutation.replace_token_transfer_trivia(token_to_apply_suppression, new_token);
        }
    }

    fn suppression_top_level_comment(&self, suppression_text: &str) -> String {
        format!("/** {suppression_text}: <explanation> */")
    }
}
