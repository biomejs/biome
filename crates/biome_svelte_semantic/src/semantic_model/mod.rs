mod builder;
mod db;
mod embedded_model;
mod javascript;
mod mode;
mod model;
mod snippets;
mod template;

pub use db::{svelte_model_from_source, svelte_model_from_source_with_options};
pub use embedded_model::SvelteEmbeddedSemanticModel;
pub use model::*;
pub use snippets::SvelteSnippet;

use biome_html_syntax::HtmlRoot;
use biome_languages::javascript::{JsEmbeddingKind, SvelteEmbeddingKind};
use builder::ModelBuilder;
use javascript::{
    Placement, add_prop_write, collect_free_references, declare_bindings, resolve_free_name,
};
use template::{Template, collect_template};

/// Additional inputs used to build a Svelte semantic model.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SvelteSemanticModelOptions {
    /// Configured globals available to embedded JavaScript and TypeScript.
    pub globals: Vec<Box<str>>,
}

/// Builds the semantic model of one Svelte component.
pub fn svelte_model(host: &HtmlRoot, snippets: &[SvelteSnippet]) -> SvelteSemanticModel {
    svelte_model_with_options(host, snippets, SvelteSemanticModelOptions::default())
}

/// Builds the semantic model of one Svelte component with the supplied options.
pub fn svelte_model_with_options(
    host: &HtmlRoot,
    snippets: &[SvelteSnippet],
    options: SvelteSemanticModelOptions,
) -> SvelteSemanticModel {
    let mut builder = ModelBuilder::default();
    let template = collect_template(&mut builder, host);

    let mut order: Vec<_> = (0..snippets.len()).collect();
    order.sort_by_key(|index| snippets[*index].content_range.start());
    let mut placed = Vec::with_capacity(snippets.len());
    for index in order {
        let snippet = &snippets[index];
        let placement = place_snippet(&mut builder, &template, snippet);
        let id = builder.add_snippet(
            snippet.content_range,
            snippet.content_offset,
            snippet.source,
            placement.map_or(SnippetHost::Unknown, |placement| placement.host),
            placement.map(|placement| placement.scope),
        );
        placed.push((snippet, id, placement));
    }

    let mode = mode::component_mode(&builder, template.runes_option, &placed);
    builder.data.mode = mode;
    if mode == ComponentMode::Legacy {
        builder.open_all(template.scopes.instance, OpenReason::LegacyMode);
    }

    let mut exported_lets = Vec::new();
    for (snippet, id, placement) in &placed {
        if let Some(placement) = placement
            && declares_names(placement.host)
        {
            exported_lets.extend(declare_bindings(&mut builder, snippet, *id, *placement));
        }
    }
    for (snippet, id, placement) in &placed {
        if let Some(placement) = placement {
            let scope = builder.data.snippets[*id].scope.unwrap_or(placement.scope);
            collect_free_references(
                &mut builder,
                snippet,
                *id,
                placement.host,
                scope,
                &options.globals,
            );
        }
    }
    collect_markup_references(&mut builder, &template);
    if mode != ComponentMode::Runes {
        for symbol in exported_lets {
            add_prop_write(&mut builder, symbol);
        }
    }
    builder.finish()
}

/// Chooses the host and scope of a guest snippet.
///
/// Script content and `generics` attributes are matched by the script element
/// that contains them; template snippets by the content range the template
/// pass recorded. A snippet that failed to parse has its declaration scope
/// opened, or, for a template expression that declares nothing, an isolated
/// scope of its own.
fn place_snippet(
    builder: &mut ModelBuilder,
    template: &Template,
    snippet: &SvelteSnippet,
) -> Option<Placement> {
    let embedding = match snippet.source.as_embedding_kind() {
        JsEmbeddingKind::Svelte { embedding_kind, .. } => Some(*embedding_kind),
        _ => None,
    };
    let script = builder
        .data
        .scripts
        .iter_enumerated()
        .find(|(_, script)| script.range.contains_range(snippet.content_range))
        .map(|(id, script)| (id, script.scope));
    let mut placement = match (script, embedding) {
        (Some((id, scope)), Some(SvelteEmbeddingKind::Source) | None) => Placement {
            host: SnippetHost::Script(id),
            scope,
            name_scope: None,
        },
        (Some((id, _)), Some(SvelteEmbeddingKind::Generics)) => Placement {
            host: SnippetHost::Generics(id),
            scope: template.scopes.instance,
            name_scope: None,
        },
        _ => {
            let expected = template.expected.get(&snippet.content_range)?;
            Placement {
                host: expected.host,
                scope: expected.scope,
                name_scope: expected.name_scope,
            }
        }
    };
    if snippet.has_errors {
        if declares_names(placement.host) {
            builder.open_all(placement.scope, OpenReason::ParseError);
            if let Some(name_scope) = placement.name_scope {
                builder.open(name_scope, Namespace::Value, OpenReason::ParseError);
            }
        } else {
            let isolated = builder.add_scope(ScopeKind::Expression, Some(placement.scope));
            builder.open_all(isolated, OpenReason::ParseError);
            placement.scope = isolated;
        }
    }
    Some(placement)
}

fn declares_names(host: SnippetHost) -> bool {
    matches!(
        host,
        SnippetHost::Script(_)
            | SnippetHost::Generics(_)
            | SnippetHost::EachBinding
            | SnippetHost::AwaitValue
            | SnippetHost::AwaitError
            | SnippetHost::SnippetSignature
            | SnippetHost::Declaration
    )
}

fn collect_markup_references(builder: &mut ModelBuilder, template: &Template) {
    for reference in &template.markup_refs {
        let (resolution, base) = resolve_free_name(
            builder,
            reference.scope,
            Namespace::Value,
            reference.name.text(),
            reference.access,
            |_| false,
        );
        builder.add_reference(ReferenceData {
            range: reference.range,
            name: reference.name.clone(),
            snippet: None,
            site: reference.site,
            namespace: Namespace::Value,
            scope: Some(reference.scope),
            base,
            access: reference.access,
            resolution,
        });
    }
}
