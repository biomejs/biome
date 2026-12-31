use crate::prelude::*;
use biome_formatter::write;
use biome_html_syntax::{SvelteEachKeyedItem, SvelteEachKeyedItemFields};
#[derive(Debug, Clone, Default)]
pub(crate) struct FormatSvelteEachKeyedItem;
impl FormatNodeRule<SvelteEachKeyedItem> for FormatSvelteEachKeyedItem {
    fn fmt_fields(&self, node: &SvelteEachKeyedItem, f: &mut HtmlFormatter) -> FormatResult<()> {
        let SvelteEachKeyedItemFields { index, key } = node.as_fields();

        write!(f, [index.format(), key.format()])
    }
}
