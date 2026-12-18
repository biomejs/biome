use crate::commands::print_configuration_diagnostics;
use crate::{CliDiagnostic, CliSession};
use biome_configuration::ConfigurationPathHint;
use biome_console::fmt::Formatter;
use biome_console::{ConsoleExt, markup};
use biome_diagnostics::{
    Advices, Category, Diagnostic, LogCategory, PrintDiagnostic, Severity, Visit, category,
};
use biome_service::WorkspaceError;
use biome_service::workspace::{
    FileContent, GetFormatterIRParams, GetSemanticModelParams, GetSyntaxTreeParams,
    GetSyntaxTreeResult, OpenFileParams, OpenProjectParams, ProjectConfiguration, ScanKind,
    ScanProjectParams,
};
use camino::Utf8PathBuf;
use std::ffi::OsString;

pub(crate) struct InspectFile<'a> {
    pub(crate) path: OsString,
    pub(crate) ast: bool,
    pub(crate) ir: bool,
    pub(crate) semantic: bool,
    pub(crate) session: CliSession<'a>,
}

pub(crate) fn inspect_file(payload: InspectFile) -> Result<(), CliDiagnostic> {
    let InspectFile {
        path,
        ast,
        ir,
        semantic,
        session,
    } = payload;

    let workspace = &*session.app.workspace;
    let console = session.app.console;
    let fs = workspace.fs();

    let path = fs.biome_path(&Utf8PathBuf::try_from(path).unwrap());

    if !fs.path_is_file(path.as_path()) {
        return Err(CliDiagnostic::unexpected_argument(
            "The path must be a file",
            "inspect file file.js",
        ));
    }

    let working_directory = fs.working_directory().unwrap_or_default();
    let result = workspace.open_project(OpenProjectParams {
        path: fs.biome_path(&working_directory),
        open_uninitialized: true,
    })?;
    let project_key = result.project_key;

    let result = workspace.scan_project(ScanProjectParams {
        project_key,
        watch: false,
        force: false,
        scan_kind: ScanKind::NoScanner,
        verbose: false,
        load_configuration_only: false,
        configuration: Some(ProjectConfiguration::FileSystem(
            ConfigurationPathHint::FromWorkspace(working_directory),
        )),
        inline_configuration: None,
    })?;
    print_configuration_diagnostics(&result.diagnostics, console, false)?;

    let file_content = fs
        .read_file_from_path(path.as_path())
        .map_err(WorkspaceError::from)?;

    workspace.open_file(OpenFileParams {
        project_key,
        path: path.clone(),
        content: FileContent::FromClient {
            content: file_content,
            version: 0,
        },
        document_file_source: None,
        persist_node_cache: false,
        inline_config: None,
        editor_features: None,
    })?;

    let GetSyntaxTreeResult {
        cst: cst_string,
        ast: ast_string,
    } = workspace.get_syntax_tree(GetSyntaxTreeParams {
        project_key,
        path: path.clone(),
    })?;

    let mut diagnostic = InspectFileDiagnostic::new(cst_string);

    if ast {
        diagnostic.ast = Some(ast_string);
    }

    if ir {
        let ir_string = workspace.get_formatter_ir(GetFormatterIRParams {
            project_key,
            path: path.clone(),
        })?;
        diagnostic.ir = Some(ir_string);
    }

    if semantic {
        // Not all languages have a semantic model, and those that don't, will throw an error.
        let result = workspace.get_semantic_model(GetSemanticModelParams {
            project_key,
            path: path.clone(),
        });
        if let Ok(semantic) = result {
            diagnostic.semantic = Some(semantic);
        }
    }

    console.log(markup! {
        {PrintDiagnostic::simple(&diagnostic)}
    });

    Ok(())
}

#[derive(Debug, Default)]
struct InspectFileDiagnostic {
    cst: String,
    ast: Option<String>,
    ir: Option<String>,
    semantic: Option<String>,
}

impl InspectFileDiagnostic {
    fn new(cst: String) -> Self {
        Self {
            cst,
            ast: None,
            ir: None,
            semantic: None,
        }
    }
}

impl Diagnostic for InspectFileDiagnostic {
    fn category(&self) -> Option<&'static Category> {
        Some(category!("inspect"))
    }

    fn severity(&self) -> Severity {
        Severity::Information
    }

    fn description(&self, fmt: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        fmt.write_str("Below the information requested.")
    }

    fn message(&self, fmt: &mut Formatter<'_>) -> std::io::Result<()> {
        fmt.write_str("Below the information requested.")
    }
    fn advices(&self, visitor: &mut dyn Visit) -> std::io::Result<()> {
        self.record(visitor)
    }
}

impl Advices for InspectFileDiagnostic {
    fn record(&self, visitor: &mut dyn Visit) -> std::io::Result<()> {
        visitor.record_log(LogCategory::None, &markup! {"CST"})?;
        visitor.record_log(LogCategory::None, &self.cst.as_str())?;

        if let Some(ast) = &self.ast.as_ref() {
            visitor.record_log(LogCategory::None, &markup! {"AST"})?;
            visitor.record_log(LogCategory::None, &ast.as_str())?;
        }

        if let Some(ir) = &self.ir.as_ref() {
            visitor.record_log(LogCategory::None, &markup! {"IR"})?;
            visitor.record_log(LogCategory::None, &ir.as_str())?;
        }

        if let Some(semantic) = &self.semantic.as_ref() {
            visitor.record_log(LogCategory::None, &markup! {"Semantic model"})?;
            visitor.record_log(LogCategory::None, &semantic.as_str())?;
        }
        Ok(())
    }
}
