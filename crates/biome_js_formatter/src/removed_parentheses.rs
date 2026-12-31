//! Finds where the source has parentheses that [crate::syntax_rewriter] removed from the tree, for
//! the comments whose placement depends on them.

use biome_formatter::TransformSourceMap;
use biome_formatter::comments::DecoratedComment;
use biome_js_syntax::JsLanguage;
use biome_rowan::TextSize;

/// The removed parentheses of a tree. Offsets are positions in the transformed tree.
#[derive(Clone, Debug)]
pub(crate) struct RemovedParentheses {
    /// The offsets at which the source has at least one `)`, in increasing order.
    r_parens: Vec<TextSize>,
}

impl RemovedParentheses {
    pub(crate) fn new(source_map: &TransformSourceMap) -> Self {
        Self {
            r_parens: source_map
                .deleted_ranges()
                .filter(|range| range.r_paren.is_some())
                .map(|range| range.transformed)
                .collect(),
        }
    }

    /// Returns `true` if `comment` is before a removed `)` with no token in between:
    /// `(a /* comment */)`.
    pub(crate) fn is_before_r_paren(&self, comment: &DecoratedComment<JsLanguage>) -> bool {
        // The rewriter moves the trivia before a `)` to the end of the last token in the
        // parentheses.
        let token = comment.piece().as_piece().token();
        let comment_range = comment.piece().text_range();
        if comment_range.start() < token.text_trimmed_range().end() {
            return false;
        }
        let index = self
            .r_parens
            .partition_point(|offset| *offset < comment_range.end());
        self.r_parens
            .get(index)
            .is_some_and(|offset| *offset <= token.text_range().end())
    }
}
