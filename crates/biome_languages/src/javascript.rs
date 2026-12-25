use biome_rowan::FileSourceError;
use biome_string_case::StrLikeExtension;
use camino::Utf8Path;
use std::borrow::Cow;

/// Enum of the different ECMAScript standard versions.
/// The versions are ordered in increasing order; The newest version comes last.
///
/// Defaults to the latest stable ECMAScript standard.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(
    Debug, Clone, Copy, Eq, PartialEq, Hash, biome_serialize::Serializable, serde::Deserialize,
)]
#[serializable(serde)]
#[serde(rename_all = "camelCase")]
pub enum LanguageVersion {
    ES2022,

    /// The next, not yet finalized ECMAScript version
    ESNext,
}

impl LanguageVersion {
    /// Returns the latest finalized ECMAScript version
    pub const fn latest() -> Self {
        Self::ES2022
    }
}

impl Default for LanguageVersion {
    fn default() -> Self {
        Self::latest()
    }
}

/// Is the source file an ECMAScript Module or Script.
/// Changes the parsing semantic.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema,))]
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
#[serializable(serde)]
#[serde(rename_all = "camelCase")]
pub enum ModuleKind {
    /// An ECMAScript [Script](https://tc39.es/ecma262/multipage/ecmascript-language-scripts-and-modules.html#sec-scripts)
    Script,

    /// An ECMAScript [Module](https://tc39.es/ecma262/multipage/ecmascript-language-scripts-and-modules.html#sec-modules)
    #[default]
    Module,
}

impl ModuleKind {
    pub const fn is_script(&self) -> bool {
        matches!(self, Self::Script)
    }
    pub const fn is_module(&self) -> bool {
        matches!(self, Self::Module)
    }
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(
    Debug,
    Copy,
    Clone,
    Eq,
    PartialEq,
    Hash,
    Default,
    biome_serialize::Serializable,
    serde::Deserialize,
)]
#[serializable(serde)]
#[serde(rename_all = "camelCase")]
pub enum LanguageVariant {
    /// Standard JavaScript or TypeScript syntax without any extensions
    #[default]
    Standard,

    /// Standard JavaScript or TypeScript syntax with some restrictions for future-proof compatibility with JSX
    StandardRestricted,

    /// Allows JSX syntax inside a JavaScript or TypeScript file
    Jsx,
}

impl LanguageVariant {
    pub const fn is_standard(&self) -> bool {
        matches!(self, Self::Standard)
    }
    pub const fn is_standard_restricted(&self) -> bool {
        matches!(self, Self::StandardRestricted)
    }
    pub const fn is_jsx(&self) -> bool {
        matches!(self, Self::Jsx)
    }
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(
    Debug,
    Copy,
    Clone,
    Eq,
    PartialEq,
    Default,
    Hash,
    biome_serialize::Serializable,
    serde::Deserialize,
)]
#[serializable(serde, rename_all_fields = "snake_case")]
#[serde(rename_all = "camelCase")]
pub enum Language {
    #[default]
    JavaScript,

    /// TypeScript source with or without JSX.
    /// `definition_file` must be true for `d.ts` files.
    TypeScript { definition_file: bool },
}

impl Language {
    pub const fn is_javascript(&self) -> bool {
        matches!(self, Self::JavaScript)
    }
    pub const fn is_typescript(&self) -> bool {
        matches!(self, Self::TypeScript { .. })
    }

    pub const fn is_definition_file(&self) -> bool {
        matches!(
            self,
            Self::TypeScript {
                definition_file: true
            }
        )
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
pub enum SvelteFileKind {
    /// A `.svelte` component document where JavaScript is extracted from `<script>` blocks.
    ///
    /// Component documents still need Svelte-specific parsing and may re-infer
    /// their JS/TS source type from `<script ...>` content.
    #[default]
    Component,
    /// A `.svelte.js` / `.svelte.ts` source module parsed as a regular JS/TS module.
    ///
    /// Source modules already carry their JS/TS source type and should use the
    /// normal JS document capabilities directly instead of component extraction.
    SourceModule,
}

/// Identifies the parser contract for JavaScript embedded in a Svelte file.
///
/// Each mode selects the root syntax expected by the parser and records how
/// bindings and references from the snippet participate in the host document.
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
pub enum SvelteEmbeddingKind {
    /// JavaScript content from a `<script>` block or a Svelte source module, parsed as a
    /// JavaScript or TypeScript module.
    #[default]
    Source,
    /// A template interpolation or directive payload parsed as a single expression.
    Expression,
    /// A template interpolation whose value Svelte converts to a string, parsed as a
    /// single expression.
    ///
    /// This covers mustaches in element content, such as `<p>{value}</p>`, and
    /// mustaches inside quoted attribute values that contain other text, such as
    /// `class="item {value}"`. A mustache that forms an entire attribute value, such
    /// as `prop={value}`, passes the value through unchanged and uses [Self::Expression].
    TextInterpolation,
    /// The name and parameters from a `{#snippet ...}` block parsed as a Svelte snippet root.
    SnippetSignature,
    /// The binding, optional index, and optional key after `as` in an each block.
    EachBinding,
    /// The binding pattern and optional type annotation after `then` or `catch`
    /// in an await block.
    AwaitBinding,
    /// The payload of a `{@const ...}` block parsed as a variable declarator.
    ///
    /// The HTML syntax stores the `const` token separately, so this mode receives
    /// only the binding, optional type annotation, and initializer.
    LegacyConst,
    /// The payload of a `{let ...}` or `{const ...}` tag parsed as a Svelte declaration root.
    ///
    /// The snippet includes the keyword and must contain one `let` or `const`
    /// variable declaration, an optional semicolon, and no trailing code.
    Declaration,
    /// Type parameters from a Svelte `<script generics="...">` attribute, parsed
    /// without surrounding angle brackets.
    Generics,
}

/// Identifies the JavaScript construct an MDX snippet comes from.
///
/// MDX keeps the Markdown between an opening and a closing JSX tag outside
/// JavaScript, so each construct is a separate snippet with its own root.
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
pub enum MdxEmbeddingKind {
    /// Top-level `import` and `export` statements, parsed as a module that
    /// may only contain imports and exports. This is where the bindings of
    /// the document are defined.
    #[default]
    Esm,
    /// The content of a `{...}` expression, parsed as a single expression
    /// that may be empty or hold only comments.
    Expression,
    /// A single JSX tag, such as `<Note type="tip">` or `</Note>`.
    Tag,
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
#[serializable(serde, rename_all = "PascalCase", rename_all_fields = "snake_case")]
pub enum JsEmbeddingKind {
    Astro {
        /// Whether the script is inside Astro frontmatter
        frontmatter: bool,
        /// Whether this snippet is from a class-related attribute
        /// (e.g., `class:list={...}` or `class={...}`)
        is_class_attribute: bool,
    },
    Vue {
        /// Whether the script is inside script tag with setup attribute
        setup: bool,
        /// Where the bindings are defined
        is_source: bool,
        /// Whether this is a v-on event handler (e.g., @click="handler")
        event_handler: bool,
        /// Whether this embed should be parsed as statements (module/script).
        /// When `false`, the content is parsed as an expression via `parse_template_expression`.
        /// Source-level embeds (`<script>`) use `true`; directives and text expressions use `false`.
        allow_statements: bool,
        /// Whether this is the value of a slot directive (e.g. `v-slot="{ item }: Props"`),
        /// which is parsed as the parameters of an arrow function.
        slot_props: bool,
        /// Whether this is the value of the `generic` attribute of `<script setup>`
        /// (e.g. `generic="T extends Item"`), which is parsed as a list of type parameters.
        generics_list: bool,
        /// Whether this snippet is from a class-related attribute
        /// (e.g. :class="...")
        is_class_attribute: bool,
    },
    Svelte {
        /// `file_kind` models whether the Svelte file is a component document or a
        /// source module. That distinction controls whether downstream code
        /// extracts `<script>` content or treats the file as a standalone JS/TS
        /// module.
        file_kind: SvelteFileKind,
        embedding_kind: SvelteEmbeddingKind,
        /// Whether this snippet is from a class attribute
        /// (e.g. class={...})
        is_class_attribute: bool,
        /// Whether this snippet is from a `<script module>` block, or the legacy
        /// `<script context="module">` block.
        is_module_script: bool,
    },
    /// JavaScript embedded in an MDX document.
    Mdx { kind: MdxEmbeddingKind },
    #[default]
    None,
}

impl JsEmbeddingKind {
    pub const fn is_astro(&self) -> bool {
        matches!(self, Self::Astro { .. })
    }
    pub const fn is_astro_frontmatter(&self) -> bool {
        matches!(
            self,
            Self::Astro {
                frontmatter: true,
                ..
            }
        )
    }
    /// Returns `true` when the code is embedded in the template of an Astro
    /// file, the only place template-only syntax such as JSX applies; the
    /// frontmatter is plain TypeScript.
    pub const fn is_astro_template(&self) -> bool {
        matches!(
            self,
            Self::Astro {
                frontmatter: false,
                ..
            }
        )
    }
    pub const fn is_vue(&self) -> bool {
        matches!(self, Self::Vue { .. })
    }
    pub const fn is_vue_setup(&self) -> bool {
        matches!(self, Self::Vue { setup: true, .. })
    }
    pub const fn is_vue_event_handler(&self) -> bool {
        matches!(
            self,
            Self::Vue {
                event_handler: true,
                ..
            }
        )
    }
    pub const fn is_vue_slot_props(&self) -> bool {
        matches!(
            self,
            Self::Vue {
                slot_props: true,
                generics_list: false,
                ..
            }
        )
    }
    pub const fn is_generics_list(&self) -> bool {
        matches!(
            self,
            Self::Vue {
                generics_list: true,
                ..
            } | Self::Svelte {
                embedding_kind: SvelteEmbeddingKind::Generics,
                ..
            }
        )
    }
    pub const fn is_svelte(&self) -> bool {
        matches!(self, Self::Svelte { .. })
    }
    pub const fn is_mdx(&self) -> bool {
        matches!(self, Self::Mdx { .. })
    }
    pub const fn is_mdx_esm(&self) -> bool {
        matches!(
            self,
            Self::Mdx {
                kind: MdxEmbeddingKind::Esm
            }
        )
    }
    /// Returns `true` when the snippet is a single JSX tag from an MDX
    /// document.
    pub const fn is_mdx_tag(&self) -> bool {
        matches!(
            self,
            Self::Mdx {
                kind: MdxEmbeddingKind::Tag
            }
        )
    }
    /// Returns `true` when an expression snippet may be empty or hold only
    /// comments, as Astro and MDX allow for `{/* comment */}`.
    pub const fn allows_empty_expression(&self) -> bool {
        matches!(
            self,
            Self::Astro {
                frontmatter: false,
                ..
            } | Self::Mdx {
                kind: MdxEmbeddingKind::Expression
            }
        )
    }
    pub const fn is_class_attribute(&self) -> bool {
        matches!(
            self,
            Self::Astro {
                is_class_attribute: true,
                ..
            } | Self::Vue {
                is_class_attribute: true,
                ..
            } | Self::Svelte {
                is_class_attribute: true,
                ..
            }
        )
    }
    pub const fn is_svelte_function_signature(&self) -> bool {
        matches!(
            self,
            Self::Svelte {
                embedding_kind: SvelteEmbeddingKind::SnippetSignature,
                ..
            }
        )
    }
    pub const fn is_svelte_component(&self) -> bool {
        matches!(
            self,
            Self::Svelte {
                file_kind: SvelteFileKind::Component,
                ..
            }
        )
    }
    pub const fn is_svelte_source_module(&self) -> bool {
        matches!(
            self,
            Self::Svelte {
                file_kind: SvelteFileKind::SourceModule,
                ..
            }
        )
    }
    /// Returns `true` if the code comes from the instance `<script>` block of a Svelte component,
    /// i.e. not from a `<script module>` block.
    pub const fn is_svelte_instance_script(&self) -> bool {
        matches!(
            self,
            Self::Svelte {
                file_kind: SvelteFileKind::Component,
                embedding_kind: SvelteEmbeddingKind::Source,
                is_module_script: false,
                ..
            }
        )
    }
    /// Returns `true` if the code is a Svelte template interpolation whose value is
    /// rendered as text. See [SvelteEmbeddingKind::TextInterpolation].
    pub const fn is_svelte_text_interpolation(&self) -> bool {
        matches!(
            self,
            Self::Svelte {
                embedding_kind: SvelteEmbeddingKind::TextInterpolation,
                ..
            }
        )
    }
    pub const fn is_svelte_each_binding(&self) -> bool {
        matches!(
            self,
            Self::Svelte {
                embedding_kind: SvelteEmbeddingKind::EachBinding,
                ..
            }
        )
    }

    pub const fn is_svelte_await_binding(&self) -> bool {
        matches!(
            self,
            Self::Svelte {
                embedding_kind: SvelteEmbeddingKind::AwaitBinding,
                ..
            }
        )
    }

    pub const fn is_svelte_const_block(&self) -> bool {
        matches!(
            self,
            Self::Svelte {
                embedding_kind: SvelteEmbeddingKind::LegacyConst,
                ..
            }
        )
    }

    pub const fn is_svelte_declaration(&self) -> bool {
        matches!(
            self,
            Self::Svelte {
                embedding_kind: SvelteEmbeddingKind::Declaration,
                ..
            }
        )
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
#[serializable(serde, rename_all = "snake_case")]
pub struct JsFileSource {
    language: Language,
    variant: LanguageVariant,
    module_kind: ModuleKind,
    version: LanguageVersion,
    /// Used to mark if the JavaScript is embedded inside some particular files. This affects the parsing.
    /// For example, if inside an Astro file, a top-level return statement is allowed.
    embedding_kind: JsEmbeddingKind,
    /// Marks a Google Apps Script file (detected via the `.gs` extension).
    /// Apps Script is plain JavaScript running in Google's runtime, so it
    /// exposes extra service globals (e.g. `SpreadsheetApp`).
    is_google_apps_script: bool,
}

impl JsFileSource {
    /// language: JS, variant: Standard, module_kind: Module, version: Latest
    pub fn js_module() -> Self {
        Self::default()
    }

    /// language: JS, variant: Standard, module_kind: Script, version: Latest
    pub fn js_script() -> Self {
        Self::default().with_module_kind(ModuleKind::Script)
    }

    /// language: JS, variant: JSX, module_kind: Module, version: Latest
    pub fn jsx() -> Self {
        Self::js_module().with_variant(LanguageVariant::Jsx)
    }

    /// language: TS, variant: Standard, module_kind: Module, version: Latest
    pub fn ts() -> Self {
        Self {
            language: Language::TypeScript {
                definition_file: false,
            },
            ..Self::default()
        }
    }

    /// language: TS, variant: StandardRestricted, module_kind: Module, version: Latest
    pub fn ts_restricted() -> Self {
        Self::ts().with_variant(LanguageVariant::StandardRestricted)
    }

    /// language: TS, variant: JSX, module_kind: Module, version: Latest
    pub fn tsx() -> Self {
        Self::ts().with_variant(LanguageVariant::Jsx)
    }

    /// TypeScript definition file
    /// language: TS, ambient, variant: Standard, module_kind: Module, version: Latest
    pub fn d_ts() -> Self {
        Self {
            language: Language::TypeScript {
                definition_file: true,
            },
            ..Self::default()
        }
    }

    pub fn astro() -> Self {
        Self::ts().with_embedding_kind(JsEmbeddingKind::Astro {
            frontmatter: true,
            is_class_attribute: false,
        })
    }

    /// Vue file definition
    pub fn vue() -> Self {
        Self::js_module().with_embedding_kind(JsEmbeddingKind::Vue {
            is_class_attribute: false,
            setup: false,
            is_source: true,
            event_handler: false,
            allow_statements: true,
            slot_props: false,
            generics_list: false,
        })
    }

    /// Vue file definition with setup attribute
    pub fn vue_setup() -> Self {
        Self::js_module().with_embedding_kind(JsEmbeddingKind::Vue {
            is_class_attribute: false,
            setup: true,
            is_source: true,
            event_handler: false,
            allow_statements: true,
            slot_props: false,
            generics_list: false,
        })
    }

    /// Svelte file definition
    pub fn svelte() -> Self {
        Self::js_module().with_embedding_kind(JsEmbeddingKind::Svelte {
            is_module_script: false,
            is_class_attribute: false,
            file_kind: SvelteFileKind::Component,
            embedding_kind: SvelteEmbeddingKind::Source,
        })
    }

    pub const fn with_module_kind(mut self, kind: ModuleKind) -> Self {
        self.module_kind = kind;
        self
    }

    pub fn set_module_kind(&mut self, kind: ModuleKind) {
        self.module_kind = kind;
    }

    pub fn set_variant(&mut self, variant: LanguageVariant) {
        self.variant = variant;
    }

    pub const fn with_version(mut self, version: LanguageVersion) -> Self {
        self.version = version;
        self
    }

    pub const fn with_variant(mut self, variant: LanguageVariant) -> Self {
        self.variant = variant;
        self
    }

    pub const fn with_embedding_kind(mut self, kind: JsEmbeddingKind) -> Self {
        self.embedding_kind = kind;
        self
    }

    pub const fn with_google_apps_script(mut self, is_google_apps_script: bool) -> Self {
        self.is_google_apps_script = is_google_apps_script;
        self
    }

    pub const fn language(&self) -> Language {
        self.language
    }

    pub const fn variant(&self) -> LanguageVariant {
        self.variant
    }

    pub const fn version(&self) -> LanguageVersion {
        self.version
    }

    pub const fn module_kind(&self) -> ModuleKind {
        self.module_kind
    }

    pub const fn is_module(&self) -> bool {
        self.module_kind.is_module()
    }

    pub const fn is_script(&self) -> bool {
        self.module_kind.is_script()
    }

    pub const fn is_typescript(&self) -> bool {
        self.language.is_typescript()
    }

    pub const fn is_google_apps_script(&self) -> bool {
        self.is_google_apps_script
    }

    pub const fn is_jsx(&self) -> bool {
        self.variant.is_jsx()
    }

    pub const fn is_embedded(&self) -> bool {
        matches!(
            self.embedding_kind,
            JsEmbeddingKind::Svelte { .. }
                | JsEmbeddingKind::Vue { .. }
                | JsEmbeddingKind::Astro { .. }
                | JsEmbeddingKind::Mdx { .. }
        )
    }

    /// The code is embedded, and that's where bindings are defined.
    pub const fn is_embedded_source(&self) -> bool {
        matches!(
            self.embedding_kind,
            JsEmbeddingKind::Svelte {
                embedding_kind: SvelteEmbeddingKind::Source,
                ..
            } | JsEmbeddingKind::Vue {
                is_source: true,
                ..
            } | JsEmbeddingKind::Astro {
                frontmatter: true,
                ..
            } | JsEmbeddingKind::Mdx {
                kind: MdxEmbeddingKind::Esm
            }
        )
    }

    /// Returns true if this is a template expression that should be parsed as an expression
    /// rather than as a module/script. Template expressions in frameworks like Vue ({{ }}),
    /// Svelte ({ }), and Astro ({ }), as well as Vue directive values (`v-bind:class="..."`),
    /// should parse `{ duration }` as an object literal, not as a block statement.
    pub const fn is_template_expression(&self) -> bool {
        matches!(
            self.embedding_kind,
            JsEmbeddingKind::Svelte {
                embedding_kind: SvelteEmbeddingKind::Expression
                    | SvelteEmbeddingKind::TextInterpolation
                    | SvelteEmbeddingKind::SnippetSignature,
                ..
            } | JsEmbeddingKind::Vue {
                allow_statements: false,
                ..
            } | JsEmbeddingKind::Astro {
                frontmatter: false,
                ..
            } | JsEmbeddingKind::Mdx {
                kind: MdxEmbeddingKind::Expression
            }
        )
    }

    /// Returns true if this is a Vue event handler (v-on directive)
    pub const fn is_vue_event_handler(&self) -> bool {
        self.embedding_kind.is_vue_event_handler()
    }

    /// Returns true if this is the value of a Vue slot directive (`v-slot` or `#name`)
    pub const fn is_vue_slot_props(&self) -> bool {
        self.embedding_kind.is_vue_slot_props()
    }

    /// Returns `true` for type parameters from a Vue `generic` attribute or a
    /// Svelte `generics` attribute.
    pub const fn is_generics_list(&self) -> bool {
        self.embedding_kind.is_generics_list()
    }

    pub const fn is_svelte_each_binding(&self) -> bool {
        self.embedding_kind.is_svelte_each_binding()
    }

    pub const fn is_svelte_await_binding(&self) -> bool {
        self.embedding_kind.is_svelte_await_binding()
    }

    /// Returns true if this is a Svelte `{@const}` block
    pub const fn is_svelte_const_block(&self) -> bool {
        self.embedding_kind.is_svelte_const_block()
    }

    pub const fn is_svelte_declaration(&self) -> bool {
        self.embedding_kind.is_svelte_declaration()
    }

    pub const fn as_embedding_kind(&self) -> &JsEmbeddingKind {
        &self.embedding_kind
    }

    pub const fn is_svelte_component(&self) -> bool {
        self.embedding_kind.is_svelte_component()
    }

    pub const fn is_svelte_source_module(&self) -> bool {
        self.embedding_kind.is_svelte_source_module()
    }

    /// Returns a possible file extension for this source without a leading dot.
    ///
    /// ## Warning
    ///
    /// Don't use this function to write files on disk, as it might support "multiple extensions for the same file"
    pub fn file_extension(&self) -> &'static str {
        match self.language {
            Language::JavaScript => {
                if matches!(self.variant, LanguageVariant::Jsx) {
                    return "jsx";
                }
                match self.module_kind {
                    ModuleKind::Script => "cjs",
                    ModuleKind::Module => "js",
                }
            }
            Language::TypeScript { .. } => {
                match self.variant {
                    LanguageVariant::Standard => "ts",
                    LanguageVariant::StandardRestricted => {
                        // This could also be `mts`.
                        // We choose `cts` because we expect this extension to be more widely used.
                        // Moreover, it allows more valid syntax such as `import type` with import
                        // attributes (See `noTypeOnlyImportAttributes` syntax rule).
                        "cts"
                    }
                    LanguageVariant::Jsx => "tsx",
                }
            }
        }
    }

    /// Returns whether the path points to a Svelte source-module file.
    ///
    /// These files are JavaScript/TypeScript modules with Svelte semantics
    /// (for example, `$store` auto-subscriptions), not `.svelte` component
    /// documents with embedded `<script>` content.
    pub fn is_svelte_source_module_path(path: &Utf8Path) -> bool {
        let Some(file_name) = path
            .file_name()
            .map(|file_name| file_name.to_ascii_lowercase_cow())
        else {
            return false;
        };

        Self::is_svelte_source_module_file_name(file_name.as_ref())
    }

    fn is_svelte_source_module_file_name(file_name: &str) -> bool {
        file_name.ends_with(".svelte.ts")
            || file_name.ends_with(".svelte.test.ts")
            || file_name.ends_with(".svelte.spec.ts")
            || file_name.ends_with(".svelte.js")
            || file_name.ends_with(".svelte.test.js")
            || file_name.ends_with(".svelte.spec.js")
    }

    /// Try to return the JS file source corresponding to this file name from well-known files
    pub fn try_from_well_known(path: &Utf8Path) -> Result<Self, FileSourceError> {
        // Be careful with definition files, because `Path::extension()` only
        // returns the extension after the _last_ dot:
        let file_name = path
            .file_name()
            .map(|file_name| file_name.to_ascii_lowercase_cow())
            .ok_or(FileSourceError::MissingFileName)?;
        if file_name.ends_with(".d.ts") {
            return Self::try_from_extension("d.ts");
        } else if file_name.ends_with(".d.mts") {
            return Self::try_from_extension("d.mts");
        } else if file_name.ends_with(".d.cts") {
            return Self::try_from_extension("d.cts");
        } else if Self::is_svelte_source_module_file_name(file_name.as_ref()) {
            let source = if file_name.ends_with(".ts") {
                Self::ts()
            } else {
                Self::js_module()
            };

            return Ok(source.with_embedding_kind(JsEmbeddingKind::Svelte {
                is_module_script: false,
                is_class_attribute: false,
                file_kind: SvelteFileKind::SourceModule,
                embedding_kind: SvelteEmbeddingKind::Source,
            }));
        }

        match path.extension() {
            Some(extension) => Self::try_from_extension(extension),
            None => Err(FileSourceError::MissingFileExtension),
        }
    }

    /// Try to return the JS file source corresponding to this file extension
    pub fn try_from_extension(extension: &str) -> Result<Self, FileSourceError> {
        // We assume the file extension is normalized to lowercase
        match extension {
            "js" | "mjs" => Ok(Self::js_module()),
            "jsx" => Ok(Self::jsx()),
            "cjs" => Ok(Self::js_script()),
            "gs" => Ok(Self::js_script().with_google_apps_script(true)),
            "ts" => Ok(Self::ts()),
            "mts" | "cts" => Ok(Self::ts_restricted()),
            "tsx" => Ok(Self::tsx()),
            // Note: the extension passed to this function can contain dots,
            // this should be handled properly by the extension provider
            "d.ts" | "d.mts" | "d.cts" => Ok(Self::d_ts()),
            // TODO: Remove once we have full support of astro files
            "astro" => Ok(Self::astro()),
            // TODO: Remove once we have full support of vue files
            "vue" => Ok(Self::vue()),
            // TODO: Remove once we have full support of svelte files
            "svelte" => Ok(Self::svelte()),

            _ => Err(FileSourceError::UnknownExtension),
        }
    }

    /// Try to return the JS file source corresponding to this language ID
    ///
    /// See the [LSP spec] and [VS Code spec] for a list of language identifiers
    ///
    /// [LSP spec]: https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/#textDocumentItem
    /// [VS Code spec]: https://code.visualstudio.com/docs/languages/identifiers
    pub fn try_from_language_id(language_id: &str) -> Result<Self, FileSourceError> {
        match language_id {
            // We use Self::jsx() for the javascript language id
            // because `.js` files will be associated with the javascript language id
            // and we already use Self::jsx() for `.js` files in try_from_extension().
            // This will make LSP and CLI work consistently.
            //
            // This also fixes the issue where some plugins like babel plugin will
            // associate `.jsx` files with the javascript language id.
            //
            // TODO: This should be considered as an ad hoc fix.
            // We might want to reconsider the design and variants of the file source.
            "javascript" => Ok(Self::jsx()),
            "typescript" => Ok(Self::ts()),
            "javascriptreact" => Ok(Self::jsx()),
            "typescriptreact" => Ok(Self::tsx()),
            // TODO: Remove once we have full support of astro files
            "astro" => Ok(Self::astro()),
            // TODO: Remove once we have full support of vue files
            "vue" | "vuejs" => Ok(Self::vue()),
            // TODO: Remove once we have full support of svelte files
            "svelte" => Ok(Self::svelte()),
            _ => Err(FileSourceError::UnknownLanguageId),
        }
    }
}

impl TryFrom<&Utf8Path> for JsFileSource {
    type Error = FileSourceError;

    fn try_from(path: &Utf8Path) -> Result<Self, Self::Error> {
        if let Ok(file_source) = Self::try_from_well_known(path) {
            return Ok(file_source);
        }

        let filename = path
            .file_name()
            // We assume the file extensions are case-insensitive.
            // Thus, we normalize the filrname to lowercase.
            .map(|filename| filename.to_ascii_lowercase_cow());

        // We assume the file extensions are case-insensitive
        // and we use the lowercase form of them for pattern matching
        // TODO: This should be extracted to a dedicated function, maybe in biome_fs
        // because the same logic is also used in DocumentFileSource::from_path_optional
        // and we may support more and more extensions with more than one dots.
        let extension = &match filename {
            Some(filename) if filename.ends_with(".d.ts") => Cow::Borrowed("d.ts"),
            Some(filename) if filename.ends_with(".d.mts") => Cow::Borrowed("d.mts"),
            Some(filename) if filename.ends_with(".d.cts") => Cow::Borrowed("d.cts"),
            _ => path
                .extension()
                // We assume the file extensions are case-insensitive.
                // Thus, we normalize the extension to lowercase.
                .map(|ext| ext.to_ascii_lowercase_cow())
                .ok_or(FileSourceError::MissingFileExtension)?,
        };

        Self::try_from_extension(extension)
    }
}

impl From<Language> for JsFileSource {
    fn from(value: Language) -> Self {
        match value {
            Language::JavaScript => Self::js_module(),
            Language::TypeScript { definition_file } => {
                if definition_file {
                    Self::d_ts()
                } else {
                    Self::ts()
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typescript_source_wire_format() {
        for source in [
            JsFileSource::ts(),
            JsFileSource::d_ts(),
            JsFileSource::astro(),
        ] {
            let bytes = biome_serialize::json::serialize_to_json_bytes(&source).unwrap();
            assert_eq!(
                serde_json::from_slice::<JsFileSource>(&bytes).unwrap(),
                source
            );
        }
    }

    #[test]
    fn embedded_source_wire_format() {
        let kind = JsEmbeddingKind::Astro {
            frontmatter: false,
            is_class_attribute: true,
        };
        let bytes = biome_serialize::json::serialize_to_json_bytes(&kind).unwrap();
        assert_eq!(
            bytes,
            br#"{"Astro":{"frontmatter":false,"is_class_attribute":true}}"#
        );
        assert_eq!(
            serde_json::from_slice::<JsEmbeddingKind>(&bytes).unwrap(),
            kind
        );
    }

    #[test]
    fn class_attribute_context_follows_embedding_kind() {
        for kind in [
            JsEmbeddingKind::Astro {
                frontmatter: false,
                is_class_attribute: true,
            },
            JsEmbeddingKind::Vue {
                setup: false,
                is_source: false,
                event_handler: false,
                allow_statements: false,
                slot_props: false,
                generics_list: false,
                is_class_attribute: true,
            },
            JsEmbeddingKind::Svelte {
                is_module_script: false,
                is_class_attribute: true,
                file_kind: SvelteFileKind::Component,
                embedding_kind: SvelteEmbeddingKind::Expression,
            },
        ] {
            let source = JsFileSource::js_module().with_embedding_kind(kind);
            assert!(source.as_embedding_kind().is_class_attribute());
            assert!(source.is_template_expression());
            let source = source.with_embedding_kind(JsEmbeddingKind::None);
            assert!(!source.as_embedding_kind().is_class_attribute());
        }
        for source in [
            JsFileSource::astro(),
            JsFileSource::vue(),
            JsFileSource::svelte(),
        ] {
            assert!(!source.as_embedding_kind().is_class_attribute());
        }
    }

    #[test]
    fn svelte_text_interpolation_is_template_expression() {
        let source = JsFileSource::js_module().with_embedding_kind(JsEmbeddingKind::Svelte {
            is_module_script: false,
            is_class_attribute: false,
            file_kind: SvelteFileKind::Component,
            embedding_kind: SvelteEmbeddingKind::TextInterpolation,
        });
        assert!(source.is_template_expression());
        assert!(source.as_embedding_kind().is_svelte_text_interpolation());
        assert!(!source.is_embedded_source());
    }

    #[test]
    fn svelte_generics_are_a_type_parameter_list() {
        let source = JsFileSource::ts().with_embedding_kind(JsEmbeddingKind::Svelte {
            is_module_script: false,
            is_class_attribute: false,
            file_kind: SvelteFileKind::Component,
            embedding_kind: SvelteEmbeddingKind::Generics,
        });
        assert!(source.is_generics_list());
        assert!(!source.is_template_expression());
        assert!(!source.is_embedded_source());
    }

    #[test]
    fn detects_svelte_typescript_source_modules_case_insensitively() {
        let source = JsFileSource::try_from(Utf8Path::new("component.SVELTE.TS")).unwrap();

        assert!(source.is_svelte_source_module());
        assert!(source.is_typescript());
    }

    #[test]
    fn detects_svelte_javascript_source_modules_case_insensitively() {
        let source = JsFileSource::try_from(Utf8Path::new("component.SVELTE.TEST.JS")).unwrap();

        assert!(source.is_svelte_source_module());
        assert!(!source.is_typescript());
    }

    #[test]
    fn detects_google_apps_script_by_extension() {
        // `.gs` files are parsed as scripts so module syntax is rejected.
        let source = JsFileSource::try_from(Utf8Path::new("Code.GS")).unwrap();

        assert!(source.is_script());
        assert!(!source.is_typescript());
        assert!(source.is_google_apps_script());
    }
}
