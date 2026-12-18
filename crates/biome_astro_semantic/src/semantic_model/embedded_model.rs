use super::{Access, AstroSemanticModel, Namespace, Resolution, Snippet, Symbol};
use biome_js_syntax::unescape_js_identifier;
use biome_rowan::{TextRange, TextSize};
use biome_semantic::{Binding, BindingUsage, BindingUsageKind, EmbeddedSemanticModel};

/// The Astro semantic model selected for one embedded snippet.
#[derive(Clone, Debug)]
pub struct AstroEmbeddedSemanticModel {
    model: AstroSemanticModel,
    snippet: Option<Snippet>,
}

impl AstroEmbeddedSemanticModel {
    /// Selects the snippet whose tree starts at `offset`.
    pub fn new(model: AstroSemanticModel, offset: TextSize) -> Self {
        let snippet = model.snippet_at_offset(offset);
        Self { model, snippet }
    }

    /// Returns whether the model contains the selected snippet.
    pub fn describes_tree(&self) -> bool {
        self.snippet.is_some()
    }

    fn symbol(&self, binding: Binding<'_>) -> Option<Symbol> {
        let snippet = self.snippet.as_ref()?;
        let symbol = snippet
            .scope()?
            .symbol_at(binding.range() + snippet.content_offset())?;
        (unescape_js_identifier(symbol.name()) == unescape_js_identifier(binding.name()))
            .then_some(symbol)
    }
}

impl EmbeddedSemanticModel for AstroEmbeddedSemanticModel {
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
        [Namespace::Value, Namespace::Type, Namespace::Namespace]
            .into_iter()
            .any(|namespace| {
                scope.lookup(namespace, name.as_ref()).is_some() || scope.is_open(namespace)
            })
    }

    fn binding_usage(&self, binding: Binding<'_>) -> Option<BindingUsage> {
        let snippet = self.snippet.as_ref()?;
        let scope = snippet.scope()?;
        if [Namespace::Value, Namespace::Type, Namespace::Namespace]
            .into_iter()
            .any(|namespace| scope.is_open(namespace))
        {
            return None;
        }
        let Some(symbol) = self.symbol(binding) else {
            return Some(BindingUsage::new_known());
        };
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
        let namespaces = match kind {
            BindingUsageKind::Any => &[Namespace::Value, Namespace::Type, Namespace::Namespace][..],
            BindingUsageKind::Value => &[Namespace::Value],
            BindingUsageKind::Type => &[Namespace::Type, Namespace::Namespace],
        };
        snippet.is_used(namespaces, &unescape_js_identifier(name))
    }
}
