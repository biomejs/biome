use crate::diagnostics::LspError;
use crate::session::Session;
use anyhow::Context;
use biome_lsp_converters::{from_proto, to_proto};
use biome_service::Workspace;
use biome_service::settings::EditorFeature;
use biome_service::workspace::HoverParams;
use tower_lsp_server::ls_types::{self as lsp, Hover, HoverContents, MarkupContent, MarkupKind};
use tracing::debug;

/// Handler for the `textDocument/hover` LSP request.
///
/// Answers nothing while the `hover` setting is disabled. A client that can't
/// register capabilities dynamically is told about hover at startup whatever
/// its settings, so it sends requests even while the setting is disabled.
#[tracing::instrument(
    level = "debug",
    skip_all,
    fields(
        text_document_uri = display(params.text_document_position_params.text_document.uri.as_str()),
        position = ?params.text_document_position_params.position,
    )
)]
pub(crate) fn hover(
    session: &Session,
    params: lsp::HoverParams,
) -> Result<Option<Hover>, LspError> {
    if !session
        .extension_settings
        .read()
        .editor_features()
        .contains(EditorFeature::Hover)
    {
        debug!("Hover is disabled in the settings");
        return Ok(None);
    }
    let url = params.text_document_position_params.text_document.uri;
    let position = params.text_document_position_params.position;
    let Some(doc) = session.document(&url) else {
        debug!("The document isn't open");
        return Ok(None);
    };

    let position_encoding = session.position_encoding();
    let offset =
        from_proto::offset(&doc.line_index, position, position_encoding).with_context(|| {
            format!(
                "failed to access position {position:?} in document {}",
                url.as_str()
            )
        })?;
    let Some(result) = session.workspace_for_request().hover(HoverParams {
        project_key: doc.project_key,
        path: doc.path.clone(),
        offset,
    })?
    else {
        debug!("The position has no hover");
        return Ok(None);
    };
    debug!("Hover found");

    let range = to_proto::range(&doc.line_index, result.range, position_encoding)?;
    let declaration = result
        .declaration
        .print()
        .context("failed to print the declaration")?;
    let (kind, mut value) = if session.supports_hover_markdown() {
        let language = doc.file_source.file_extension();
        // A fence longer than any run of backticks in the declaration, such as
        // one in a template literal, keeps the code block closed.
        let longest_backticks = declaration
            .split(|character| character != '`')
            .map(str::len)
            .max()
            .unwrap_or_default();
        let fence = "`".repeat(longest_backticks.max(2) + 1);
        (
            MarkupKind::Markdown,
            format!("{fence}{language}\n{declaration}\n{fence}"),
        )
    } else {
        (MarkupKind::PlainText, declaration)
    };
    if let Some(documentation) = result.documentation {
        value.push_str("\n\n");
        value.push_str(&documentation);
    }

    Ok(Some(Hover {
        contents: HoverContents::Markup(MarkupContent { kind, value }),
        range: Some(range),
    }))
}
