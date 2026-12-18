use crate::cli_options::CliOptions;
use crate::commands::daemon::read_most_recent_log_file;
use crate::service::enumerate_pipes;
use crate::{CliDiagnostic, CliSession, VERSION, service};
use biome_analyze::RuleFilter;
use biome_configuration::Rules;
use biome_configuration::analyzer::{DomainSelector, RuleDomainValue};
use biome_console::fmt::{Display, Formatter};
use biome_console::{
    ConsoleExt, DebugDisplay, DisplayOption, HorizontalLine, KeyValuePair, Padding, SOFT_LINE, fmt,
    markup,
};
use biome_diagnostics::termcolor::{ColorChoice, WriteColor};
use biome_diagnostics::{PrintDescription, Severity, termcolor};
use biome_flags::biome_env;
use biome_fs::OsFileSystem;
use biome_resolver::FsWithResolverProxy;
use biome_service::Workspace;
use biome_service::configuration::load_configuration;
use biome_service::settings::Settings;
use biome_service::workspace::{RageEntry, RageParams, client};
use camino::{Utf8Path, Utf8PathBuf};
use std::collections::BTreeSet;
use std::{env, io, ops::Deref, sync::Arc};
use terminal_size::terminal_size;
use tokio::runtime::Runtime;

/// Handler for the `rage` command
pub(crate) fn rage(
    session: CliSession,
    cli_options: &CliOptions,
    daemon_logs: bool,
    formatter: bool,
    linter: bool,
) -> Result<(), CliDiagnostic> {
    let terminal_supports_colors = termcolor::BufferWriter::stdout(ColorChoice::Auto)
        .buffer()
        .supports_color();

    let biome_env = biome_env();

    session.app.console.log(markup!("CLI:\n"
    {KeyValuePair::new("Version", markup!({VERSION}))}
    {KeyValuePair::new("Color support", markup!({DebugDisplay(terminal_supports_colors)}))}

    {Section("Platform")}
    {KeyValuePair::new("CPU Architecture", markup!({std::env::consts::ARCH}))}
    {KeyValuePair::new("OS", markup!({std::env::consts::OS}))}
    {Section("Environment")}
    {biome_env}
    {EnvVarOs("NO_COLOR")}
    {EnvVarOs("TERM")}
    {EnvVarOs("JS_RUNTIME_VERSION")}
    {EnvVarOs("JS_RUNTIME_NAME")}
    {EnvVarOs("NODE_PACKAGE_MANAGER")}

    {RageConfiguration { fs: session.app.workspace.fs(), formatter, linter, cli_options }}
    {WorkspaceRage(session.app.workspace.deref())}
    ));

    if daemon_logs {
        match session.app.workspace.server_info() {
            Some(_) => {
                session.app.console.log(markup!({
                    ConnectedClientServerLog(session.app.workspace.deref())
                }));
            }
            None => {
                session
                    .app
                    .console
                    .log(markup!("Discovering running Biome servers..."));
                session.app.console.log(markup!({ RunningBiomeServer }));
            }
        }
    }
    Ok(())
}

struct WorkspaceRage<'a>(&'a dyn Workspace);

impl Display for WorkspaceRage<'_> {
    fn fmt(&self, fmt: &mut Formatter) -> io::Result<()> {
        let workspace = self.0;

        let rage_result = workspace.rage(RageParams {});

        match rage_result {
            Ok(result) => {
                for entry in result.entries {
                    match entry {
                        RageEntry::Section(title) => {
                            Section(&title).fmt(fmt)?;
                        }
                        RageEntry::Pair { name, value } => {
                            KeyValuePair::new(&name, markup!({ value })).fmt(fmt)?;
                        }
                        RageEntry::Markup(markup) => markup.fmt(fmt)?,
                    }
                }

                Ok(())
            }
            Err(err) => {
                writeln!(fmt)?;
                (markup! {<Error>"\u{2716} Workspace rage failed:"</Error>}).fmt(fmt)?;

                writeln!(fmt, " {err}")
            }
        }
    }
}

/// Prints information about other running biome server instances.
struct RunningBiomeServer;

impl Display for RunningBiomeServer {
    fn fmt(&self, f: &mut Formatter) -> io::Result<()> {
        let versions = match enumerate_pipes() {
            Ok(iter) => iter,
            Err(err) => {
                (markup! {<Error>"\u{2716} Enumerating Biome instances failed:"</Error>}).fmt(f)?;
                return writeln!(f, " {err}");
            }
        };

        for (version, path) in versions {
            if version == biome_configuration::VERSION {
                let runtime = Runtime::new()?;
                match service::open_transport(runtime) {
                    Ok(None) => {
                        markup!(
                            {Section("Server")}
                            {KeyValuePair::new("Status", markup!(<Dim>"stopped"</Dim>))}
                        )
                        .fmt(f)?;
                        continue;
                    }
                    Ok(Some(transport)) => {
                        let header = "Running Biome Server: ";
                        let width = {
                            if cfg!(debug_assertions) {
                                78
                            } else {
                                terminal_size().map_or(78, |(width, _)| width.0 as usize)
                            }
                        };
                        let width = width.saturating_sub(header.len());

                        markup!("\n"<Emphasis>{header}</Emphasis>{HorizontalLine::new(width)}"

"<Info>"\u{2139} The client isn't connected to any server but rage discovered this running Biome server."</Info>"
")
                .fmt(f)?;

                        match client(transport, Arc::new(OsFileSystem::default())) {
                            Ok(client) => WorkspaceRage(client.deref()).fmt(f)?,
                            Err(err) => {
                                markup!(<Error>"\u{2716} Failed to connect: "</Error>).fmt(f)?;
                                writeln!(f, "{err}")?;
                            }
                        }
                    }
                    Err(err) => {
                        markup!("\n"<Error>"\u{2716} Failed to connect: "</Error>).fmt(f)?;
                        writeln!(f, "{err}")?;
                    }
                }

                BiomeServerLog.fmt(f)?;
            } else {
                let header = "Incompatible Biome Server: ";
                let width = {
                    if cfg!(debug_assertions) {
                        78
                    } else {
                        terminal_size().map_or(78, |(width, _)| width.0 as usize)
                    }
                };
                let width = width.saturating_sub(header.len());
                markup!("\n"<Emphasis>{header}</Emphasis>{HorizontalLine::new(width)}"

"<Info>"\u{2139} Rage discovered this running server using an incompatible version of Biome."</Info>"
")
        .fmt(f)?;

                markup!(
                    {Section("Server")}
                    {KeyValuePair::new("Version", markup!({version.as_str()}))}
                    {KeyValuePair::new("Path", markup!({path.as_str()}))}
                )
                .fmt(f)?;
            }
        }

        Ok(())
    }
}

struct RageConfiguration<'a> {
    fs: &'a dyn FsWithResolverProxy,
    formatter: bool,
    linter: bool,
    cli_options: &'a CliOptions,
}

impl Display for RageConfiguration<'_> {
    fn fmt(&self, fmt: &mut Formatter) -> io::Result<()> {
        Section("Biome Configuration").fmt(fmt)?;

        let working_dir = self.fs.working_directory().unwrap_or_default();
        let path_hint = self
            .cli_options
            .as_configuration_path_hint(working_dir.as_path());
        match load_configuration(self.fs, path_hint) {
            Ok(loaded_configuration) => {
                if loaded_configuration.directory_path().is_none() {
                    markup! {
                        {KeyValuePair::new("Status", markup!(<Dim>"Not set"</Dim>))}
                        {ConfigPath("unset")}
                    }
                    .fmt(fmt)?;
                } else {
                    let configuration = loaded_configuration.resolved_configuration();
                    let extended_configurations = loaded_configuration.extended_configurations();
                    let directory_path = loaded_configuration
                        .directory_path()
                        .map(Utf8Path::to_path_buf);
                    let file_path = loaded_configuration.file_path().map(Utf8Path::to_path_buf);
                    let diagnostics = loaded_configuration.diagnostics;
                    let vcs_enabled = configuration.is_vcs_enabled();
                    let mut settings = Settings::default();
                    settings
                        .merge_with_configuration(
                            configuration.clone(),
                            None,
                            extended_configurations,
                        )
                        .unwrap();

                    let status = if !diagnostics.is_empty() {
                        let max_severity = diagnostics
                            .iter()
                            .map(|d| d.severity())
                            .max()
                            .unwrap_or_default();

                        for diagnostic in diagnostics {
                            (markup! {
                                 {KeyValuePair::new("Error", markup!{
                                     {format!{"{}", PrintDescription(&diagnostic)}}
                                 })}
                            })
                            .fmt(fmt)?;
                        }
                        match max_severity {
                            Severity::Hint | Severity::Information => {
                                markup!(<Dim>"Loaded successfully."</Dim>)
                            }
                            Severity::Warning => markup!(<Dim>"Loaded with warnings."</Dim>),
                            Severity::Fatal | Severity::Error => {
                                markup!(<Dim>"Loaded with errors."</Dim>)
                            }
                        }
                    } else {
                        markup!(<Dim>"Loaded successfully."</Dim>)
                    };

                    let config_path = file_path.as_ref().map_or_else(
                        || directory_path.as_ref().unwrap().as_str(),
                        |path| {
                            self.fs
                                .working_directory()
                                .and_then(|wd| path.strip_prefix(wd).ok())
                                .unwrap_or(path)
                                .as_str()
                        },
                    );

                    markup! (
                        {KeyValuePair::new("Status", status)}
                        {ConfigPath(config_path)}
                        {KeyValuePair::new("Formatter enabled", markup!({DebugDisplay(settings.is_formatter_enabled())}))}
                        {KeyValuePair::new("Linter enabled", markup!({DebugDisplay(settings.is_linter_enabled())}))}
                        {KeyValuePair::new("Assist enabled", markup!({DebugDisplay(settings.is_assist_enabled())}))}
                        {KeyValuePair::new("VCS enabled", markup!({DebugDisplay(vcs_enabled)}))}
                        {KeyValuePair::new("HTML full support enabled", markup!({DisplayOption(configuration.html.as_ref().and_then(|html| html.experimental_full_support_enabled))}))}
                    ).fmt(fmt)?;

                    // Print formatter configuration if --formatter option is true
                    if self.formatter {
                        let formatter_configuration = configuration.get_formatter_configuration();
                        let includes = formatter_configuration.includes.map(|list| {
                            list.iter()
                                .map(|s| s.to_string())
                                .collect::<Vec<_>>()
                                .join(", ")
                        });
                        markup! (
                            {Section("Formatter")}
                            {KeyValuePair::new("Format with errors", markup!({DisplayOption(configuration.get_formatter_configuration().format_with_errors)}))}
                            {KeyValuePair::new("Indent style", markup!({DisplayOption(formatter_configuration.indent_style)}))}
                            {KeyValuePair::new("Indent width", markup!({DisplayOption(formatter_configuration.indent_width)}))}
                            {KeyValuePair::new("Line ending", markup!({DisplayOption(formatter_configuration.line_ending)}))}
                            {KeyValuePair::new("Line width", markup!({DisplayOption(formatter_configuration.line_width)}))}
                            {KeyValuePair::new("Attribute position", markup!({DisplayOption(formatter_configuration.attribute_position)}))}
                            {KeyValuePair::new("Bracket spacing", markup!({DisplayOption(formatter_configuration.bracket_spacing)}))}
                            {KeyValuePair::new("Includes", markup!({DisplayOption(includes)}))}
                        ).fmt(fmt)?;

                        let javascript_formatter_configuration =
                            configuration.get_javascript_formatter_configuration();
                        markup! (
                            {Section("JavaScript Formatter")}
                            {KeyValuePair::new("Enabled", markup!({DisplayOption(javascript_formatter_configuration.enabled)}))}
                            {KeyValuePair::new("JSX quote style", markup!({DisplayOption(javascript_formatter_configuration.jsx_quote_style)}))}
                            {KeyValuePair::new("Quote properties", markup!({DisplayOption(javascript_formatter_configuration.quote_properties)}))}
                            {KeyValuePair::new("Trailing commas", markup!({DisplayOption(javascript_formatter_configuration.trailing_commas)}))}
                            {KeyValuePair::new("Semicolons", markup!({DisplayOption(javascript_formatter_configuration.semicolons)}))}
                            {KeyValuePair::new("Arrow parentheses", markup!({DisplayOption(javascript_formatter_configuration.arrow_parentheses)}))}
                            {KeyValuePair::new("Bracket spacing", markup!({DisplayOption(javascript_formatter_configuration.bracket_spacing)}))}
                            {KeyValuePair::new("Bracket same line", markup!({DisplayOption(javascript_formatter_configuration.bracket_same_line)}))}
                            {KeyValuePair::new("Quote style", markup!({DisplayOption(javascript_formatter_configuration.quote_style)}))}
                            {KeyValuePair::new("Indent style", markup!({DisplayOption(javascript_formatter_configuration.indent_style)}))}
                            {KeyValuePair::new("Indent width", markup!({DisplayOption(javascript_formatter_configuration.indent_width)}))}
                            {KeyValuePair::new("Line ending", markup!({DisplayOption(javascript_formatter_configuration.line_ending)}))}
                            {KeyValuePair::new("Line width", markup!({DisplayOption(javascript_formatter_configuration.line_width.map(|lw| lw.value()))}))}
                            {KeyValuePair::new("Attribute position", markup!({DisplayOption(javascript_formatter_configuration.attribute_position)}))}
                        )
                        .fmt(fmt)?;

                        let json_formatter_configuration =
                            configuration.get_json_formatter_configuration();
                        markup! (
                            {Section("JSON Formatter")}
                            {KeyValuePair::new("Enabled", markup!({DisplayOption(json_formatter_configuration.enabled)}))}
                            {KeyValuePair::new("Indent style", markup!({DisplayOption(json_formatter_configuration.indent_style)}))}
                            {KeyValuePair::new("Indent width", markup!({DisplayOption(json_formatter_configuration.indent_width)}))}
                            {KeyValuePair::new("Line ending", markup!({DisplayOption(json_formatter_configuration.line_ending)}))}
                            {KeyValuePair::new("Line width", markup!({DisplayOption(json_formatter_configuration.line_width.map(|lw| lw.value()))}))}
                            {KeyValuePair::new("Trailing Commas", markup!({DisplayOption(json_formatter_configuration.trailing_commas)}))}
                            {KeyValuePair::new("Expand lists", markup!({DisplayOption(json_formatter_configuration.expand)}))}
                        ).fmt(fmt)?;

                        let css_formatter_configuration =
                            configuration.get_css_formatter_configuration();
                        markup! (
                            {Section("CSS Formatter")}
                            {KeyValuePair::new("Enabled", markup!({DisplayOption(css_formatter_configuration.enabled)}))}
                            {KeyValuePair::new("Indent style", markup!({DisplayOption(css_formatter_configuration.indent_style)}))}
                            {KeyValuePair::new("Indent width", markup!({DisplayOption(css_formatter_configuration.indent_width)}))}
                            {KeyValuePair::new("Line ending", markup!({DisplayOption(css_formatter_configuration.line_ending)}))}
                            {KeyValuePair::new("Line width", markup!({DisplayOption(css_formatter_configuration.line_width)}))}
                            {KeyValuePair::new("Quote style", markup!({DisplayOption(css_formatter_configuration.quote_style)}))}
                        ).fmt(fmt)?;

                        let graphql_formatter_configuration =
                            configuration.get_graphql_formatter_configuration();
                        markup! (
                            {Section("GraphQL Formatter")}
                            {KeyValuePair::new("Enabled", markup!({DisplayOption(graphql_formatter_configuration.enabled)}))}
                            {KeyValuePair::new("Indent style", markup!({DisplayOption(graphql_formatter_configuration.indent_style)}))}
                            {KeyValuePair::new("Indent width", markup!({DisplayOption(graphql_formatter_configuration.indent_width)}))}
                            {KeyValuePair::new("Line ending", markup!({DisplayOption(graphql_formatter_configuration.line_ending)}))}
                            {KeyValuePair::new("Line width", markup!({DisplayOption(graphql_formatter_configuration.line_width)}))}
                            {KeyValuePair::new("Bracket spacing", markup!({DisplayOption(graphql_formatter_configuration.bracket_spacing)}))}
                            {KeyValuePair::new("Quote style", markup!({DisplayOption(graphql_formatter_configuration.quote_style)}))}
                        ).fmt(fmt)?;
                    }

                    // Print linter configuration if --linter option is true
                    if self.linter {
                        let linter_configuration = configuration.get_linter_rules();
                        let enabled_rules = linter_enabled_rules(
                            &linter_configuration,
                            configuration.get_linter_domains(),
                        );

                        let javascript_linter = configuration.get_javascript_linter_configuration();
                        let json_linter = configuration.get_json_linter_configuration();
                        let css_linter = configuration.get_css_linter_configuration();
                        let graphql_linter = configuration.get_graphql_linter_configuration();
                        markup! (
                            {Section("Linter")}
                            {KeyValuePair::new("JavaScript enabled", markup!({DisplayOption(javascript_linter.enabled)}))}
                            {KeyValuePair::new("JSON enabled", markup!({DisplayOption(json_linter.enabled)}))}
                            {KeyValuePair::new("CSS enabled", markup!({DisplayOption(css_linter.enabled)}))}
                            {KeyValuePair::new("GraphQL enabled", markup!({DisplayOption(graphql_linter.enabled)}))}
                            {KeyValuePair::new("Recommended", markup!({DisplayOption(linter_configuration.recommended)}))}
                            {RageConfigurationLintRules("Enabled rules", enabled_rules)}
                        ).fmt(fmt)?;
                    }

                    let files_configuration = configuration.get_files_configuration();
                    let includes = files_configuration.includes.as_ref().map(|list| {
                        list.iter()
                            .map(|glob| glob.to_string())
                            .collect::<Vec<_>>()
                            .join(", ")
                    });
                    markup! (
                            {Section("Files")}
                            {KeyValuePair::new("Ignore Unknown", markup!({DisplayOption(files_configuration.ignore_unknown)}))}
                            {KeyValuePair::new("Includes", markup!({DisplayOption(includes)}))}
                        ).fmt(fmt)?;
                }
            }
            Err(err) => markup! (
                {KeyValuePair::new("Status", markup!(<Error>"Failed to load"</Error>))}
                {KeyValuePair::new("Error", markup!({format!("{err}")}))}
            )
            .fmt(fmt)?,
        }

        Ok(())
    }
}

fn linter_enabled_rules(
    rules: &Rules,
    domains: Option<&biome_configuration::analyzer::RuleDomains>,
) -> BTreeSet<RuleFilter<'static>> {
    let mut enabled_rules = rules
        .as_enabled_rules()
        .into_iter()
        .collect::<BTreeSet<_>>();

    if let Some(domains) = domains {
        let recommended_rules = Rules::default().as_enabled_rules();
        for (domain, domain_value) in domains.iter() {
            let domain_selector = DomainSelector(domain.as_str());
            let domain_rules = domain_selector
                .as_rule_filters()
                .into_iter()
                .filter(|rule| rule.group() != "nursery");
            match domain_value {
                RuleDomainValue::All => enabled_rules.extend(domain_rules),
                RuleDomainValue::None => {
                    for rule in domain_rules {
                        enabled_rules.remove(&rule);
                    }
                }
                RuleDomainValue::Recommended => enabled_rules
                    .extend(domain_rules.filter(|rule| recommended_rules.contains(rule))),
            }
        }
    }

    enabled_rules
}

struct RageConfigurationLintRules<'a>(&'a str, BTreeSet<RuleFilter<'static>>);

impl Display for RageConfigurationLintRules<'_> {
    fn fmt(&self, fmt: &mut Formatter<'_>) -> io::Result<()> {
        let rules_str = self.0;
        let padding = Padding::new(2);
        let padding_rules = Padding::new(4);
        fmt.write_markup(markup! {{padding}{rules_str}":"})?;
        fmt.write_markup(markup! {{SOFT_LINE}})?;
        for rule in &self.1 {
            fmt.write_markup(markup! {{padding_rules}{rule}})?;
            fmt.write_markup(markup! {{SOFT_LINE}})?;
        }

        Ok(())
    }
}

struct EnvVarOs(&'static str);

impl fmt::Display for EnvVarOs {
    fn fmt(&self, fmt: &mut Formatter) -> io::Result<()> {
        let name = self.0;
        match env::var_os(name) {
            None => KeyValuePair::new(name, markup! { <Dim>"unset"</Dim> }).fmt(fmt),
            Some(value) => {
                KeyValuePair::new(name, markup! {{DisplayOption(value.to_str())}}).fmt(fmt)
            }
        }
    }
}

struct Section<'a>(&'a str);

impl Display for Section<'_> {
    fn fmt(&self, fmt: &mut Formatter) -> io::Result<()> {
        writeln!(fmt, "\n{}:", self.0)
    }
}

struct BiomeServerLog;

impl Display for BiomeServerLog {
    fn fmt(&self, fmt: &mut Formatter) -> io::Result<()> {
        if let Ok(Some(log)) = read_most_recent_log_file(
            biome_env()
                .value_for("BIOME_LOG_PATH")
                .map(Utf8PathBuf::from),
            biome_env()
                .value_for("BIOME_LOG_PREFIX_NAME")
                .unwrap_or("server.log".to_string()),
        ) {
            markup!("\n"<Emphasis><Underline>"Biome Server Log:"</Underline></Emphasis>"

"<Warn>"\u{26a0} Please review the content of the log file before sharing it publicly as it may contain sensitive information:
  * Path names that may reveal your name, a project name, or the name of your employer.
  * Source code
"</Warn>)
            .fmt(fmt)?;

            write!(fmt, "\n{log}")?;
        }

        Ok(())
    }
}

/// Prints the server logs but only if the client is connected to a biome server.
struct ConnectedClientServerLog<'a>(&'a dyn Workspace);

impl Display for ConnectedClientServerLog<'_> {
    fn fmt(&self, fmt: &mut Formatter) -> io::Result<()> {
        if self.0.server_info().is_some() {
            BiomeServerLog.fmt(fmt)
        } else {
            Ok(())
        }
    }
}

/// Prints the config path, but only if it is set.
struct ConfigPath<'a>(&'a str);

impl Display for ConfigPath<'_> {
    fn fmt(&self, fmt: &mut Formatter) -> io::Result<()> {
        let path = self.0;
        if path.is_empty() {
            KeyValuePair::new("Path", markup! { <Dim>"unset"</Dim> }).fmt(fmt)
        } else {
            KeyValuePair::new("Path", markup!({ DebugDisplay(path) })).fmt(fmt)
        }
    }
}
