use crate::WorkspaceError;
use crate::diagnostics::{QueryDiagnostic, SearchError};
use crate::settings::SettingsWithEditor;
use crate::workspace::{PatternId, SearchCapture, SearchLanguage, SearchMatch, SearchQuery};
use biome_fs::BiomePath;
use biome_grit_patterns::{
    CompilePatternOptions, CssTargetLanguage, GritQuery, GritQueryEffect, GritTargetFile,
    GritTargetLanguage, JsTargetLanguage, JsonTargetLanguage, compile_pattern_with_options,
};
use biome_languages::DocumentFileSource;
use biome_parser::AnyParse;
use biome_rowan::TextRange;
use papaya::HashMap;
use rustc_hash::FxBuildHasher;
use std::collections::BTreeMap;
use std::fmt::Display;

#[derive(Default)]
pub struct GritSearchQuery {
    patterns: HashMap<PatternId, GritQuery, FxBuildHasher>,
}

impl SearchQuery for GritSearchQuery {
    fn parse_pattern(
        &self,
        pattern: &str,
        target_language: SearchLanguage,
    ) -> Result<PatternId, WorkspaceError> {
        let target_language = match target_language {
            SearchLanguage::Css => GritTargetLanguage::from(CssTargetLanguage),
            SearchLanguage::Js => GritTargetLanguage::from(JsTargetLanguage),
            SearchLanguage::Json => GritTargetLanguage::from(JsonTargetLanguage),
        };
        let options = CompilePatternOptions::default().with_default_language(target_language);
        let pattern = compile_pattern_with_options(pattern, options)?;

        let pattern_id = self.generate_pattern_id();
        self.patterns.pin().insert(pattern_id.clone(), pattern);
        Ok(pattern_id)
    }

    fn drop_pattern(&self, pattern_id: PatternId) {
        self.patterns.pin().remove(&pattern_id);
    }

    fn search(
        &self,
        path: &BiomePath,
        _file_source: &DocumentFileSource,
        parse: AnyParse,
        _settings: &SettingsWithEditor,
        pattern_id: PatternId,
        include_captures: bool,
    ) -> Result<Vec<SearchMatch>, WorkspaceError> {
        let patterns = self.patterns.pin();
        let query = patterns
            .get(&pattern_id)
            .ok_or_else(WorkspaceError::invalid_pattern)?;
        let file = GritTargetFile::new(path.as_path(), parse);
        let (result, mut captures) = if include_captures {
            query.execute_optimized_with_captures(file)
        } else {
            query
                .execute_optimized(file)
                .map(|result| (result, BTreeMap::new()))
        }
        .map_err(to_search_error)?;

        let mut matches = Vec::new();
        for effect in result.effects {
            let GritQueryEffect::Match(found) = effect else {
                continue;
            };
            for range in &found.ranges {
                matches.push(SearchMatch {
                    range: to_text_range(range.start_byte, range.end_byte),
                    captures: captures
                        .remove(range)
                        .unwrap_or_default()
                        .into_iter()
                        .map(|capture| SearchCapture {
                            name: capture.name,
                            range: to_text_range(capture.range.start_byte, capture.range.end_byte),
                        })
                        .collect(),
                });
            }
        }

        Ok(matches)
    }
}

fn to_search_error(error: impl Display) -> WorkspaceError {
    WorkspaceError::SearchError(SearchError::QueryError(QueryDiagnostic(error.to_string())))
}

fn to_text_range(start_byte: u32, end_byte: u32) -> TextRange {
    TextRange::new(start_byte.into(), end_byte.into())
}
