//! Codegen tools for generating Syntax and AST definitions. Derived from Rust analyzer's codegen
//!
mod ast;
mod css_kinds_src;
mod diagnostic_categories;
mod formatter;
mod generate_analyzer;
pub mod generate_analyzer_rule_options;
#[cfg(feature = "global_types")]
pub mod generate_global_types;
mod generate_grit_mappings;
mod generate_js_plugin_ast;
mod generate_macros;
pub mod generate_new_analyzer_rule;
mod generate_node_factory;
mod generate_nodes;
mod generate_nodes_mut;
mod generate_syntax_factory;
mod generate_syntax_kinds;
mod generate_target_language_constants;
mod graphql_kind_src;
mod grit_kinds_src;
mod js_kinds_src;
mod json_kinds_src;
mod markdown_kinds_src;
mod tailwind_kinds_src;
mod yaml_kinds_src;

#[cfg(feature = "schema")]
pub mod generate_schema;

mod html_kinds_src;
mod kind_src;
mod language_kind;
pub mod move_rule;
pub mod promote_rules;
mod termcolorful;
mod unicode;

use bpaf::Bpaf;
use std::path::{Path, PathBuf};

use crate::generate_new_analyzer_rule::Category;
use xtask_glue::{Mode, Result, glue::fs2};

pub use self::ast::generate_ast;
pub use self::formatter::generate_formatters;
pub use self::generate_analyzer::generate_analyzer;
pub use self::generate_analyzer_rule_options::{
    generate_analyzer_rule_options, get_analyzer_rule_options_path,
};
pub use self::generate_grit_mappings::generate_grit_mappings;
pub use self::generate_new_analyzer_rule::{LanguageKind, generate_new_analyzer_rule};
pub use self::unicode::generate_tables;

pub enum UpdateResult {
    NotUpdated,
    Updated,
}

/// A helper to update file on disk if it has changed.
/// With verify = false,
pub fn update(path: &Path, contents: &str, mode: &Mode) -> Result<UpdateResult> {
    match fs2::read_to_string(path) {
        Ok(old_contents) if old_contents == contents => {
            return Ok(UpdateResult::NotUpdated);
        }
        _ => (),
    }

    if *mode == Mode::Verify {
        anyhow::bail!("`{}` is not up-to-date", path.display());
    }

    eprintln!("updating {}", path.display());
    if let Some(parent) = path.parent()
        && !parent.exists()
    {
        fs2::create_dir_all(parent)?;
    }
    fs2::write(path, contents)?;
    Ok(UpdateResult::Updated)
}

pub fn to_capitalized(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        None => String::new(),
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
    }
}

#[derive(Debug, Clone, Bpaf)]
#[bpaf(options)]
pub enum TaskCommand {
    /// Generates formatters for each language
    #[bpaf(command)]
    Formatter {
        #[bpaf(long("allow-dirty"))]
        allow_dirty: bool,

        #[bpaf(long("allow-staged"))]
        allow_staged: bool,
    },
    /// Generate factory functions for the analyzer and the configuration of the analyzers
    #[bpaf(command)]
    Analyzer,
    /// Generate the part of the configuration that depends on some metadata
    #[bpaf(command)]
    Configuration,
    #[bpaf(command)]
    MigrateEslint,
    #[bpaf(command)]
    MigrateStylelint,
    /// Prints the metadata of every rule, and the upstream rules they reference, as JSON
    #[bpaf(command, long("rules-metadata"))]
    RulesMetadata {
        /// Write the JSON to this file instead of stdout. Relative paths are resolved against the repository root.
        #[bpaf(long("out"), argument("PATH"))]
        out: Option<std::path::PathBuf>,
    },
    /// Generate the JSON schema for the Biome configuration file format
    #[bpaf(command)]
    Schema,
    /// Generate TypeScript definitions for the JavaScript bindings to the Workspace API
    #[bpaf(command)]
    Bindings,
    /// Generates the built-in global type declarations from the TypeScript standard library.
    #[cfg(feature = "global_types")]
    #[bpaf(command, long("global-types"))]
    GlobalTypes,
    /// It updates the file that contains licenses
    #[bpaf(command)]
    License,
    /// Transforms ungram files into AST
    #[bpaf(command)]
    Grammar(Vec<String>),
    /// Generates unicode table inside lexer
    #[bpaf(command)]
    Unicode,
    /// Generates Baseline data for CSS features from web-features
    #[bpaf(command, long("css-baseline"))]
    CssBaseline,
    /// Generates CSS keywords from @webref/css
    #[bpaf(command, long("css-keywords"))]
    CssKeywords,
    /// Generates the functions of Sass's built-in modules
    #[bpaf(command, long("sass-functions"))]
    SassFunctions,
    /// Generates e18e module replacement data
    #[bpaf(command, long("module-replacements"))]
    ModuleReplacements,
    /// Creates a new lint rule
    #[bpaf(command, long("new-lintrule"))]
    NewRule {
        /// Path of the rule
        #[bpaf(long("kind"))]
        kind: LanguageKind,

        /// Name of the rule
        #[bpaf(long("name"))]
        name: String,

        /// Name of the rule
        #[bpaf(long("category"))]
        category: Category,
    },
    /// Promotes a nursery rule
    #[bpaf(command, long("move-rule"))]
    MoveRule {
        /// Path of the rule
        #[bpaf(long("name"), argument("STRING"))]
        name: String,
        /// Name of the rule
        #[bpaf(long("group"), argument("STRING"))]
        group: String,
    },
    /// Promotes nursery lint rules described by a JSON manifest
    #[bpaf(command, long("promote-rules"))]
    PromoteRules {
        /// Path to the promotion manifest
        #[bpaf(long("manifest"), argument("PATH"))]
        manifest: PathBuf,
    },
    /// Runs ALL the codegen
    #[bpaf(command)]
    All,
}
