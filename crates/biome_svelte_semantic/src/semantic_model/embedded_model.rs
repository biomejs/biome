use super::{Access, Namespace, Resolution, Snippet, SvelteSemanticModel, Symbol};
use biome_js_syntax::unescape_js_identifier;
use biome_rowan::{TextRange, TextSize};
use biome_semantic::{Binding, BindingUsage, BindingUsageKind, EmbeddedSemanticModel};

/// The Svelte semantic model selected for one embedded snippet.
#[derive(Clone, Debug)]
pub struct SvelteEmbeddedSemanticModel {
    model: SvelteSemanticModel,
    snippet: Option<Snippet>,
}

impl SvelteEmbeddedSemanticModel {
    /// Selects the snippet whose tree starts at `offset`.
    pub fn new(model: SvelteSemanticModel, offset: TextSize) -> Self {
        let snippet = model.snippet_at_offset(offset);
        Self { model, snippet }
    }

    /// Returns whether the model contains the selected snippet.
    pub fn describes_tree(&self) -> bool {
        self.snippet.is_some()
    }

    /// Returns the declaration that the selected snippet writes at `binding`.
    ///
    /// The declaration may live in a scope other than the snippet's own, as
    /// the name of a `{#snippet}` block does.
    fn symbol(&self, binding: Binding<'_>) -> Option<Symbol> {
        let snippet = self.snippet.as_ref()?;
        let symbol = self
            .model
            .symbol_at(binding.range() + snippet.content_offset())?;
        (symbol.snippet().as_ref() == Some(snippet)
            && unescape_js_identifier(symbol.name()) == unescape_js_identifier(binding.name()))
        .then_some(symbol)
    }
}

impl EmbeddedSemanticModel for SvelteEmbeddedSemanticModel {
    fn is_known_unresolved_reference(&self, range: TextRange) -> Option<bool> {
        let snippet = self.snippet.as_ref()?;
        self.model
            .reference_at(range + snippet.content_offset())
            .and_then(|reference| match reference.resolution() {
                Resolution::Unresolved => Some(true),
                Resolution::Unknowable => None,
                Resolution::Symbol(_) | Resolution::Global => Some(false),
            })
    }

    fn contains_binding(&self, name: &str) -> bool {
        let name = unescape_js_identifier(name);
        let Some(scope) = self.snippet.as_ref().and_then(Snippet::scope) else {
            return false;
        };
        Namespace::ALL.into_iter().any(|namespace| {
            scope.lookup(namespace, name.as_ref()).is_some() || scope.is_open(namespace)
        })
    }

    fn binding_usage(&self, binding: Binding<'_>) -> Option<BindingUsage> {
        let snippet = self.snippet.as_ref()?;
        let scope = snippet.scope()?;
        if Namespace::ALL
            .into_iter()
            .any(|namespace| scope.is_open(namespace))
        {
            return None;
        }
        let Some(symbol) = self.symbol(binding) else {
            return Some(BindingUsage::new_known());
        };
        if self
            .model
            .has_unknowable_reference_to(symbol.semantic_name())
        {
            return None;
        }
        let mut usage = BindingUsage::new_known();
        for reference in symbol
            .uses()
            .filter(|reference| reference.is_outside(snippet))
        {
            if reference.access() != Access::Write {
                usage.mark_read();
            }
            if matches!(reference.access(), Access::Write | Access::Mutate) {
                usage.mark_write();
            }
            if reference.access() == Access::Type {
                usage.mark_type();
            } else {
                usage.mark_value();
            }
        }
        Some(usage)
    }

    fn is_binding_used(&self, name: &str, kind: BindingUsageKind) -> bool {
        let Some(snippet) = self.snippet.as_ref() else {
            return false;
        };
        let Some(scope) = snippet.scope() else {
            return false;
        };
        let name = unescape_js_identifier(name);
        let namespaces = match kind {
            BindingUsageKind::Any => &Namespace::ALL[..],
            BindingUsageKind::Value => &[Namespace::Value],
            BindingUsageKind::Type => &[Namespace::Type, Namespace::Namespace],
        };
        if self.model.has_unknowable_reference_to(name.as_ref()) {
            return true;
        }
        namespaces.iter().copied().any(|namespace| {
            scope.is_open(namespace)
                || scope
                    .lookup(namespace, name.as_ref())
                    .is_some_and(|symbol| {
                        symbol.uses().any(|reference| {
                            reference.namespace() == namespace && reference.is_outside(snippet)
                        })
                    })
        })
    }
}
