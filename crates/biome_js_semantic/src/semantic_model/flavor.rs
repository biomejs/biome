use biome_languages::JsFileSource;
use biome_languages::javascript::{JsEmbeddingKind, SvelteFileKind};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SemanticFlavor {
    /// Regular JavaScript/TypeScript semantics.
    #[default]
    Vanilla,
    /// Semantics of a Svelte component, where `$store` reads the store bound
    /// as `store`. Svelte rejects store subscriptions in `<script module>` and
    /// in `.svelte.js` and `.svelte.ts` modules, so they use
    /// [`SemanticFlavor::Vanilla`].
    Svelte,
}

pub const SVELTE_RUNES: [&str; 7] = [
    "$bindable",
    "$derived",
    "$effect",
    "$host",
    "$inspect",
    "$props",
    "$state",
];

impl SemanticFlavor {
    pub fn is_svelte_rune(self, name: &str) -> bool {
        self == Self::Svelte && SVELTE_RUNES.contains(&name)
    }

    /// Returns the store binding name for Svelte auto-subscription references (`$store` -> `store`).
    /// It only matches a single leading `$` and excludes runes.
    pub fn store_reference_name(self, reference_name: &str) -> Option<&str> {
        if self != Self::Svelte {
            return None;
        }
        if self.is_svelte_rune(reference_name) {
            return None;
        }
        let store_name = reference_name.strip_prefix('$')?;
        if store_name.is_empty() || store_name.starts_with('$') {
            return None;
        }
        Some(store_name)
    }
}

impl From<&JsFileSource> for SemanticFlavor {
    fn from(source_type: &JsFileSource) -> Self {
        if matches!(
            source_type.as_embedding_kind(),
            JsEmbeddingKind::Svelte {
                file_kind: SvelteFileKind::Component,
                is_module_script: false,
                ..
            }
        ) {
            Self::Svelte
        } else {
            Self::Vanilla
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SemanticFlavor;
    use biome_languages::JsFileSource;
    use biome_languages::javascript::{JsEmbeddingKind, SvelteEmbeddingKind, SvelteFileKind};
    use camino::Utf8Path;

    #[test]
    fn svelte_components_use_the_svelte_flavor() {
        assert_eq!(
            SemanticFlavor::from(&JsFileSource::svelte()),
            SemanticFlavor::Svelte
        );
    }

    #[test]
    fn svelte_module_scripts_use_the_vanilla_flavor() {
        let source = JsFileSource::js_module().with_embedding_kind(JsEmbeddingKind::Svelte {
            embedding_kind: SvelteEmbeddingKind::Source,
            is_module_script: true,
            is_class_attribute: false,
            file_kind: SvelteFileKind::Component,
        });
        assert_eq!(SemanticFlavor::from(&source), SemanticFlavor::Vanilla);
    }

    #[test]
    fn svelte_modules_use_the_vanilla_flavor() {
        for path in ["store.svelte.js", "store.svelte.ts"] {
            let source = JsFileSource::try_from(Utf8Path::new(path)).unwrap();
            assert!(source.as_embedding_kind().is_svelte(), "{path}");
            assert_eq!(
                SemanticFlavor::from(&source),
                SemanticFlavor::Vanilla,
                "{path}"
            );
        }
    }
}
