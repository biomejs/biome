use crate::FrameworkSemanticModel;
use biome_astro_semantic::AstroEmbeddedSemanticModel;
use biome_rowan::TextSize;
use biome_semantic::{EmbeddedSemanticModel, PrepareAnalyzedModel};
use biome_svelte_semantic::SvelteEmbeddedSemanticModel;
use biome_vue_semantic::{VueModelForTree, VueSemanticModel};

/// The framework that owns a host semantic model.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FrameworkKind {
    Astro,
    Svelte,
    Vue,
}

#[derive(Clone)]
enum HostModel {
    Absent,
    Current(FrameworkSemanticModel),
    Outdated(FrameworkKind),
}

#[derive(Clone)]
enum EmbeddedModel {
    Astro(AstroEmbeddedSemanticModel),
    Svelte(SvelteEmbeddedSemanticModel),
    Vue(VueModelForTree),
}

/// Owns the host model and the view prepared for one analyzer run.
///
/// The host can be absent or outdated while `analyzed_view` still describes
/// the current syntax tree.
#[derive(Clone)]
pub struct FrameworkModel<View> {
    host: HostModel,
    embedded_model: Option<EmbeddedModel>,
    analyzed_view: Option<View>,
}

impl<View> Default for FrameworkModel<View> {
    fn default() -> Self {
        Self {
            host: HostModel::Absent,
            embedded_model: None,
            analyzed_view: None,
        }
    }
}

impl<View> FrameworkModel<View> {
    /// Creates a current host model and selects the snippet at `snippet_offset`.
    pub fn current(model: FrameworkSemanticModel, snippet_offset: TextSize) -> Self {
        let embedded_model = Some(match &model {
            FrameworkSemanticModel::Astro(model) => EmbeddedModel::Astro(
                AstroEmbeddedSemanticModel::new(model.clone(), snippet_offset),
            ),
            FrameworkSemanticModel::Svelte(model) => EmbeddedModel::Svelte(
                SvelteEmbeddedSemanticModel::new(model.clone(), snippet_offset),
            ),
            FrameworkSemanticModel::Vue(model) => {
                EmbeddedModel::Vue(VueModelForTree::new(model.clone(), snippet_offset))
            }
        });
        Self {
            host: HostModel::Current(model),
            embedded_model,
            analyzed_view: None,
        }
    }

    /// Creates a current model for an analyzed host document rather than one
    /// of its embedded snippets.
    pub fn current_document(model: FrameworkSemanticModel) -> Self {
        let embedded_model = match &model {
            FrameworkSemanticModel::Vue(model) => Some(EmbeddedModel::Vue(
                VueModelForTree::standalone(model.clone()),
            )),
            FrameworkSemanticModel::Astro(_) | FrameworkSemanticModel::Svelte(_) => None,
        };
        Self {
            host: HostModel::Current(model),
            embedded_model,
            analyzed_view: None,
        }
    }

    /// Creates an outdated host model without retaining its stale ranges.
    pub fn outdated(kind: FrameworkKind) -> Self {
        Self {
            host: HostModel::Outdated(kind),
            embedded_model: None,
            analyzed_view: None,
        }
    }

    /// Returns the current native model, if the host model is usable.
    pub fn current_model(&self) -> Option<&FrameworkSemanticModel> {
        match &self.host {
            HostModel::Current(model) => Some(model),
            HostModel::Absent | HostModel::Outdated(_) => None,
        }
    }

    /// Returns the current Vue model of the host document.
    pub fn current_vue_model(&self) -> Option<&VueSemanticModel> {
        match self.current_model() {
            Some(FrameworkSemanticModel::Vue(model)) => Some(model),
            Some(FrameworkSemanticModel::Astro(_) | FrameworkSemanticModel::Svelte(_)) | None => {
                None
            }
        }
    }

    /// Returns the selected Vue embedded model even when its snippet is missing.
    pub fn vue_embedded_model(&self) -> Option<&VueModelForTree> {
        match &self.embedded_model {
            Some(EmbeddedModel::Vue(model)) => Some(model),
            Some(EmbeddedModel::Astro(_) | EmbeddedModel::Svelte(_)) | None => None,
        }
    }

    /// Returns the semantic model selected for the embedded snippet.
    pub fn embedded_model(&self) -> Option<&dyn EmbeddedSemanticModel> {
        match &self.embedded_model {
            Some(EmbeddedModel::Astro(model)) => Some(model),
            Some(EmbeddedModel::Svelte(model)) => Some(model),
            Some(EmbeddedModel::Vue(model)) => Some(model),
            None => None,
        }
    }

    /// Returns whether the embedded model describes the selected tree.
    pub fn embedded_model_describes_tree(&self) -> Option<bool> {
        match &self.embedded_model {
            Some(EmbeddedModel::Astro(model)) => Some(model.describes_tree()),
            Some(EmbeddedModel::Svelte(model)) => Some(model.describes_tree()),
            Some(EmbeddedModel::Vue(model)) => Some(model.describes_tree()),
            None => None,
        }
    }

    pub fn is_current(&self) -> bool {
        matches!(self.host, HostModel::Current(_))
    }

    pub fn is_outdated(&self) -> bool {
        matches!(self.host, HostModel::Outdated(_))
    }

    /// Returns whether collected names supplement the host model.
    pub fn uses_source_supplement(&self) -> bool {
        matches!(
            self.host,
            HostModel::Current(FrameworkSemanticModel::Vue(_))
                | HostModel::Outdated(FrameworkKind::Vue)
        )
    }

    /// Returns the model prepared for the current syntax tree.
    pub fn analyzed_view(&self) -> Option<&View> {
        self.analyzed_view.as_ref()
    }

    pub fn has_analyzed_view(&self) -> bool {
        self.analyzed_view.is_some()
    }

    /// Prepares and stores the model visible from one analyzed syntax tree.
    pub fn prepare_analyzed_view<Provider, Input>(
        &mut self,
        provider: &Provider,
        input: Input,
    ) -> bool
    where
        Provider: PrepareAnalyzedModel<Input, AnalyzedModel = View>,
    {
        let Some(view) = provider.prepare_analyzed_model(input) else {
            return false;
        };
        self.analyzed_view = Some(view);
        true
    }
}
