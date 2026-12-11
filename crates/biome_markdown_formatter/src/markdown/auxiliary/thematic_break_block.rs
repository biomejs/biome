use crate::bullet_list::list_sibling_index;
use crate::markdown::auxiliary::{
    indent_token::FormatMdIndentTokenOptions, thematic_break_char::FormatMdThematicBreakCharOptions,
};
use crate::prelude::*;
use biome_formatter::write;
use biome_markdown_syntax::list_ext::AnyListItem;
use biome_markdown_syntax::thematic_break_ext::MdThematicBreakMarker;
use biome_markdown_syntax::{AnyMdBlock, AnyMdThematicBreakPart, MdThematicBreakBlock};
use biome_rowan::{AstNode, Direction};

/// CommonMark thematic breaks require at least three marker characters, so
/// normalized breaks use exactly three.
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
        let replacement_marker = thematic_marker_candidate(node);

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

/// Chooses the marker of a normalized thematic break:
///
/// - outside lists, it's `-`;
/// - inside a list, it's `*` when the break is on the line right after a
///   paragraph;
/// - otherwise, it's the marker that the list's bullet doesn't use.
fn thematic_marker_candidate(node: &MdThematicBreakBlock) -> MdThematicBreakMarker {
    let Some(list) = node.syntax().ancestors().find_map(AnyListItem::cast) else {
        return MdThematicBreakMarker::Hyphen;
    };

    // A `---` line right after a paragraph would turn the paragraph into a
    // setext heading.
    let follows_paragraph = node
        .syntax()
        .siblings(Direction::Prev)
        .skip(1)
        .filter_map(AnyMdBlock::cast)
        .find(|block| !block.is_continuation_indent() && block.as_md_quote_prefix().is_none())
        .is_some_and(|block| block.is_paragraph());

    // The list's bullets alternate between `-` and `*` by the same position,
    // so the break never repeats the bullet of its item. A line like `- ---`
    // would be a thematic break instead of a list item.
    if follows_paragraph || list_sibling_index(&list).is_multiple_of(2) {
        MdThematicBreakMarker::Star
    } else {
        MdThematicBreakMarker::Hyphen
    }
}
