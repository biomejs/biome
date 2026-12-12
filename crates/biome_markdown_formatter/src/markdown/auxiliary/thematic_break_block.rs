use crate::bullet_list::list_sibling_index;
use crate::markdown::auxiliary::{
    indent_token::FormatMdIndentTokenOptions, thematic_break_char::FormatMdThematicBreakCharOptions,
};
use crate::prelude::*;
use biome_formatter::write;
use biome_markdown_syntax::list_ext::AnyListItem;
use biome_markdown_syntax::thematic_break_ext::MdThematicBreakMarker;
use biome_markdown_syntax::{
    AnyMdBlock, AnyMdThematicBreakPart, MdBlockList, MdRoot, MdThematicBreakBlock,
};
use biome_rowan::{AstNode, Direction};

/// CommonMark thematic breaks require at least three marker characters.
/// Prettier prints normalized thematic breaks with the minimum-width form.
const CANONICAL_THEMATIC_BREAK_MARKER_COUNT: usize = 3;

/// Whether a thematic break can be normalized by the formatter.
enum ThematicBreakNormalization {
    /// The parts contain at least three markers of a single thematic break kind.
    /// This can be safely rewritten to the canonical three-marker form.
    Normalize,
    /// The parts don't describe one thematic break marker kind. Preserve the
    /// source shape to avoid changing recovered or otherwise unexpected syntax.
    Preserve,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct FormatMdThematicBreakBlock;
impl FormatNodeRule<MdThematicBreakBlock> for FormatMdThematicBreakBlock {
    fn fmt_fields(
        &self,
        node: &MdThematicBreakBlock,
        f: &mut MarkdownFormatter,
    ) -> FormatResult<()> {
        if matches!(
            thematic_break_normalization(node)?,
            ThematicBreakNormalization::Preserve
        ) {
            return node.parts().format().fmt(f);
        }
        let replacement_marker = replacement_marker(node);

        let mut emitted_markers = 0;
        for part in node.parts().iter() {
            match part {
                AnyMdThematicBreakPart::MdIndentToken(indent) => write!(
                    f,
                    [indent.format().with_options(FormatMdIndentTokenOptions {
                        replace_tabs_with_spaces: false,
                        should_remove: true,
                    })]
                )?,
                AnyMdThematicBreakPart::MdThematicBreakChar(part) => {
                    let should_remove = emitted_markers >= CANONICAL_THEMATIC_BREAK_MARKER_COUNT;
                    emitted_markers += 1;

                    write!(
                        f,
                        [part
                            .format()
                            .with_options(FormatMdThematicBreakCharOptions {
                                replacement: if should_remove {
                                    None
                                } else {
                                    Some(replacement_marker)
                                },
                                should_remove,
                            })]
                    )?;
                }
            }
        }

        Ok(())
    }
}

fn thematic_break_normalization(
    node: &MdThematicBreakBlock,
) -> FormatResult<ThematicBreakNormalization> {
    let mut marker = None;
    let mut marker_count = 0;

    for part in node.parts().iter() {
        let AnyMdThematicBreakPart::MdThematicBreakChar(part) = part else {
            continue;
        };

        let current_marker = part.marker()?;
        if marker.is_some_and(|marker| marker != current_marker) {
            return Ok(ThematicBreakNormalization::Preserve);
        }

        marker = Some(current_marker);
        marker_count += 1;
    }

    if marker_count < CANONICAL_THEMATIC_BREAK_MARKER_COUNT {
        return Ok(ThematicBreakNormalization::Preserve);
    }

    Ok(ThematicBreakNormalization::Normalize)
}

/// Chooses the marker of a normalized thematic break, matching Prettier.
///
/// Inside a list, the break uses `*` when the nearest enclosing list is printed
/// with `-` or `.` markers, and `-` when it is printed with `*` or `)`.
/// `- ---` would be read as a thematic break rather than a list item, and
/// alternating with the list markers keeps breaks distinct from them.
/// A break on the line after a paragraph in a list also uses `*`: `---` would
/// turn the paragraph into a setext heading, and a blank line in between would
/// make the list loose.
///
/// Outside lists, a break that opens the document uses `*`, because a leading
/// `---` reads as front matter. All other breaks use `-`.
fn replacement_marker(node: &MdThematicBreakBlock) -> MdThematicBreakMarker {
    if let Some(list) = node.syntax().ancestors().find_map(AnyListItem::cast) {
        return if list_sibling_index(&list).is_multiple_of(2) || follows_paragraph(node) {
            MdThematicBreakMarker::Star
        } else {
            MdThematicBreakMarker::Hyphen
        };
    }

    if is_first_document_block(node) {
        MdThematicBreakMarker::Star
    } else {
        MdThematicBreakMarker::Hyphen
    }
}

/// Whether `node` is on the line right after a paragraph.
fn follows_paragraph(node: &MdThematicBreakBlock) -> bool {
    node.syntax()
        .siblings(Direction::Prev)
        .skip(1)
        .filter_map(AnyMdBlock::cast)
        .find(|block| !block.is_continuation_indent() && block.as_md_quote_prefix().is_none())
        .is_some_and(|block| block.is_paragraph())
}

fn is_first_document_block(node: &MdThematicBreakBlock) -> bool {
    let Some(block_list) = node.syntax().parent().and_then(MdBlockList::cast) else {
        return false;
    };
    let Some(root) = block_list.syntax().parent().and_then(MdRoot::cast) else {
        return false;
    };
    if root.frontmatter().is_some() {
        return false;
    }

    block_list
        .iter()
        .find(|block| !block.is_newline())
        .is_some_and(|block| block.syntax() == node.syntax())
}
