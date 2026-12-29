#[cfg(feature = "schema")]
mod generate_bindings;
#[cfg(feature = "configuration")]
mod generate_configuration;
#[cfg(feature = "external_data")]
mod generate_css_baseline;
#[cfg(feature = "external_data")]
mod generate_css_keywords;
#[cfg(feature = "external_data")]
mod generate_license;
#[cfg(feature = "configuration")]
mod generate_migrate_eslint;
#[cfg(feature = "configuration")]
mod generate_migrate_stylelint;
#[cfg(feature = "external_data")]
mod generate_module_replacements;
#[cfg(feature = "rules_metadata")]
mod generate_rules_metadata;
mod generate_sass_functions;
use xtask_glue::{Result, project_root, pushd};

#[cfg(feature = "schema")]
use crate::generate_bindings::generate_workspace_bindings;
#[cfg(feature = "configuration")]
use crate::generate_configuration::generate_rule_options;
#[cfg(feature = "configuration")]
use crate::generate_configuration::generate_rules_configuration;
#[cfg(feature = "external_data")]
use crate::generate_css_baseline::generate_css_baseline;
#[cfg(feature = "external_data")]
use crate::generate_css_keywords::generate_css_keywords;
#[cfg(feature = "external_data")]
use crate::generate_license::generate_license;
#[cfg(feature = "configuration")]
use crate::generate_migrate_eslint::generate_migrate_eslint;
#[cfg(feature = "configuration")]
use crate::generate_migrate_stylelint::generate_migrate_stylelint;
#[cfg(feature = "external_data")]
use crate::generate_module_replacements::generate_module_replacements;
#[cfg(feature = "rules_metadata")]
use crate::generate_rules_metadata::generate_rules_metadata;
use crate::generate_sass_functions::generate_sass_functions;

#[cfg(feature = "global_types")]
use xtask_codegen::generate_global_types;
use xtask_codegen::{
    TaskCommand, generate_analyzer, generate_analyzer_rule_options, generate_ast,
    generate_formatters, generate_new_analyzer_rule, generate_tables, move_rule::move_rule,
    promote_rules::promote_rules, task_command,
};
use xtask_glue::Mode::Overwrite;

fn main() -> Result<()> {
    let _d = pushd(project_root());
    let result = task_command().fallback_to_usage().run();

    match result {
        TaskCommand::Formatter {
            allow_dirty,
            allow_staged,
        } => {
            generate_formatters(allow_dirty, allow_staged);
        }
        TaskCommand::Analyzer => {
            generate_analyzer()?;
        }
        TaskCommand::Configuration => {
            #[cfg(feature = "configuration")]
            generate_rule_options(Overwrite)?;
            #[cfg(feature = "configuration")]
            generate_rules_configuration(Overwrite)?;
        }
        TaskCommand::MigrateEslint => {
            #[cfg(feature = "configuration")]
            generate_migrate_eslint(Overwrite)?;
        }
        TaskCommand::MigrateStylelint => {
            #[cfg(feature = "configuration")]
            generate_migrate_stylelint(Overwrite)?;
        }
        TaskCommand::RulesMetadata { out } => {
            #[cfg(feature = "rules_metadata")]
            generate_rules_metadata(out)?;
            #[cfg(not(feature = "rules_metadata"))]
            let _ = out;
        }
        TaskCommand::Schema => {
            #[cfg(feature = "schema")]
            xtask_codegen::generate_schema::generate_configuration_schema(Overwrite)?;
        }
        TaskCommand::Bindings => {
            #[cfg(feature = "schema")]
            generate_workspace_bindings(Overwrite)?;
        }
        #[cfg(feature = "global_types")]
        TaskCommand::GlobalTypes => {
            generate_global_types::run()?;
        }
        TaskCommand::License => {
            #[cfg(feature = "external_data")]
            generate_license(Overwrite)?;
        }
        TaskCommand::Grammar(language_list) => {
            generate_ast(Overwrite, language_list)?;
        }
        TaskCommand::Unicode => {
            generate_tables()?;
        }
        TaskCommand::CssBaseline => {
            #[cfg(feature = "external_data")]
            generate_css_baseline(Overwrite)?;
        }
        TaskCommand::CssKeywords => {
            #[cfg(feature = "external_data")]
            generate_css_keywords(Overwrite)?;
        }
        TaskCommand::SassFunctions => {
            generate_sass_functions(Overwrite)?;
        }
        TaskCommand::ModuleReplacements => {
            #[cfg(feature = "external_data")]
            generate_module_replacements(Overwrite)?;
        }
        TaskCommand::NewRule {
            category,
            name,
            kind,
        } => {
            generate_new_analyzer_rule(kind, category, &name);
            generate_analyzer_rule_options(&name, Overwrite, true)?;
        }
        TaskCommand::MoveRule { name, group } => {
            move_rule(&name, &group)?;
        }
        TaskCommand::PromoteRules { manifest } => {
            promote_rules(&manifest)?;
        }
        TaskCommand::All => {
            generate_tables()?;
            generate_ast(Overwrite, vec![])?;
            generate_formatters(false, false);
            generate_analyzer()?;
            #[cfg(feature = "configuration")]
            generate_rules_configuration(Overwrite)?;
            #[cfg(feature = "schema")]
            xtask_codegen::generate_schema::generate_configuration_schema(Overwrite)?;
            #[cfg(feature = "schema")]
            generate_workspace_bindings(Overwrite)?;
        }
    }

    Ok(())
}
