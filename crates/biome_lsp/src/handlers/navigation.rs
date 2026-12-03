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
use std::str::FromStr;
use tower_lsp_server::ls_types::*;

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
                path: path.clone(),
                cursor_range,
                enabled,
            });
    // The feature might not have access to all files per design e.g. node_modules dependencies.
    // This will return a `Result`, but we shouldn't bubble it as an error to the user.
    let Ok(result) = result else {
        return Ok(None);
    };

    match result {
        Some(definition) => {
            let result = if definition.matches.is_empty() {
                None
            } else if definition.matches.len() == 1 {
                let (definition_path, range) = &definition.matches[0];

                Some(GotoDefinitionResponse::Scalar(to_location(
                    session,
                    definition_path,
                    range,
                    &doc,
                    position_encoding,
                    &url,
                    &path,
                )?))
            } else {
                let locations: Vec<_> = definition
                    .matches
                    .iter()
                    .map(|(definition_path, range)| {
                        to_location(
                            session,
                            definition_path,
                            range,
                            &doc,
                            position_encoding,
                            &url,
                            &path,
                        )
                    })
                    .collect::<Result<Vec<_>, _>>()?;

                Some(GotoDefinitionResponse::Array(locations))
            };

            Ok(result)
        }
        None => Ok(None),
    }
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
    } else {
        let workspace = session.workspace_for_request();
        let content =
            match workspace.get_file_content(biome_service::workspace::GetFileContentParams {
                project_key: doc.project_key,
                path: definition_path.clone(),
            }) {
                Ok(content) => content,
                // The workspace only holds the content of documents it opened or indexed. A
                // definition can be in another file, such as a type declaration file in
                // `node_modules`, so read that file from the file system.
                Err(_) => workspace
                    .fs()
                    .read_file_from_path(definition_path.as_path())
                    .map_err(biome_diagnostics::Error::from)?,
            };
        let target_line_index = LineIndex::new(&content);
        to_proto::range(&target_line_index, *definition_range, position_encoding)?
    };

    Ok(Location {
        uri: target_uri,
        range: target_range,
    })
}

fn uri_from_document_path(session: &Session, path: &BiomePath) -> Result<Uri, LspError> {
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
