pub(crate) mod analysis;
#[cfg(feature = "lsp_language_features")]
pub(crate) mod completion;
pub(crate) mod formatting;
#[cfg(feature = "lsp_language_features")]
pub(crate) mod hover;
pub(crate) mod navigation;
pub(crate) mod text_document;
