use super::{
    Access, Namespace, RefSite, Resolution, Snippet, SnippetHost, Symbol, SymbolKind,
    VueModelForTree,
};
use biome_js_syntax::unescape_js_identifier;
use biome_semantic::{Binding, BindingUsage, BindingUsageKind, EmbeddedSemanticModel};

impl VueModelForTree {
    fn symbol(&self, binding: Binding<'_>) -> Option<Symbol> {
        let snippet = self.snippet()?;
        let host_range = binding.range() + snippet.offset();
        self.model().symbols().find(|symbol| {
            symbol.host_range() == host_range
                && names_match(symbol.name(), binding.name())
                && symbol
                    .snippet()
                    .is_some_and(|candidate| candidate.id() == snippet.id())
        })
    }

    /// Returns whether `binding` is a declaration introduced by template syntax.
    pub fn contains_binding_declaration(&self, binding: Binding<'_>) -> bool {
        self.symbol(binding).is_some_and(|symbol| {
            matches!(symbol.kind(), SymbolKind::VForAlias | SymbolKind::SlotParam)
        })
    }

    /// Returns whether a custom-directive reference outside the selected
    /// snippet uses the binding named `name`.
    pub fn is_vue_directive_used(&self, name: &str) -> bool {
        let Some(snippet) = self.snippet() else {
            return false;
        };
        self.model()
            .symbols()
            .filter(|symbol| {
                symbol_belongs_to(symbol, &snippet) && names_match(symbol.name(), name)
            })
            .any(|symbol| {
                !symbol.has_complete_uses()
                    || symbol.uses().any(|reference| {
                        reference_is_outside(&reference, &snippet)
                            && matches!(reference.site(), RefSite::DirectiveName(_))
                    })
            })
    }
}

impl EmbeddedSemanticModel for VueModelForTree {
    fn is_known_unresolved_reference(&self, range: biome_rowan::TextRange) -> Option<bool> {
        self.snippet()?
            .references()
            .find(|reference| reference.range() == range)
            .and_then(|reference| match reference.resolution() {
                Resolution::Unresolved => Some(true),
                Resolution::Unknowable => None,
                Resolution::Symbol(_) | Resolution::Global => Some(false),
            })
    }

    fn contains_binding(&self, name: &str) -> bool {
        self.snippet()
            .filter(|snippet| !matches!(snippet.host(), SnippetHost::Script(_)))
            .is_some_and(|snippet| {
                let name = unescape_js_identifier(name);
                if snippet.references().any(|reference| {
                    names_match(reference.name(), &name)
                        && reference.resolution() == Resolution::Unresolved
                }) {
                    return false;
                }
                snippet.lookup(&name).is_some()
                    || self
                        .model()
                        .template_component()
                        .is_some_and(|component| !component.is_complete(Namespace::Binding))
            })
    }

    fn binding_usage(&self, binding: Binding<'_>) -> Option<BindingUsage> {
        let snippet = self.snippet()?;
        let Some(symbol) = self.symbol(binding) else {
            return Some(BindingUsage::new_known());
        };
        if !symbol.has_complete_uses() {
            return None;
        }
        let mut usage = BindingUsage::new_known();
        for reference in symbol
            .uses()
            .filter(|reference| reference_is_outside(reference, &snippet))
        {
            if reference.access() != Access::Write {
                usage.mark_read();
            }
            if matches!(reference.access(), Access::Write | Access::Mutate) {
                usage.mark_write();
            }
            if reference.is_type_only() {
                usage.mark_type();
            } else {
                usage.mark_value();
            }
        }
        Some(usage)
    }

    fn is_binding_used(&self, name: &str, kind: BindingUsageKind) -> bool {
        let Some(snippet) = self.snippet() else {
            return false;
        };
        self.model()
            .symbols()
            .filter(|symbol| {
                symbol_belongs_to(symbol, &snippet) && names_match(symbol.name(), name)
            })
            .any(|symbol| {
                !symbol.has_complete_uses()
                    || symbol
                        .uses()
                        .filter(|reference| reference_is_outside(reference, &snippet))
                        .any(|reference| match kind {
                            BindingUsageKind::Any => true,
                            BindingUsageKind::Value => !reference.is_type_only(),
                            BindingUsageKind::Type => reference.is_type_only(),
                        })
            })
    }
}

fn symbol_belongs_to(symbol: &Symbol, snippet: &Snippet) -> bool {
    symbol
        .snippet()
        .is_some_and(|candidate| candidate.id() == snippet.id())
}

fn reference_is_outside(reference: &super::Reference, snippet: &Snippet) -> bool {
    reference
        .snippet()
        .is_none_or(|candidate| candidate.id() != snippet.id())
}

fn names_match(left: &str, right: &str) -> bool {
    unescape_js_identifier(left) == unescape_js_identifier(right)
}
