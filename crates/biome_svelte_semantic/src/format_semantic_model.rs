//! A plain-text rendering of a [`SvelteSemanticModel`] for snapshot tests.

use crate::semantic_model::*;
use biome_languages::JsFileSource;
use biome_languages::javascript::JsEmbeddingKind;
use biome_rowan::TextRange;
use std::fmt::{self, Display, Formatter};

fn range(range: TextRange) -> String {
    format!("{}..{}", u32::from(range.start()), u32::from(range.end()))
}

fn open_reason_names(reasons: OpenReasons) -> String {
    reasons
        .iter()
        .map(|reason| format!("{reason:?}"))
        .collect::<Vec<_>>()
        .join("|")
}

fn source_name(source: JsFileSource) -> String {
    match source.as_embedding_kind() {
        JsEmbeddingKind::Svelte { embedding_kind, .. } => format!("{embedding_kind:?}"),
        _ => "javascript".to_string(),
    }
}

impl Display for SvelteSemanticModel {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        writeln!(f, "mode {:?}", self.mode())?;
        for script in self.scripts() {
            write!(
                f,
                "script {:?} {} scope#{}",
                script.kind(),
                range(script.host_range()),
                script.scope().id().index()
            )?;
            if let Some(snippet) = script.snippet() {
                write!(f, " snippet#{}", snippet.id().index())?;
            }
            writeln!(f)?;
        }

        for snippet in self.snippets() {
            write!(
                f,
                "snippet#{} {} {:?} source={}",
                snippet.id().index(),
                range(snippet.host_range()),
                snippet.host(),
                source_name(snippet.source())
            )?;
            if let Some(scope) = snippet.scope() {
                write!(f, " scope#{}", scope.id().index())?;
            }
            writeln!(f)?;
        }

        for scope in self.scopes() {
            write!(f, "scope#{} {:?}", scope.id().index(), scope.kind())?;
            if let Some(parent) = scope.parent() {
                write!(f, " parent=scope#{}", parent.id().index())?;
            }
            for namespace in [Namespace::Value, Namespace::Type, Namespace::Namespace] {
                let reasons = scope.open_reasons(namespace);
                if !reasons.is_empty() {
                    write!(f, " open-{namespace:?}={}", open_reason_names(reasons))?;
                }
            }
            writeln!(f)?;
            for symbol in scope.symbols() {
                write!(
                    f,
                    "  {:?} {} {}",
                    symbol.kind(),
                    symbol.name(),
                    range(symbol.host_range())
                )?;
                if symbol.declares_type() && symbol.declares_value() {
                    write!(f, " type+value")?;
                } else if symbol.is_type_only() {
                    write!(f, " type-only")?;
                }
                if symbol.declares_namespace() {
                    write!(f, " namespace")?;
                }
                writeln!(f)?;
            }
        }

        for reference in self.references() {
            write!(
                f,
                "ref {} {} {:?} {:?} {:?}",
                reference.name(),
                range(reference.host_range()),
                reference.namespace(),
                reference.site(),
                reference.access()
            )?;
            if reference.base() == RefBase::Store {
                write!(f, " store")?;
            }
            match reference.resolution() {
                Resolution::Symbol(symbol) => {
                    let symbol = self.symbol(symbol);
                    writeln!(
                        f,
                        " -> {:?} {} {}",
                        symbol.kind(),
                        symbol.name(),
                        range(symbol.host_range())
                    )?;
                }
                resolution => writeln!(f, " -> {resolution:?}")?,
            }
        }

        Ok(())
    }
}
