use crate::diagnostics::LspError;
use crate::documents::Document;
use crate::session::Session;
use anyhow::Context;
use biome_fs::BiomePath;
use biome_line_index::LineIndex;
use biome_lsp_converters::{PositionEncoding, from_proto, to_proto};
use biome_rowan::TextRange;
use biome_service::Workspace;
use biome_service::settings::EditorFeature;
use biome_service::workspace::GoToDefinitionResult;
#[cfg(feature = "lsp_language_features")]
use biome_service::workspace::TypeDefinitionParams;
use std::str::FromStr;
use tower_lsp_server::ls_types::*;
#[cfg(feature = "lsp_language_features")]
use tracing::debug;

pub(crate) fn goto_definition(
    session: &Session,
    params: tower_lsp_server::ls_types::GotoDefinitionParams,
) -> Result<Option<GotoDefinitionResponse>, LspError> {
    let url = params.text_document_position_params.text_document.uri;
    let Some(doc) = session.document(&url) else {
        return Ok(None);
    };
    let path = doc.path.clone();

    let position_encoding = session.position_encoding();
    let cursor_offset = from_proto::offset(
        &doc.line_index,
        params.text_document_position_params.position,
        position_encoding,
    )
    .with_context(|| {
        format!(
            "failed to access position {:?} in document {}",
            params.text_document_position_params.position,
            url.as_str()
        )
    })?;

    let cursor_range = TextRange::new(cursor_offset, cursor_offset);

    let enabled = session
        .extension_settings
        .read()
        .editor_features()
        .contains(EditorFeature::GotoDefinition);

    let result =
        session
            .workspace()
            .go_to_definition(biome_service::workspace::GoToDefinitionParams {
                project_key: doc.project_key,
                path,
                cursor_range,
                enabled,
            });
    // The feature might not have access to all files per design e.g. node_modules dependencies.
    // This will return a `Result`, but we shouldn't bubble it as an error to the user.
    let Ok(result) = result else {
        return Ok(None);
    };

    match result {
        Some(definition) => to_response(session, &definition, &doc, &url),
        None => Ok(None),
    }
}

/// Handler for the `textDocument/typeDefinition` LSP request.
///
/// Answers nothing while the `typeDefinition` setting is disabled. A client
/// that can't register capabilities dynamically is told about type-definition
/// at startup whatever its settings, so it sends requests even while the
/// setting is disabled.
#[cfg(feature = "lsp_language_features")]
#[tracing::instrument(
    level = "debug",
    skip_all,
    fields(
        text_document_uri = display(params.text_document_position_params.text_document.uri.as_str()),
        position = ?params.text_document_position_params.position,
    )
)]
pub(crate) fn goto_type_definition(
    session: &Session,
    params: request::GotoTypeDefinitionParams,
) -> Result<Option<request::GotoTypeDefinitionResponse>, LspError> {
    if !session
        .extension_settings
        .read()
        .editor_features()
        .contains(EditorFeature::TypeDefinition)
    {
        debug!("Type-definition is disabled in the settings");
        return Ok(None);
    }
    let url = params.text_document_position_params.text_document.uri;
    let position = params.text_document_position_params.position;
    let Some(doc) = session.document(&url) else {
        debug!("The document isn't open");
        return Ok(None);
    };

    let offset = from_proto::offset(&doc.line_index, position, session.position_encoding())
        .with_context(|| {
            format!(
                "failed to access position {position:?} in document {}",
                url.as_str()
            )
        })?;
    let Some(definition) =
        session
            .workspace_for_request()
            .type_definition(TypeDefinitionParams {
                project_key: doc.project_key,
                path: doc.path.clone(),
                offset,
            })?
    else {
        debug!("The position has no type-definition");
        return Ok(None);
    };

    to_response(session, &definition, &doc, &url)
}

/// Returns the locations of `definition`, found from the cursor in `doc`,
/// whose URI is `url`. A definition without matches has no response.
fn to_response(
    session: &Session,
    definition: &GoToDefinitionResult,
    doc: &Document,
    url: &Uri,
) -> Result<Option<GotoDefinitionResponse>, LspError> {
    let position_encoding = session.position_encoding();
    let mut locations = definition
        .matches
        .iter()
        .map(|(definition_path, range)| {
            to_location(
                session,
                definition_path,
                range,
                doc,
                position_encoding,
                url,
                &doc.path,
            )
        })
        .collect::<Result<Vec<_>, _>>()?;

    Ok(match locations.len() {
        0 => None,
        1 => locations.pop().map(GotoDefinitionResponse::Scalar),
        _ => Some(GotoDefinitionResponse::Array(locations)),
    })
}

fn to_location(
    session: &Session,
    definition_path: &BiomePath,
    definition_range: &TextRange,
    doc: &Document,
    position_encoding: PositionEncoding,
    original_uri: &Uri,
    original_path: &BiomePath,
) -> Result<Location, LspError> {
    let target_uri = if definition_path == original_path {
        original_uri.clone()
    } else {
        uri_from_document_path(session, definition_path)?
    };

    // For same-file definitions, reuse the existing LineIndex.
    // For cross-file definitions, read the target and build a LineIndex.
    let target_range = if definition_path == original_path {
        to_proto::range(&doc.line_index, *definition_range, position_encoding)?
    } else if *definition_range == TextRange::default() {
        // The start of a file, such as the destination of a module path, has
        // the same position in every file, including one that the workspace
        // doesn't read, such as an image.
        Range::default()
    } else {
        let content = session.workspace_for_request().get_file_content(
            biome_service::workspace::GetFileContentParams {
                project_key: doc.project_key,
                path: definition_path.clone(),
            },
        )?;
        let target_line_index = LineIndex::new(&content);
        to_proto::range(&target_line_index, *definition_range, position_encoding)?
    };

    Ok(Location {
        uri: target_uri,
        range: target_range,
    })
}

pub(crate) fn uri_from_document_path(session: &Session, path: &BiomePath) -> Result<Uri, LspError> {
    match session.document_uri(path) {
        Some(uri) => Ok(uri),
        None => uri_from_path(path),
    }
}

fn uri_from_path(path: &BiomePath) -> Result<Uri, LspError> {
    let url = url::Url::from_file_path(path.as_path()).map_err(|_| {
        LspError::from(anyhow::anyhow!(
            "failed to convert path to URL: {}",
            path.as_path()
        ))
    })?;
    Uri::from_str(url.as_str())
        .map_err(|err| LspError::from(anyhow::anyhow!("failed to convert URL to URI: {err}")))
}
