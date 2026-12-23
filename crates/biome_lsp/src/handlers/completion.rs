use crate::diagnostics::LspError;
use crate::session::Session;
use anyhow::Context;
use biome_lsp_converters::{from_proto, to_proto};
use biome_service::Workspace;
use biome_service::settings::EditorFeature;
use biome_service::workspace::CompletionsParams;
use tower_lsp_server::ls_types::{
    CompletionItem, CompletionParams, CompletionResponse, CompletionTextEdit, TextEdit,
};
use tracing::debug;

/// Handler for the `textDocument/completion` LSP request.
///
/// Answers nothing while the `completion` setting is disabled. A client that
/// can't register capabilities dynamically is told about completion at
/// startup whatever its settings, so it sends requests even while the
/// setting is disabled.
#[tracing::instrument(
    level = "debug",
    skip_all,
    fields(
        text_document_uri = display(params.text_document_position.text_document.uri.as_str()),
        position = ?params.text_document_position.position,
    )
)]
pub(crate) fn completion(
    session: &Session,
    params: CompletionParams,
) -> Result<Option<CompletionResponse>, LspError> {
    if !session
        .extension_settings
        .read()
        .editor_features()
        .contains(EditorFeature::Completion)
    {
        debug!("Completion is disabled in the settings");
        return Ok(None);
    }
    let url = params.text_document_position.text_document.uri;
    let position = params.text_document_position.position;
    let Some(doc) = session.document(&url) else {
        debug!("The document isn't open");
        return Ok(None);
    };

    if session.requires_configuration()
        && !session.configuration_status(doc.project_key).is_loaded()
    {
        debug!("The project's required configuration isn't loaded");
        return Ok(None);
    }

    let position_encoding = session.position_encoding();
    let offset =
        from_proto::offset(&doc.line_index, position, position_encoding).with_context(|| {
            format!(
                "failed to access position {position:?} in document {}",
                url.as_str()
            )
        })?;
    let Some(result) = session
        .workspace_for_request()
        .completions(CompletionsParams {
            project_key: doc.project_key,
            path: doc.path.clone(),
            version: doc.version,
            offset,
        })?
    else {
        debug!("The position has no completions");
        return Ok(None);
    };
    debug!(candidates = result.candidates.len(), "Completions found");

    let range = to_proto::range(&doc.line_index, result.range, position_encoding)?;
    let items = result
        .candidates
        .into_iter()
        .map(|candidate| CompletionItem {
            label: candidate.name.clone(),
            text_edit: Some(CompletionTextEdit::Edit(TextEdit {
                range,
                new_text: candidate.name,
            })),
            ..CompletionItem::default()
        })
        .collect();
    Ok(Some(CompletionResponse::Array(items)))
}
