use biome_rowan::FileSourceError;
use biome_string_case::StrLikeExtension;
use camino::Utf8Path;

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(
    Debug,
    Clone,
    Default,
    Copy,
    Eq,
    PartialEq,
    Hash,
    biome_serialize::Serializable,
    serde::Deserialize,
)]
#[serializable(serde, rename_all = "snake_case")]
pub struct HtmlFileSource {
    variant: HtmlVariant,
    /// Marks HTML embedded inside another language. This affects the formatting.
    embedding_kind: HtmlEmbeddingKind,
}

/// The language that embeds an HTML source.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(
    Debug,
    Clone,
    Default,
    Copy,
    Eq,
    PartialEq,
    Hash,
    biome_serialize::Serializable,
    serde::Deserialize,
)]
#[serializable(serde, rename_all = "PascalCase")]
pub enum HtmlEmbeddingKind {
    #[default]
    None,
    /// An HTML block of a Markdown file. The formatter keeps the block's first
    /// line as one tag on its own line, because Markdown recognizes some HTML
    /// blocks by that line.
    MarkdownBlock,
}

impl HtmlEmbeddingKind {
    pub const fn is_markdown_block(&self) -> bool {
        matches!(self, Self::MarkdownBlock)
    }
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(
    Debug,
    Clone,
    Default,
    Copy,
    Eq,
    PartialEq,
    Hash,
    biome_serialize::Serializable,
    serde::Deserialize,
)]
#[serializable(serde, rename_all = "PascalCase")]
pub enum HtmlTextExpressions {
    #[default]
    None,
    Single,
    Double,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(
    Debug, Clone, Copy, Eq, PartialEq, Hash, biome_serialize::Serializable, serde::Deserialize,
)]
#[serializable(serde, rename_all = "PascalCase")]
pub enum HtmlVariant {
    Standard(HtmlTextExpressions),
    /// Use this variant to parse an Astro file
    Astro,
    /// Use this variant to parse a Vue file
    Vue,
    /// Use this variant to parse a Svelte file
    Svelte,
    /// Use this variant to parse an Angular file
    Angular,
}

impl Default for HtmlVariant {
    fn default() -> Self {
        Self::Standard(HtmlTextExpressions::None)
    }
}

impl HtmlFileSource {
    pub fn html() -> Self {
        Self {
            variant: HtmlVariant::default(),
            embedding_kind: HtmlEmbeddingKind::None,
        }
    }

    /// Returns `true` for standard HTML sources without text-expression support.
    pub const fn is_html(&self) -> bool {
        matches!(self.variant, HtmlVariant::Standard(_))
    }

    pub const fn is_vue(&self) -> bool {
        matches!(self.variant, HtmlVariant::Vue)
    }

    pub const fn is_svelte(&self) -> bool {
        matches!(self.variant, HtmlVariant::Svelte)
    }

    pub const fn is_astro(&self) -> bool {
        matches!(self.variant, HtmlVariant::Astro)
    }

    pub const fn is_angular(&self) -> bool {
        matches!(self.variant, HtmlVariant::Angular)
    }

    pub const fn supports_components(&self) -> bool {
        self.is_vue() || self.is_svelte() || self.is_astro()
    }

    /// Returns a possible file extension for this source without a leading dot.
    ///
    /// ## Warning
    ///
    /// Don't use this function to write files on disk, as it might support "multiple extensions for the same file"
    pub const fn file_extension(&self) -> &'static str {
        match self.variant {
            HtmlVariant::Astro => "astro",
            HtmlVariant::Vue => "vue",
            HtmlVariant::Svelte => "svelte",
            HtmlVariant::Standard(_) | HtmlVariant::Angular => "html",
        }
    }

    pub fn variant(&self) -> &HtmlVariant {
        &self.variant
    }

    pub fn text_expressions(&self) -> Option<&HtmlTextExpressions> {
        if let HtmlVariant::Standard(text_expressions) = &self.variant {
            Some(text_expressions)
        } else {
            None
        }
    }

    pub fn html_with_text_expressions() -> Self {
        Self {
            variant: HtmlVariant::Standard(HtmlTextExpressions::Double),
            embedding_kind: HtmlEmbeddingKind::None,
        }
    }

    pub fn astro() -> Self {
        Self {
            variant: HtmlVariant::Astro,
            embedding_kind: HtmlEmbeddingKind::None,
        }
    }

    pub fn vue() -> Self {
        Self {
            variant: HtmlVariant::Vue,
            embedding_kind: HtmlEmbeddingKind::None,
        }
    }

    pub fn svelte() -> Self {
        Self {
            variant: HtmlVariant::Svelte,
            embedding_kind: HtmlEmbeddingKind::None,
        }
    }

    pub fn angular() -> Self {
        Self {
            variant: HtmlVariant::Angular,
            embedding_kind: HtmlEmbeddingKind::None,
        }
    }

    pub const fn with_embedding_kind(mut self, kind: HtmlEmbeddingKind) -> Self {
        self.embedding_kind = kind;
        self
    }

    pub const fn as_embedding_kind(&self) -> &HtmlEmbeddingKind {
        &self.embedding_kind
    }

    pub fn set_variant(&mut self, variant: HtmlVariant) {
        self.variant = variant;
    }

    /// Try to return the HTML file source corresponding to this file name from well-known files
    pub fn try_from_well_known(path: &Utf8Path) -> Result<Self, FileSourceError> {
        match path.extension() {
            Some(extension) => Self::try_from_extension(extension),
            None => Err(FileSourceError::MissingFileExtension),
        }
    }

    /// Try to return the HTML file source corresponding to this file extension
    pub fn try_from_extension(extension: &str) -> Result<Self, FileSourceError> {
        // We assume the file extension is normalized to lowercase
        match extension {
            "htm" | "html" | "svg" => Ok(Self::html()),
            "astro" => Ok(Self::astro()),
            "vue" => Ok(Self::vue()),
            "svelte" => Ok(Self::svelte()),
            _ => Err(FileSourceError::UnknownExtension),
        }
    }

    /// Try to return the HTML file source corresponding to this language ID
    ///
    /// See the [LSP spec] and [VS Code spec] for a list of language identifiers
    ///
    /// The language ID for Astro is registered by its [VS Code extension]
    ///
    /// [LSP spec]: https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/#textDocumentItem
    /// [VS Code spec]: https://code.visualstudio.com/docs/languages/identifiers
    /// [VS Code extension]: https://github.com/withastro/language-tools/blob/0503392b80765c8a1292ddc9c063a1187425c187/packages/vscode/package.json#L140
    pub fn try_from_language_id(
        language_id: &str,
        extension: Option<&str>,
    ) -> Result<Self, FileSourceError> {
        match language_id {
            "html" => Ok(Self::html()),
            "xml" if extension.is_some_and(|ext| ext.eq_ignore_ascii_case("svg")) => {
                Ok(Self::html())
            }
            "astro" => Ok(Self::astro()),
            "vuejs" | "vue" => Ok(Self::vue()),
            "svelte" => Ok(Self::svelte()),
            _ => Err(FileSourceError::UnknownLanguageId),
        }
    }
}

impl TryFrom<&Utf8Path> for HtmlFileSource {
    type Error = FileSourceError;

    fn try_from(path: &Utf8Path) -> Result<Self, Self::Error> {
        if let Ok(file_source) = Self::try_from_well_known(path) {
            return Ok(file_source);
        }

        let Some(extension) = path.extension() else {
            return Err(FileSourceError::MissingFileExtension);
        };
        // We assume the file extensions are case-insensitive
        // and we use the lowercase form of them for pattern matching
        Self::try_from_extension(&extension.to_ascii_lowercase_cow())
    }
}
