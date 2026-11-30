use crate::diagnostics::LspError;
use crate::documents::Document;
use crate::handlers::navigation::uri_from_document_path;
use crate::session::Session;
use anyhow::Context;
use biome_fs::BiomePath;
use biome_line_index::LineIndex;
use biome_lsp_converters::{from_proto, to_proto};
use biome_rowan::TextRange;
use biome_service::Workspace;
use biome_service::settings::EditorFeature;
use biome_service::workspace::{
    GetFileContentParams, HoverFormat, HoverLink, HoverParams, HoverTypeDefinition,
};
use tower_lsp_server::ls_types::{
    self as lsp, Hover, HoverContents, MarkupContent, MarkupKind, Uri,
};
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
    let markdown = session.supports_hover_markdown();
    let type_link = match &result.type_definition {
        Some(type_definition) if markdown => type_link(session, &doc, &url, type_definition),
        _ => None,
    };
    let declaration_link = match &result.declared_in {
        Some(destination) if markdown => {
            destination
                .0
                .as_path()
                .file_name()
                .zip(link_target(session, &doc, &url, destination))
        }
        _ => None,
    };
    let (kind, format) = if markdown {
        (
            MarkupKind::Markdown,
            HoverFormat::Markdown {
                language: doc.file_source.file_extension(),
                type_link: type_link
                    .as_ref()
                    .map(|(label, target)| HoverLink { label, target }),
                declaration_link: declaration_link
                    .as_ref()
                    .map(|(label, target)| HoverLink { label, target }),
            },
        )
    } else {
        (MarkupKind::PlainText, HoverFormat::PlainText)
    };
    let value = result.print(&format).context("failed to print the hover")?;

    Ok(Some(Hover {
        contents: HoverContents::Markup(MarkupContent { kind, value }),
        range: Some(range),
    }))
}

/// Returns the label and the target of the link to the declaration of
/// `type_definition`, or `None` when a document can't be read. The label is
/// the type name as written in `doc`.
fn type_link(
    session: &Session,
    doc: &Document,
    url: &Uri,
    type_definition: &HoverTypeDefinition,
) -> Option<(String, String)> {
    let content = session
        .workspace_for_request()
        .get_file_content(GetFileContentParams {
            project_key: doc.project_key,
            path: doc.path.clone(),
        })
        .ok()?;
    let name = content.get(std::ops::Range::<usize>::from(type_definition.name))?;
    Some((
        name.to_string(),
        link_target(session, doc, url, &type_definition.destination)?,
    ))
}

/// Returns the target of a link to `destination`, found from `doc`, or `None`
/// when the document of `destination` can't be read. The target is the URI of
/// that document with a `#L<line>,<column>` fragment, both counted from 1,
/// which editors such as VS Code open at that position.
fn link_target(
    session: &Session,
    doc: &Document,
    url: &Uri,
    (path, range): &(BiomePath, TextRange),
) -> Option<String> {
    let position_encoding = session.position_encoding();
    let (uri, start) = if *path == doc.path {
        (
            url.clone(),
            to_proto::position(&doc.line_index, range.start(), position_encoding).ok()?,
        )
    } else {
        let content = session
            .workspace_for_request()
            .get_file_content(GetFileContentParams {
                project_key: doc.project_key,
                path: path.clone(),
            })
            .ok()?;
        (
            uri_from_document_path(session, path).ok()?,
            to_proto::position(&LineIndex::new(&content), range.start(), position_encoding).ok()?,
        )
    };
    Some(format!(
        "{}#L{},{}",
        uri.as_str(),
        start.line + 1,
        start.character + 1
    ))
}
