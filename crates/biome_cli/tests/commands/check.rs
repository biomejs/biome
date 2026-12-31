use crate::TestArgs as Args;
use crate::configs::{
    CONFIG_FILE_SIZE_LIMIT, CONFIG_LINTER_DISABLED, CONFIG_LINTER_DISABLED_JSONC,
    CONFIG_LINTER_DOWNGRADE_DIAGNOSTIC, CONFIG_LINTER_SUPPRESSED_GROUP,
    CONFIG_LINTER_SUPPRESSED_RULE, CONFIG_LINTER_UPGRADE_DIAGNOSTIC, CONFIG_RECOMMENDED_GROUP,
};
use crate::snap_test::{SnapshotPayload, assert_file_contents, markup_to_string};
use crate::{
    FORMATTED, LINT_ERROR, PARSE_ERROR, assert_cli_snapshot, run_cli, run_cli_with_dyn_fs,
    run_cli_with_server_workspace,
};
use biome_console::{BufferConsole, LogLevel, MarkupBuf, markup};
use biome_fs::{ErrorEntry, FileSystemExt, MemoryFileSystem, OsFileSystem, TemporaryFs};
use camino::{Utf8Path, Utf8PathBuf};
use std::env::temp_dir;
use std::fs::{File, create_dir, create_dir_all, read_to_string, remove_dir_all};
use std::io::Write;
#[cfg(target_family = "unix")]
use std::os::unix::fs::symlink;
#[cfg(target_os = "windows")]
use std::os::windows::fs::{symlink_dir, symlink_file};

const ERRORS: &str = r#"
for(;true;);for(;true;);for(;true;);for(;true;);for(;true;);for(;true;);
for(;true;);for(;true;);for(;true;);for(;true;);for(;true;);for(;true;);
for(;true;);for(;true;);for(;true;);for(;true;);for(;true;);for(;true;);
for(;true;);for(;true;);for(;true;);for(;true;);for(;true;);for(;true;);
for(;true;);for(;true;);for(;true;);for(;true;);for(;true;);for(;true;);
for(;true;);for(;true;);for(;true;);for(;true;);for(;true;);for(;true;);
for(;true;);for(;true;);for(;true;);for(;true;);for(;true;);for(;true;);
for(;true;);for(;true;);for(;true;);for(;true;);for(;true;);for(;true;);
"#;

const NO_DEBUGGER: &str = "debugger;";
const NEW_SYMBOL: &str = "new Symbol(\"\");";

const FIX_BEFORE: &str = "
(1 >= -0)
";
const FIX_AFTER: &str = "1 >= 0;
";
const CHECK_FORMAT_AFTER: &str = "1 >= -0;
";

const APPLY_SUGGESTED_BEFORE: &str = "let a = 4;
debugger;
console.log(a);
";

const APPLY_SUGGESTED_AFTER: &str = "const a = 4;\nconsole.log(a);\n";

const JSX_FRAGMENT_ATTRIBUTE_BEFORE: &str = r#"const cases = (
  <>
    <Component selfClosing={<><div /></>} />
    <Component nested={<><><span /></></>} />
    <Component expression={<>{value}</>} />
  </>
);
"#;

const JSX_FRAGMENT_ATTRIBUTE_AFTER: &str = r#"const cases = (
	<>
		<Component selfClosing={<div />} />
		<Component nested={<span />} />
		<Component expression={value} />
	</>
);
"#;

const NO_DEBUGGER_BEFORE: &str = "debugger;\n";
const NO_DEBUGGER_AFTER: &str = "debugger;\n";

const UPGRADE_SEVERITY_CODE: &str = r#"if(!cond) { exprA(); } else { exprB() }"#;

const NURSERY_UNSTABLE: &str = r#"if(a = b) {}"#;

#[test]
fn ok() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("check.js");
    fs.insert(file_path.into(), FORMATTED.as_bytes());

    let (_, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");
}

#[test]
fn ok_read_only() {
    let fs = MemoryFileSystem::new_read_only();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("check.js");
    fs.insert(file_path.into(), FORMATTED.as_bytes());

    let (_, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");
}

#[test]
fn parse_error() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("check.js");
    fs.insert(file_path.into(), PARSE_ERROR.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", file_path.as_str()].as_slice()),
    );
    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "parse_error",
        fs,
        console,
        result,
    ));
}

#[test]
fn utf16_file_returns_error() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("check.js");
    fs.insert(
        file_path.into(),
        b"\xff\xfec\0o\0n\0s\0t\0 \0a\0 \0=\0 \x001\0;\0",
    );

    let (_, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--write", file_path.as_str()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");
}

#[test]
fn lint_error() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("check.js");
    fs.insert(file_path.into(), LINT_ERROR.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", file_path.as_str()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "lint_error",
        fs,
        console,
        result,
    ));
}

#[test]
fn maximum_diagnostics() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();
    let file_path = Utf8Path::new("check.js");
    fs.insert(file_path.into(), ERRORS.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", file_path.as_str()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    let messages = &console.out_buffer;

    assert_eq!(
        messages
            .iter()
            .filter(|m| m.level == LogLevel::Error)
            .count(),
        // 20 diagnostics, the max-diagnostics warning, and the summary
        22_usize
    );

    assert!(
        messages
            .iter()
            .filter(|m| m.level == LogLevel::Error)
            .any(|m| {
                let content = format!("{:?}", m.content);
                content.contains("The number of diagnostics exceeds the limit allowed")
                    && content.contains("Diagnostics not shown")
                    && content.contains("30")
            })
    );

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "maximum_diagnostics",
        fs,
        console,
        result,
    ));
}

#[test]
fn summary_is_printed_to_stderr() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();
    let file_path = Utf8Path::new("check.js");
    fs.insert(file_path.into(), NO_DEBUGGER.as_bytes());

    let (_, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--write", file_path.as_str()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    let messages = &console.out_buffer;

    assert!(
        messages.iter().all(|m| m.level == LogLevel::Error),
        "expected every message to be printed to stderr: {messages:?}"
    );

    let error_contents: Vec<_> = messages
        .iter()
        .map(|m| markup_to_string(markup! {{m.content}}))
        .collect();

    assert!(
        error_contents
            .iter()
            .any(|content| content.contains("Skipped") && content.contains("suggested fixes")),
        "{error_contents:#?}"
    );
    assert!(
        error_contents
            .iter()
            .any(|content| content.contains("Checked"))
    );
}

#[test]
fn apply_ok() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("fix.js");
    fs.insert(file_path.into(), FIX_BEFORE.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--write", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    let mut buffer = String::new();
    fs.open(file_path)
        .unwrap()
        .read_to_string(&mut buffer)
        .unwrap();

    assert_eq!(buffer, FIX_AFTER);

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "apply_ok",
        fs,
        console,
        result,
    ));
}

#[test]
fn apply_noop() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("fix.js");
    fs.insert(file_path.into(), FIX_AFTER.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--write", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "apply_noop",
        fs,
        console,
        result,
    ));
}

#[test]
fn apply_suggested_error() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("fix.js");
    fs.insert(file_path.into(), APPLY_SUGGESTED_BEFORE.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--unsafe", "--write", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "apply_suggested_error",
        fs,
        console,
        result,
    ));
}

#[test]
fn apply_suggested() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("fix.js");
    fs.insert(file_path.into(), APPLY_SUGGESTED_BEFORE.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--write", "--unsafe", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    let mut buffer = String::new();
    fs.open(file_path)
        .unwrap()
        .read_to_string(&mut buffer)
        .unwrap();

    assert_eq!(buffer, APPLY_SUGGESTED_AFTER);

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "apply_suggested",
        fs,
        console,
        result,
    ));
}

#[test]
fn check_write_unsafe_preserves_jsx_attribute_value_shape() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("fragment-attribute.tsx");
    fs.insert(file_path.into(), JSX_FRAGMENT_ATTRIBUTE_BEFORE.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "check",
                "--write",
                "--unsafe",
                "--only=complexity/noUselessFragments",
                file_path.as_str(),
            ]
            .as_slice(),
        ),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    let mut buffer = String::new();
    fs.open(file_path)
        .unwrap()
        .read_to_string(&mut buffer)
        .unwrap();

    assert_eq!(buffer, JSX_FRAGMENT_ATTRIBUTE_AFTER);

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "check_write_unsafe_preserves_jsx_attribute_value_shape",
        fs,
        console,
        result,
    ));
}

#[test]
fn apply_unsafe_with_error() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    // last line doesn't have code fix
    let source = "let a = 4;
debugger;
console.log(a);
function _f() { arguments; }
";

    let expected = "const a = 4;
console.log(a);
function _f() {\n\targuments;\n}
";

    let test1 = Utf8Path::new("test1.js");
    fs.insert(test1.into(), source.as_bytes());

    let test2 = Utf8Path::new("test2.js");
    fs.insert(test2.into(), source.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "check",
                "--write",
                "--unsafe",
                test1.as_str(),
                test2.as_str(),
            ]
            .as_slice(),
        ),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_file_contents(&fs, test1, expected);
    assert_file_contents(&fs, test2, expected);

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "apply_unsafe_with_error",
        fs,
        console,
        result,
    ));
}

#[test]
fn no_lint_if_linter_is_disabled_when_run_apply() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("fix.js");
    fs.insert(file_path.into(), FIX_BEFORE.as_bytes());

    let config_path = Utf8Path::new("biome.json");
    fs.insert(config_path.into(), CONFIG_LINTER_DISABLED.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--write", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    let mut buffer = String::new();
    fs.open(file_path)
        .unwrap()
        .read_to_string(&mut buffer)
        .unwrap();

    assert_eq!(buffer, CHECK_FORMAT_AFTER);

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "no_lint_if_linter_is_disabled_when_run_apply",
        fs,
        console,
        result,
    ));
}

#[test]
fn no_lint_if_linter_is_disabled_when_run_apply_biome_jsonc() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("fix.js");
    fs.insert(file_path.into(), FIX_BEFORE.as_bytes());

    let config_path = Utf8Path::new("biome.jsonc");
    fs.insert(config_path.into(), CONFIG_LINTER_DISABLED_JSONC.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--write", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    let mut buffer = String::new();
    fs.open(file_path)
        .unwrap()
        .read_to_string(&mut buffer)
        .unwrap();

    assert_eq!(buffer, CHECK_FORMAT_AFTER);

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "no_lint_if_linter_is_disabled_when_run_apply_biome_jsonc",
        fs,
        console,
        result,
    ));
}

#[test]
fn no_lint_if_linter_is_disabled() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("fix.js");
    fs.insert(file_path.into(), FIX_BEFORE.as_bytes());

    let config_path = Utf8Path::new("biome.json");
    fs.insert(config_path.into(), CONFIG_LINTER_DISABLED.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", file_path.as_str()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    let mut buffer = String::new();
    fs.open(file_path)
        .unwrap()
        .read_to_string(&mut buffer)
        .unwrap();

    assert_eq!(buffer, FIX_BEFORE);

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "no_lint_if_linter_is_disabled",
        fs,
        console,
        result,
    ));
}

#[test]
fn should_disable_a_rule() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("fix.js");
    fs.insert(file_path.into(), NO_DEBUGGER_BEFORE.as_bytes());

    let config_path = Utf8Path::new("biome.json");
    fs.insert(config_path.into(), CONFIG_LINTER_SUPPRESSED_RULE.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--write", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    let mut buffer = String::new();
    fs.open(file_path)
        .unwrap()
        .read_to_string(&mut buffer)
        .unwrap();

    assert_eq!(buffer, NO_DEBUGGER_AFTER);

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "should_disable_a_rule",
        fs,
        console,
        result,
    ));
}

#[test]
fn should_disable_a_rule_group() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("fix.js");
    fs.insert(file_path.into(), FIX_BEFORE.as_bytes());

    let config_path = Utf8Path::new("biome.json");
    fs.insert(
        config_path.into(),
        CONFIG_LINTER_SUPPRESSED_GROUP.as_bytes(),
    );

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--write", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    let mut buffer = String::new();
    fs.open(file_path)
        .unwrap()
        .read_to_string(&mut buffer)
        .unwrap();

    assert_eq!(buffer, "1 >= -0;\n");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "should_disable_a_rule_group",
        fs,
        console,
        result,
    ));
}

#[test]
fn downgrade_severity() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();
    let file_path = Utf8Path::new("biome.json");
    fs.insert(
        file_path.into(),
        CONFIG_LINTER_DOWNGRADE_DIAGNOSTIC.as_bytes(),
    );

    let file_path = Utf8Path::new("file.js");
    fs.insert(file_path.into(), NO_DEBUGGER.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", file_path.as_str()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    let messages = &console.out_buffer;

    assert_eq!(
        messages
            .iter()
            .filter(|m| m.level == LogLevel::Error)
            .filter(|m| {
                let content = format!("{:#?}", m.content);
                content.contains("suspicious/noDebugger")
            })
            .count(),
        1
    );

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "downgrade_severity",
        fs,
        console,
        result,
    ));
}

#[test]
fn upgrade_severity() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();
    let file_path = Utf8Path::new("biome.json");
    fs.insert(
        file_path.into(),
        CONFIG_LINTER_UPGRADE_DIAGNOSTIC.as_bytes(),
    );

    let file_path = Utf8Path::new("file.js");
    fs.insert(file_path.into(), UPGRADE_SEVERITY_CODE.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", file_path.as_str()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    let messages = &console.out_buffer;

    let error_count = messages
        .iter()
        .filter(|m| m.level == LogLevel::Error)
        .filter(|m| {
            let content = format!("{:?}", m.content);
            content.contains("style/noNegationElse")
        })
        .count();

    assert_eq!(
        error_count, 1,
        "expected 1 error-level message in console buffer, found {error_count:?}:\n{:?}",
        console.out_buffer
    );

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "upgrade_severity",
        fs,
        console,
        result,
    ));
}

#[test]
fn check_only_applies_selected_rule() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("file.js");
    fs.insert(file_path.into(), "debugger;\n".as_bytes());

    let (_fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--only=suspicious/noDebugger", file_path.as_str()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    let messages = &console.out_buffer;

    let error_count = messages
        .iter()
        .filter(|m| m.level == LogLevel::Error)
        .filter(|m| {
            let content = format!("{:#?}", m.content);
            content.contains("suspicious/noDebugger")
        })
        .count();

    assert_eq!(
        error_count, 1,
        "expected 1 error-level message for suspicious/noDebugger, found {error_count:?}: {messages:?}"
    );
}

#[test]
fn check_skip_suppresses_rule() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("file.js");
    fs.insert(file_path.into(), "debugger;\n".as_bytes());

    let (_fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--skip=suspicious/noDebugger", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    let messages = &console.out_buffer;
    let error_count = messages
        .iter()
        .filter(|m| m.level == LogLevel::Error)
        .filter(|m| {
            let content = format!("{:#?}", m.content);
            content.contains("suspicious/noDebugger")
        })
        .count();

    assert_eq!(
        error_count, 0,
        "expected no suspicious/noDebugger errors when skipped, found {error_count:?}: {messages:?}"
    );
}

#[test]
fn check_skip_takes_precedence_over_only() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("file.js");
    fs.insert(file_path.into(), "debugger;\n".as_bytes());

    let (_fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "check",
                "--only=suspicious/noDebugger",
                "--skip=suspicious/noDebugger",
                file_path.as_str(),
            ]
            .as_slice(),
        ),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    let messages = &console.out_buffer;
    let error_count = messages
        .iter()
        .filter(|m| m.level == LogLevel::Error)
        .filter(|m| {
            let content = format!("{:#?}", m.content);
            content.contains("suspicious/noDebugger")
        })
        .count();

    assert_eq!(
        error_count, 0,
        "expected skip to win over only, but found {error_count:?} error messages: {messages:?}"
    );
}

#[test]
fn check_only_project_rule() {
    let mut fs = TemporaryFs::new("check_only_project_rule");
    fs.create_file(
        "a.js",
        "import { b } from \"./b.js\";\n\nexport const a = () => b;\n",
    );
    fs.create_file(
        "b.js",
        "import { a } from \"./a.js\";\n\nexport const b = () => a;\n",
    );

    let mut console = BufferConsole::default();

    let result = run_cli_with_dyn_fs(
        Box::new(fs.create_os()),
        &mut console,
        Args::from(
            [
                "check",
                "--error-on-warnings",
                "--only=suspicious/noImportCycles",
                fs.cli_path(),
            ]
            .as_slice(),
        ),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "check_only_project_rule",
        fs.create_mem(),
        console,
        result,
    ));
}

#[test]
fn check_only_assist_action() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("file.js");
    fs.insert(
        file_path.into(),
        "import b from \"b\";\nimport a from \"a\";\n".as_bytes(),
    );

    let (_fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "check",
                "--assist-enabled=true",
                "--only=assist/source/organizeImports",
                file_path.as_str(),
            ]
            .as_slice(),
        ),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    let messages = &console.out_buffer;
    let error_count = messages
        .iter()
        .filter(|m| m.level == LogLevel::Error)
        .filter(|m| {
            let content = format!("{:#?}", m.content);
            content.contains("assist/source/organizeImports")
        })
        .count();

    assert_eq!(
        error_count, 1,
        "expected assist action to be enforced when selected with --only, found {error_count:?}: {messages:?}"
    );
}

#[test]
fn check_skip_assist_action_and_group() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("file.js");
    fs.insert(
        file_path.into(),
        "import b from \"b\";\nimport a from \"a\";\n".as_bytes(),
    );

    let (_fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "check",
                "--assist-enabled=true",
                "--only=assist/source",
                "--skip=assist/source/organizeImports",
                file_path.as_str(),
            ]
            .as_slice(),
        ),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    let messages = &console.out_buffer;
    let error_count = messages
        .iter()
        .filter(|m| m.level == LogLevel::Error)
        .filter(|m| {
            let content = format!("{:#?}", m.content);
            content.contains("assist/source/organizeImports")
        })
        .count();

    assert_eq!(
        error_count, 0,
        "expected assist action to be skipped when group and action are both provided, found {error_count:?}: {messages:?}"
    );
}

#[test]
fn no_lint_when_file_is_ignored() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("biome.json");
    fs.insert(
        file_path.into(),
        r#"{ "linter": { "includes": ["**", "!test.js"] } }"#.as_bytes(),
    );

    let file_path = Utf8Path::new("test.js");
    fs.insert(file_path.into(), FIX_BEFORE.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--write", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    let mut buffer = String::new();
    fs.open(file_path)
        .unwrap()
        .read_to_string(&mut buffer)
        .unwrap();

    assert_eq!(buffer, CHECK_FORMAT_AFTER);

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "no_lint_when_file_is_ignored",
        fs,
        console,
        result,
    ));
}

#[test]
fn no_lint_if_files_are_listed_in_ignore_option() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("biome.json");
    fs.insert(
        file_path.into(),
        r#"{
            "files": { "includes": ["**", "!test1.js"] },
            "linter": { "includes": ["**", "!test2.js"] }
        }"#
        .as_bytes(),
    );

    let file_path_test1 = Utf8Path::new("test1.js");
    fs.insert(file_path_test1.into(), FIX_BEFORE.as_bytes());

    let file_path_test2 = Utf8Path::new("test2.js");
    fs.insert(file_path_test2.into(), FIX_BEFORE.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "check",
                "--write",
                file_path_test1.as_str(),
                file_path_test2.as_str(),
            ]
            .as_slice(),
        ),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_file_contents(&fs, file_path_test1, FIX_BEFORE);
    assert_file_contents(&fs, file_path_test2, CHECK_FORMAT_AFTER);

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "no_lint_if_files_are_listed_in_ignore_option",
        fs,
        console,
        result,
    ));
}

/// Creating a symbolic link will fail on Windows if the current process is
/// unprivileged. Since running tests as administrator is uncommon and
/// constraining, this error gets silently ignored if we're not running on CI
/// (the workflows are being run with the correct permissions on CI)
#[cfg(target_os = "windows")]
macro_rules! check_windows_symlink {
    ($result:expr) => {
        match $result {
            Ok(res) => res,
            Err(err) if option_env!("CI") == Some("1") => panic!("failed to create symlink: {err}"),
            Err(_) => return,
        }
    };
}

#[test]
fn missing_path() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let root_path = Utf8PathBuf::from_path_buf(temp_dir())
        .unwrap()
        .join("check_missing_path");
    let missing_path = root_path.join("missing.js");

    let _ = remove_dir_all(&root_path);
    create_dir(&root_path).unwrap();

    let result = run_cli_with_dyn_fs(
        Box::new(OsFileSystem::new(root_path.clone())),
        &mut console,
        Args::from(["check", missing_path.as_str()].as_slice()),
    );

    remove_dir_all(root_path).unwrap();

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "missing_path",
        fs,
        console,
        result,
    ));
}

#[test]
fn fs_error_dereferenced_symlink() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let root_path = Utf8PathBuf::from_path_buf(temp_dir())
        .unwrap()
        .join("check_rome_test_broken_symlink");
    let subdir_path = root_path.join("prefix");

    let _ = remove_dir_all(&root_path);
    create_dir_all(subdir_path).unwrap();

    #[cfg(target_family = "unix")]
    {
        symlink(root_path.join("null"), root_path.join("broken_symlink")).unwrap();
    }

    #[cfg(target_os = "windows")]
    {
        check_windows_symlink!(symlink_file(
            root_path.join("null"),
            root_path.join("broken_symlink")
        ));
    }

    let result = run_cli_with_dyn_fs(
        Box::new(OsFileSystem::new(root_path.clone())),
        &mut console,
        Args::from(["check", root_path.as_ref()].as_slice()),
    );

    remove_dir_all(root_path).unwrap();

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "fs_error_dereferenced_symlink",
        fs,
        console,
        result,
    ));
}

fn check_ignored_dereferenced_symlink(test_name: &str, files: &[(&str, &str)], link: &str) {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let root_path = Utf8PathBuf::from_path_buf(temp_dir())
        .unwrap()
        .join(format!("check_{test_name}"));

    let _ = remove_dir_all(&root_path);
    create_dir_all(&root_path).unwrap();
    for (path, content) in files {
        let path = root_path.join(path);
        create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    std::fs::write(root_path.join("file.js"), "statement();\n").unwrap();

    #[cfg(target_family = "unix")]
    {
        symlink(root_path.join("null"), root_path.join(link)).unwrap();
    }

    #[cfg(target_os = "windows")]
    {
        check_windows_symlink!(symlink_file(root_path.join("null"), root_path.join(link)));
    }

    let result = run_cli_with_dyn_fs(
        Box::new(OsFileSystem::new(root_path.clone())),
        &mut console,
        Args::from(["check", "--error-on-warnings", root_path.as_ref()].as_slice()),
    );

    remove_dir_all(root_path).unwrap();

    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        test_name,
        fs,
        console,
        result,
    ));
}

#[test]
fn force_ignored_dereferenced_symlink() {
    check_ignored_dereferenced_symlink(
        "force_ignored_dereferenced_symlink",
        &[(
            "biome.json",
            "{\n\t\"files\": { \"includes\": [\"**\", \"!!broken_symlink\"] }\n}\n",
        )],
        "broken_symlink",
    );
}

#[test]
fn vcs_ignored_dereferenced_symlink() {
    check_ignored_dereferenced_symlink(
        "vcs_ignored_dereferenced_symlink",
        &[
            (
                "biome.json",
                "{\n\t\"vcs\": { \"enabled\": true, \"clientKind\": \"git\", \"useIgnoreFile\": true }\n}\n",
            ),
            (".gitignore", "broken_symlink\n"),
        ],
        "broken_symlink",
    );
}

#[test]
fn nested_config_ignored_dereferenced_symlink() {
    check_ignored_dereferenced_symlink(
        "nested_config_ignored_dereferenced_symlink",
        &[
            ("biome.json", "{}\n"),
            (
                "pkg/biome.json",
                "{\n\t\"root\": false,\n\t\"files\": { \"includes\": [\"**\", \"!!broken_symlink\"] }\n}\n",
            ),
        ],
        "pkg/broken_symlink",
    );
}

#[test]
fn fs_error_infinite_symlink_expansion_to_dirs() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let root_path = Utf8PathBuf::from_path_buf(temp_dir())
        .unwrap()
        .join("check_rome_test_infinite_symlink_expansion_to_dirs");
    let subdir1_path = root_path.join("prefix");
    let subdir2_path = root_path.join("foo").join("bar");

    let _ = remove_dir_all(&root_path);
    create_dir_all(&subdir1_path).unwrap();
    create_dir_all(&subdir2_path).unwrap();

    #[cfg(target_family = "unix")]
    {
        symlink(&subdir2_path, subdir1_path.join("symlink1")).unwrap();
        symlink(subdir1_path, subdir2_path.join("symlink2")).unwrap();
    }

    #[cfg(target_os = "windows")]
    {
        check_windows_symlink!(symlink_dir(&subdir2_path, subdir1_path.join("symlink1")));
        check_windows_symlink!(symlink_dir(subdir1_path, subdir2_path.join("symlink2")));
    }

    let result = run_cli_with_dyn_fs(
        Box::new(OsFileSystem::new(root_path.clone())),
        &mut console,
        Args::from(["check", root_path.as_ref()].as_slice()),
    );

    remove_dir_all(root_path).unwrap();

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "fs_error_infinite_symlink_expansion_to_dirs",
        fs,
        console,
        result,
    ));
}

#[test]
fn fs_error_infinite_symlink_expansion_to_files() {
    let mut console = BufferConsole::default();

    let root_path = Utf8PathBuf::from_path_buf(temp_dir())
        .unwrap()
        .join("check_rome_test_infinite_symlink_expansion_to_files");
    let subdir1_path = root_path.join("prefix");
    let subdir2_path = root_path.join("foo").join("bar");

    let _ = remove_dir_all(&root_path);
    create_dir_all(&subdir1_path).unwrap();
    create_dir_all(&subdir2_path).unwrap();

    let symlink1_path = subdir1_path.join("symlink1");
    let symlink2_path = subdir2_path.join("symlink2");

    #[cfg(target_family = "unix")]
    {
        symlink(&symlink2_path, &symlink1_path).unwrap();
        symlink(&symlink1_path, &symlink2_path).unwrap();
    }

    #[cfg(target_os = "windows")]
    {
        check_windows_symlink!(symlink_dir(&symlink2_path, &symlink1_path));
        check_windows_symlink!(symlink_dir(&symlink1_path, &symlink2_path));
    }

    let result = run_cli_with_dyn_fs(
        Box::new(OsFileSystem::new(root_path.clone())),
        &mut console,
        Args::from(["check", root_path.as_ref()].as_slice()),
    );

    remove_dir_all(root_path).unwrap();

    assert!(result.is_err(), "run_cli returned {result:?}");

    // Don't use a snapshot here, since the diagnostics can be reported in
    // arbitrary order:
    assert!(
        console
            .out_buffer
            .iter()
            .flat_map(|msg| msg.content.0.iter())
            .any(|node| node.content.contains("Deeply nested symlink expansion"))
    );
    assert!(
        console
            .out_buffer
            .iter()
            .flat_map(|msg| msg.content.0.iter())
            .any(|node| node.content.contains(
                &symlink1_path
                    .strip_prefix(subdir1_path.as_path())
                    .unwrap()
                    .to_string()
            ))
    );
    assert!(
        console
            .out_buffer
            .iter()
            .flat_map(|msg| msg.content.0.iter())
            .any(|node| node.content.contains(
                &symlink2_path
                    .strip_prefix(subdir2_path.as_path())
                    .unwrap()
                    .to_string()
            ))
    );
}

#[test]
fn fs_error_read_only() {
    let fs = MemoryFileSystem::new_read_only();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("test.js");
    fs.insert(file_path.into(), *b"content");

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--write", file_path.as_str()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    // Do not store the content of the file in the snapshot
    fs.remove(file_path);

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "fs_error_read_only",
        fs,
        console,
        result,
    ));
}

#[test]
fn fs_error_unknown() {
    let mut fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    fs.insert_error(
        Utf8PathBuf::from("prefix/ci.js"),
        ErrorEntry::UnknownFileType,
    );

    let (fs, result) = run_cli(fs, &mut console, Args::from(["check", "prefix"].as_slice()));

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "fs_error_unknown",
        fs,
        console,
        result,
    ));
}

// Symbolic link ignore pattern test
//
// Verifies, that ignore patterns to symbolic links are allowed.
//
// ├── biome.json
// ├── hidden_nested
// │   └── test
// │       └── symlink_testcase1_2 -> hidden_testcase1
// ├── hidden_testcase1
// │   └── test
// │       └── test.js // ok
// ├── hidden_testcase2
// │   ├── test1.ts // ignored
// │   ├── test2.ts // ignored
// │   └── test.js  // ok
// └── src
//     ├── symlink_testcase1_1 -> hidden_nested
//     ├── symlink_testcase1_3 -> hidden_testcase1/test/test.js
//     └── symlink_testcase2 -> hidden_testcase2
#[test]
fn fs_files_ignore_symlink() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let root_path = Utf8PathBuf::from_path_buf(temp_dir())
        .unwrap()
        .join("check_rome_test_files_ignore_symlink");
    let src_path = root_path.join("src");

    let testcase1_path = root_path.join("hidden_testcase1");
    let testcase1_sub_path = testcase1_path.join("test");
    let testcase1_sub_file_path = testcase1_sub_path.join("test.js");
    let testcase2_path = root_path.join("hidden_testcase2");

    let nested_path = root_path.join("hidden_nested");
    let nested_sub_path = nested_path.join("test");

    let _ = remove_dir_all(&root_path);
    create_dir(&root_path).unwrap();
    create_dir(&src_path).unwrap();
    create_dir_all(testcase1_sub_path.clone()).unwrap();
    create_dir(testcase2_path.clone()).unwrap();
    create_dir_all(nested_sub_path.clone()).unwrap();

    // src/symlink_testcase1_1
    let symlink_testcase1_1_path = src_path.join("symlink_testcase1_1");
    // hidden_nested/test/symlink_testcase1_2
    let symlink_testcase1_2_path = nested_sub_path.join("symlink_testcase1_2");
    // src/symlink_testcase1_3
    let symlink_testcase1_3_path = src_path.join("symlink_testcase1_3");
    // src/symlink_testcase2
    let symlink_testcase2_path = src_path.join("symlink_testcase2");

    #[cfg(target_family = "unix")]
    {
        // src/symlink_testcase1_1 -> hidden_nested
        symlink(nested_path, symlink_testcase1_1_path).unwrap();
        // hidden_nested/test/symlink_testcase1_2 -> hidden_testcase1
        symlink(testcase1_path, symlink_testcase1_2_path).unwrap();
        // src/symlink_testcase1_3 -> hidden_testcase1/test/test.js
        symlink(testcase1_sub_file_path, symlink_testcase1_3_path).unwrap();
        // src/symlink_testcase2 -> hidden_testcase2
        symlink(&testcase2_path, symlink_testcase2_path).unwrap();
    }

    #[cfg(target_os = "windows")]
    {
        check_windows_symlink!(symlink_dir(nested_path, symlink_testcase1_1_path));
        check_windows_symlink!(symlink_dir(testcase1_path, symlink_testcase1_2_path));
        check_windows_symlink!(symlink_dir(
            testcase1_sub_file_path,
            symlink_testcase1_3_path
        ));
        check_windows_symlink!(symlink_dir(&testcase2_path, symlink_testcase2_path));
    }

    let config_path = root_path.join("biome.json");
    let mut config_file = File::create(config_path).unwrap();
    config_file
        .write_all(
            r#"{ "files": { "includes": ["**", "!**/symlink_testcase2/**/*.ts"] } }"#.as_bytes(),
        )
        .unwrap();

    let files: [Utf8PathBuf; 4] = [
        testcase1_sub_path.join("test.js"), // ok
        testcase2_path.join("test.js"),     // ok
        testcase2_path.join("test1.ts"),    // ignored
        testcase2_path.join("test2.ts"),    // ignored
    ];

    for file_path in files {
        let mut file = File::create(file_path).unwrap();
        file.write_all(APPLY_SUGGESTED_BEFORE.as_bytes()).unwrap();
    }

    let result = run_cli_with_dyn_fs(
        Box::new(OsFileSystem::new(root_path.clone())),
        &mut console,
        Args::from(
            [
                "check",
                "--config-path",
                root_path.as_ref(),
                "--write",
                "--unsafe",
                src_path.as_ref(),
            ]
            .as_slice(),
        ),
    );

    assert_eq!(
        read_to_string(testcase1_sub_path.join("test.js")).unwrap(),
        APPLY_SUGGESTED_AFTER
    );
    assert_eq!(
        read_to_string(testcase2_path.join("test.js")).unwrap(),
        APPLY_SUGGESTED_AFTER
    );
    remove_dir_all(root_path).unwrap();

    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "fs_files_ignore_symlink",
        fs,
        console,
        result,
    ));
}

#[test]
fn directory_only_vcs_ignore_does_not_ignore_file_symlink() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let root_path = Utf8PathBuf::from_path_buf(temp_dir())
        .unwrap()
        .join("directory_only_vcs_ignore_does_not_ignore_file_symlink");
    let _ = remove_dir_all(&root_path);
    create_dir(&root_path).unwrap();

    File::create(root_path.join("biome.json"))
        .unwrap()
        .write_all(
            br#"{
                "vcs": {
                    "enabled": true,
                    "clientKind": "git",
                    "useIgnoreFile": true
                }
            }"#,
        )
        .unwrap();
    File::create(root_path.join(".gitignore"))
        .unwrap()
        .write_all(b"alias.js/\nignored.js\n")
        .unwrap();
    let target_path = root_path.join("target.js");
    File::create(&target_path)
        .unwrap()
        .write_all(APPLY_SUGGESTED_BEFORE.as_bytes())
        .unwrap();
    let ignored_target_path = root_path.join("ignored_target.js");
    File::create(&ignored_target_path)
        .unwrap()
        .write_all(APPLY_SUGGESTED_BEFORE.as_bytes())
        .unwrap();
    let alias_path = root_path.join("alias.js");
    let ignored_alias_path = root_path.join("ignored.js");

    #[cfg(target_family = "unix")]
    {
        symlink(&target_path, &alias_path).unwrap();
        symlink(&ignored_target_path, &ignored_alias_path).unwrap();
    }

    #[cfg(target_os = "windows")]
    {
        check_windows_symlink!(symlink_file(&target_path, &alias_path));
        check_windows_symlink!(symlink_file(&ignored_target_path, &ignored_alias_path));
    }

    let result = run_cli_with_dyn_fs(
        Box::new(OsFileSystem::new(root_path.clone())),
        &mut console,
        Args::from(
            [
                "check",
                "--write",
                "--unsafe",
                alias_path.as_str(),
                ignored_alias_path.as_str(),
            ]
            .as_slice(),
        ),
    );

    assert_eq!(read_to_string(&target_path).unwrap(), APPLY_SUGGESTED_AFTER);
    assert_eq!(
        read_to_string(&ignored_target_path).unwrap(),
        APPLY_SUGGESTED_BEFORE
    );
    remove_dir_all(root_path).unwrap();

    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "directory_only_vcs_ignore_does_not_ignore_file_symlink",
        fs,
        console,
        result,
    ));
}

#[test]
fn deduplicates_top_level_symlink_aliases() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let root_path = Utf8PathBuf::from_path_buf(temp_dir())
        .unwrap()
        .join("deduplicates_top_level_symlink_aliases");
    let _ = remove_dir_all(&root_path);
    create_dir(&root_path).unwrap();

    let target_path = root_path.join("target.js");
    File::create(&target_path)
        .unwrap()
        .write_all(APPLY_SUGGESTED_BEFORE.as_bytes())
        .unwrap();
    let first_alias = root_path.join("first");
    let second_alias = root_path.join("second");

    #[cfg(target_family = "unix")]
    {
        symlink(&target_path, &first_alias).unwrap();
        symlink(&target_path, &second_alias).unwrap();
    }

    #[cfg(target_os = "windows")]
    {
        check_windows_symlink!(symlink_file(&target_path, &first_alias));
        check_windows_symlink!(symlink_file(&target_path, &second_alias));
    }

    let result = run_cli_with_dyn_fs(
        Box::new(OsFileSystem::new(root_path.clone())),
        &mut console,
        Args::from(
            [
                "check",
                "--write",
                "--unsafe",
                first_alias.as_ref(),
                second_alias.as_ref(),
            ]
            .as_slice(),
        ),
    );

    assert_eq!(read_to_string(&target_path).unwrap(), APPLY_SUGGESTED_AFTER);
    remove_dir_all(root_path).unwrap();

    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "deduplicates_top_level_symlink_aliases",
        fs,
        console,
        result,
    ));
}

#[test]
fn file_too_large() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("check.js");
    fs.insert(file_path.into(), "statement();\n".repeat(80660).as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", file_path.as_str()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    // Do not store the content of the file in the snapshot
    fs.remove(file_path);

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "file_too_large",
        fs,
        console,
        result,
    ));
}

#[test]
fn file_too_large_config_limit() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    fs.insert(Utf8PathBuf::from("biome.json"), CONFIG_FILE_SIZE_LIMIT);

    let file_path = Utf8Path::new("check.js");
    fs.insert(file_path.into(), "statement1();\nstatement2();");

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", file_path.as_str()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "file_too_large_config_limit",
        fs,
        console,
        result,
    ));
}

#[test]
fn file_too_large_cli_limit() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("check.js");
    fs.insert(file_path.into(), "statement1();\nstatement2();");

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--files-max-size=16", file_path.as_str()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "file_too_large_cli_limit",
        fs,
        console,
        result,
    ));
}

#[test]
fn files_max_size_parse_error() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("check.js");
    fs.insert(file_path.into(), "statement1();\nstatement2();");

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--files-max-size=-1", file_path.as_str()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "files_max_size_parse_error",
        fs,
        console,
        result,
    ));
}

#[test]
fn max_diagnostics_default() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    // Creates 40 diagnostics.
    for i in 0..40 {
        let file_path = Utf8PathBuf::from(format!("src/file_{i}.js"));
        fs.insert(file_path, LINT_ERROR.as_bytes());
    }

    let (_, result) = run_cli(fs, &mut console, Args::from(["check", "src"].as_slice()));

    assert!(result.is_err(), "run_cli returned {result:?}");

    let mut diagnostic_count = 0;
    let mut filtered_messages = Vec::new();

    for msg in console.out_buffer {
        let MarkupBuf(nodes) = &msg.content;
        let is_diagnostic = nodes.iter().any(|node| {
            node.content.contains("useWhile")
                || node.content.contains("useBlockStatements")
                || node.content.contains("noConstantCondition")
                || node.content.contains("format")
                || node.content.contains("lint")
                || node.content.contains("check")
        });

        if is_diagnostic {
            diagnostic_count += 1;
        } else {
            filtered_messages.push(msg);
        }
    }

    console.out_buffer = filtered_messages;

    assert_eq!(diagnostic_count, 20);
}

#[test]
fn max_diagnostics() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    for i in 0..20 {
        let file_path = Utf8PathBuf::from(format!("src/file_{i}.js"));
        fs.insert(file_path, LINT_ERROR.as_bytes());
    }

    let (_, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "check",
                "--max-diagnostics",
                "10",
                Utf8Path::new("src").as_str(),
            ]
            .as_slice(),
        ),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");
    let mut diagnostic_count = 0;
    let mut filtered_messages = Vec::new();

    for msg in console.out_buffer {
        let MarkupBuf(nodes) = &msg.content;
        let is_diagnostic = nodes.iter().any(|node| {
            node.content.contains("useWhile")
                || node.content.contains("useBlockStatements")
                || node.content.contains("noConstantCondition")
                || node.content.contains("format")
                || node.content.contains("lint")
                || node.content.contains("check")
                || node.content.contains("Some errors were emitted while")
        });

        if is_diagnostic {
            diagnostic_count += 1;
        } else {
            filtered_messages.push(msg);
        }
    }

    console.out_buffer = filtered_messages;

    assert_eq!(diagnostic_count, 10);
}

#[test]
fn no_supported_file_found() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let (fs, result) = run_cli(fs, &mut console, Args::from(["check", "."].as_slice()));

    eprintln!("{:?}", console.out_buffer);

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "no_supported_file_found",
        fs,
        console,
        result,
    ));
}
#[test]
fn print_verbose() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("check.js");
    fs.insert(file_path.into(), LINT_ERROR.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--verbose", file_path.as_str()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "print_verbose",
        fs,
        console,
        result,
    ));
}

#[test]
fn print_verbose_write() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("check.js");
    fs.insert(file_path.into(), LINT_ERROR.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--verbose", "--write", file_path.as_str()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "print_verbose_write",
        fs,
        console,
        result,
    ));
}

#[test]
fn unsupported_file() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("check.txt");
    fs.insert(file_path.into(), LINT_ERROR.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", file_path.as_str()].as_slice()),
    );
    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "unsupported_file",
        fs,
        console,
        result,
    ));
}

#[test]
fn unsupported_file_verbose() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("check.txt");
    fs.insert(file_path.into(), LINT_ERROR.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--verbose", file_path.as_str()].as_slice()),
    );
    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "unsupported_file_verbose",
        fs,
        console,
        result,
    ));
}

#[test]
fn suppression_syntax_error() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("check.js");
    fs.insert(file_path.into(), *b"// biome-ignore(:\n");

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", file_path.as_str()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "suppression_syntax_error",
        fs,
        console,
        result,
    ));
}

#[test]
fn config_recommended_group() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("biome.json");
    fs.insert(file_path.into(), CONFIG_RECOMMENDED_GROUP.as_bytes());

    let file_path = Utf8Path::new("check.js");
    fs.insert(file_path.into(), NEW_SYMBOL.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", file_path.as_str()].as_slice()),
    );
    assert!(result.is_err(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "config_recommended_group",
        fs,
        console,
        result,
    ));
}

#[test]
fn nursery_unstable() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("check.js");
    fs.insert(file_path.into(), NURSERY_UNSTABLE.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", file_path.as_str()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "nursery_unstable",
        fs,
        console,
        result,
    ));
}

#[test]
fn applies_organize_imports() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let config = r#"{ "linter": { "enabled": false }, "assist": { "enabled": true } }"#;
    let file_path = Utf8Path::new("biome.json");
    fs.insert(file_path.into(), config.as_bytes());

    let file_path = Utf8Path::new("check.js");
    let content = r#"import * as something from "../something";
import { lorem, foom, bar } from "foo";
"#;
    let expected = r#"import { bar, foom, lorem } from "foo";
import * as something from "../something";
"#;
    fs.insert(file_path.into(), content.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--write", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_file_contents(&fs, file_path, expected);

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "applies_organize_imports",
        fs,
        console,
        result,
    ));
}

#[test]
fn applies_organize_imports_bug_4552() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let config = r#"{
        "assist": {
            "enabled": true,
            "includes": ["**", "!index.ts"]
        },
        "linter": {
            "enabled": true,
            "rules": {
                "preset": "recommended",
                "correctness": { "noUnusedImports": "off" }
            }
        }
    }"#;
    let file_path = Utf8Path::new("biome.json");
    fs.insert(file_path.into(), config.as_bytes());

    let file_path = Utf8Path::new("index.ts");
    let content = r#"import { secondFunction, firstFunction } from "./import";
"#;
    fs.insert(file_path.into(), content.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "applies_organize_imports_bug_4552",
        fs,
        console,
        result,
    ));
}

#[test]
fn shows_organize_imports_diff_on_check_when_enforced() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("check.js");
    let content = r#"import { lorem, foom, bar } from "foo";
import * as something from "../something";
"#;
    fs.insert(file_path.into(), content.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", file_path.as_str()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_file_contents(&fs, file_path, content);

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "shows_organize_imports_diff_on_check_when_enforced",
        fs,
        console,
        result,
    ));
}

#[test]
fn should_organize_imports_diff_on_check() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("check.js");
    let content = r#"import { lorem, foom, bar } from "foo";
import * as something from "../something";
"#;
    let expected = r#"import { bar, foom, lorem } from "foo";
import * as something from "../something";
"#;
    fs.insert(file_path.into(), content.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "check",
                "--linter-enabled=false",
                "--write",
                file_path.as_str(),
            ]
            .as_slice(),
        ),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_file_contents(&fs, file_path, expected);

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "should_organize_imports_diff_on_check",
        fs,
        console,
        result,
    ));
}

#[test]
fn dont_applies_organize_imports_for_ignored_file() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let rome_json = r#"{ "assist": { "enabled": true, "includes": ["**", "!check.js"] }, "linter": { "enabled": false } }"#;

    let config_path = Utf8Path::new("biome.json");
    fs.insert(config_path.into(), rome_json.as_bytes());

    let file_path = Utf8Path::new("check.js");
    let content = r#"import { lorem, foom, bar } from "foo";
import * as something from "../something";
"#;
    fs.insert(file_path.into(), content.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--write", "--unsafe", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_file_contents(&fs, file_path, content);

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "dont_applies_organize_imports_for_ignored_file",
        fs,
        console,
        result,
    ));
}

#[test]
fn applies_organize_imports_from_cli() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("check.js");
    let content = r#"import * as something from "../something";
import { lorem, foom, bar } from "foo";
"#;

    fs.insert(file_path.into(), content.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "check",
                "--write",
                "--formatter-enabled=false",
                "--linter-enabled=false",
                "--assist-enabled=true",
                file_path.as_str(),
            ]
            .as_slice(),
        ),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "applies_organize_imports_from_cli",
        fs,
        console,
        result,
    ));
}

#[test]
fn ignore_configured_globals() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let rome_json = r#"{
        "javascript": {
            "globals": ["foo", "bar"]
        }
    }"#;

    // style/useSingleVarDeclarator
    let code = r#"foo.call(); bar.call();"#;

    let file_path = Utf8Path::new("fix.js");
    fs.insert(file_path.into(), code.as_bytes());

    let config_path = Utf8Path::new("biome.json");
    fs.insert(config_path.into(), rome_json.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", file_path.as_str()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "ignore_configured_globals",
        fs,
        console,
        result,
    ));
}

#[test]
fn check_stdin_write_successfully() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    console
        .in_buffer
        .push("import {a as a} from 'mod'; function f() {return{a}} class Foo {}".to_string());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--write", "--stdin-file-path", "mock.js"].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    let message = console
        .out_buffer
        .first()
        .expect("Console should have written a message");

    let content = markup_to_string(markup! {
        {message.content}
    });

    assert_eq!(
        content,
        "import { a } from \"mod\";\nfunction f() {\n\treturn { a };\n}\nclass Foo {}\n"
    );

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "check_stdin_write_successfully",
        fs,
        console,
        result,
    ));
}

#[test]
fn check_stdin_applies_the_config_based_on_path() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    fs.insert(
        "biome.json".into(),
        r#"{
  "$schema": "./node_modules/@biomejs/biome/configuration_schema.json",
  "linter": {
    "enabled": true,
    "rules": {
      "preset": "recommended"
    }
  },
  "formatter": {
    "indentStyle": "space"
  },
  "javascript": {
    "formatter": {
      "quoteStyle": "single",
      "semicolons": "asNeeded",
      "arrowParentheses": "always",
      "trailingCommas": "es5"
    }
  },
  "overrides": [
    {
      "includes": ["apps/test/**"],
      "javascript": {
        "formatter": {
          "lineWidth": 100
        }
      }
    }
  ]
}
"#
        .as_bytes(),
    );

    console.in_buffer.push(
        r#"const _t = [
  colors.l3BackgroundTertiary,
  colors.l3BackgroundPositive,
  colors.l3BackgroundTertiary,
]
"#
        .to_string(),
    );

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "check",
                "--write",
                "--stdin-file-path",
                "apps/test/index.tsx",
            ]
            .as_slice(),
        ),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    let message = console
        .out_buffer
        .first()
        .expect("Console should have written a message");

    let content = markup_to_string(markup! {
        {message.content}
    });

    assert_eq!(
        content,
        "const _t = [colors.l3BackgroundTertiary, colors.l3BackgroundPositive, colors.l3BackgroundTertiary]\n"
    );

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "check_stdin_applies_the_config_based_on_path",
        fs,
        console,
        result,
    ));
}

#[test]
fn check_stdin_write_unsafe_successfully() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    console.in_buffer.push(
        "import zod from 'zod'; import _ from 'lodash'; function f() {var x = 1; return{x}} class Foo {}"
            .to_string(),
    );

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "check",
                "--linter-enabled=false",
                "--assist-enabled=true",
                "--write",
                "--unsafe",
                "--stdin-file-path",
                "mock.js",
            ]
            .as_slice(),
        ),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    let message = console
        .out_buffer
        .first()
        .expect("Console should have written a message");

    let content = markup_to_string(markup! {
        {message.content}
    });

    assert_eq!(
        content,
        "import _ from \"lodash\";\nimport zod from \"zod\";\nfunction f() {\n\tvar x = 1;\n\treturn { x };\n}\nclass Foo {}\n"
    );

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "check_stdin_write_unsafe_successfully",
        fs,
        console,
        result,
    ));
}

#[test]
fn check_stdin_write_unsafe_only_organize_imports() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    console.in_buffer.push(
        "import zod from 'zod'; import _ from 'lodash'; function f() {return{}} class Foo {}"
            .to_string(),
    );

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "check",
                "--assist-enabled=true",
                "--linter-enabled=false",
                "--formatter-enabled=false",
                "--write",
                "--unsafe",
                "--stdin-file-path",
                "mock.js",
            ]
            .as_slice(),
        ),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "check_stdin_write_unsafe_only_organize_imports",
        fs,
        console,
        result,
    ));
}

#[test]
fn check_stdin_returns_text_if_content_is_not_changed() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    console.in_buffer.push("console.log(\"\");\n".to_string());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "check",
                "--assist-enabled=true",
                "--write",
                "--unsafe",
                "--stdin-file-path",
                "mock.js",
            ]
            .as_slice(),
        ),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    let message = console
        .out_buffer
        .first()
        .expect("Console should have written a message");

    let content = markup_to_string(markup! {
        {message.content}
    });

    assert_eq!(content, "console.log(\"\");\n");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "check_stdin_returns_text_if_content_is_not_changed",
        fs,
        console,
        result,
    ));
}

#[test]
fn check_stdin_returns_content_when_not_write() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    console.in_buffer.push("let b = 2;".to_string());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "check",
                "--assist-enabled=true",
                "--stdin-file-path",
                "mock.js",
            ]
            .as_slice(),
        ),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    let message = console
        .out_buffer
        .first()
        .expect("Console should have written a message");

    let content = markup_to_string(markup! {
        {message.content}
    });

    assert_eq!(content, "let b = 2;");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "check_stdin_returns_content_when_not_write",
        fs,
        console,
        result,
    ));
}

#[test]
fn check_stdin_ignores_unknown_file_path() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    console
        .in_buffer
        .push("function f() {var x=1; return{x}} class Foo {}".to_string());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "lint",
                "--write",
                "--unsafe",
                "--stdin-file-path",
                "mock.cc",
                "--files-ignore-unknown",
                "true",
            ]
            .as_slice(),
        ),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    let message = console
        .out_buffer
        .first()
        .expect("Console should have written a message");

    let content = markup_to_string(markup! {
        {message.content}
    });

    assert_eq!(content, "function f() {var x=1; return{x}} class Foo {}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "check_stdin_ignores_unknown_file_path",
        fs,
        console,
        result,
    ));
}

#[test]
fn should_apply_correct_file_source() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("file.ts");
    fs.insert(
        file_path.into(),
        "type A = { a: string }; type B = Partial<A>".as_bytes(),
    );

    let config_path = Utf8Path::new("biome.json");
    fs.insert(
        config_path.into(),
        r#"{
    	"linter": {
    		"rules": {
    			"preset": "recommended",
    			"correctness": {
    				"noUndeclaredVariables": "error"
    			}
    		}
    	}
    }"#
        .as_bytes(),
    );

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", file_path.as_str()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    let mut buffer = String::new();
    fs.open(file_path)
        .unwrap()
        .read_to_string(&mut buffer)
        .unwrap();

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "should_apply_correct_file_source",
        fs,
        console,
        result,
    ));
}

#[test]
fn should_not_enable_all_recommended_rules() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let configuration = r#"	{
		"assist": {
		"enabled": false
	},
		"linter": {
		"enabled": true,
		"rules": {
			"recommended": false,
			"a11y": {},
			"complexity": {},
			"correctness": {},
			"performance": {},
			"security": {},
			"style": {},
			"suspicious": {}
		}
	}
	}"#;

    let configuration_path = Utf8Path::new("biome.json");
    fs.insert(configuration_path.into(), configuration.as_bytes());

    let file_path = Utf8Path::new("fix.js");
    fs.insert(
        file_path.into(),
        r#"
    		LOOP: for (const x of xs) {
    		    if (x > 0) {
    		        break;
    		    }
    		    f(x);
    		}
		"#,
    );

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", file_path.as_str()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "should_not_enable_all_recommended_rules",
        fs,
        console,
        result,
    ));
}

#[test]
fn should_not_disable_recommended_rules_for_a_group() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let configuration = r#"	{
  "assist": {
    "enabled": false
  },
  "linter": {
    "enabled": true,
    "rules": {
      "preset": "recommended",
      "complexity": {
        "noUselessSwitchCase": "off"
      }
    }
  }
}"#;

    let configuration_path = Utf8Path::new("biome.json");
    fs.insert(configuration_path.into(), configuration.as_bytes());

    let file_path = Utf8Path::new("fix.js");
    fs.insert(
        file_path.into(),
        r#"const array = ["split", "the text", "into words"];
// next line should error because of the recommended rule
array.map((sentence) => sentence.split(" ")).flat();
		"#,
    );

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", file_path.as_str()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "should_not_disable_recommended_rules_for_a_group",
        fs,
        console,
        result,
    ));
}

#[test]
fn apply_bogus_argument() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("fix.js");
    fs.insert(
        file_path.into(),
        "function _13_1_3_fun(arguments) { }".as_bytes(),
    );

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", file_path.as_str(), "--write", "--unsafe"].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "apply_bogus_argument",
        fs,
        console,
        result,
    ));
}

#[test]
fn ignores_unknown_file() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path1 = Utf8Path::new("test.txt");
    fs.insert(file_path1.into(), *b"content");

    let file_path2 = Utf8Path::new("test.js");
    fs.insert(file_path2.into(), *b"console.log('bar');\n");

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "check",
                file_path1.as_str(),
                file_path2.as_str(),
                "--files-ignore-unknown=true",
            ]
            .as_slice(),
        ),
    );

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "ignores_unknown_file",
        fs,
        console,
        result,
    ));
}

#[test]
fn check_json_files() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path1 = Utf8Path::new("test.json");
    fs.insert(
        file_path1.into(),
        r#"{ "foo": true, "foo": true }"#.as_bytes(),
    );

    let configuration = Utf8Path::new("biome.json");
    fs.insert(
        configuration.into(),
        r#"{
	"linter": {
		"rules": {
			"suspicious": {
				"noDuplicateObjectKeys": "error"
			}
		}
	}
	 }"#
        .as_bytes(),
    );

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", file_path1.as_str()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "check_json_files",
        fs,
        console,
        result,
    ));
}

#[test]
fn doesnt_error_if_no_files_were_processed() {
    let mut console = BufferConsole::default();
    let fs = MemoryFileSystem::default();

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--no-errors-on-unmatched", "file.js"].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "doesnt_error_if_no_files_were_processed",
        fs,
        console,
        result,
    ));
}

#[test]
fn should_pass_if_there_are_only_warnings() {
    let mut console = BufferConsole::default();
    let fs = MemoryFileSystem::default();

    let file_path = Utf8Path::new("biome.json");
    fs.insert(
        file_path.into(),
        r#"
{
  "linter": {
    "rules": {
        "preset": "recommended",
        "suspicious": {
            "noClassAssign": "warn"
        }
    }
  }
}
        "#
        .as_bytes(),
    );

    let file_path = Utf8Path::new("file.js");
    fs.insert(
        file_path.into(),
        r#"class A {};
A = 0;
"#
        .as_bytes(),
    );

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--write", "--unsafe", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "should_pass_if_there_are_only_warnings",
        fs,
        console,
        result,
    ));
}

#[test]
fn does_error_with_only_warnings() {
    let mut console = BufferConsole::default();
    let fs = MemoryFileSystem::default();

    let file_path = Utf8Path::new("biome.json");
    fs.insert(
        file_path.into(),
        r#"
{
  "linter": {
    "rules": {
        "preset": "recommended",
        "suspicious": {
            "noClassAssign": "warn"
        }
    }
  }
}
        "#
        .as_bytes(),
    );

    let file_path = Utf8Path::new("file.js");
    fs.insert(
        file_path.into(),
        r#"class A {};
A = 0;
"#
        .as_bytes(),
    );

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "check",
                "--write",
                "--unsafe",
                "--error-on-warnings",
                file_path.as_str(),
            ]
            .as_slice(),
        ),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "does_error_with_only_warnings",
        fs,
        console,
        result,
    ));
}

#[test]
fn use_literal_keys_should_emit_correct_ast_issue_266() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("fix.js");
    fs.insert(
        file_path.into(),
        r#"
	value['optimizelyService'] = optimizelyService;
		"#,
    );

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--write", "--unsafe", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "use_literal_keys_should_emit_correct_ast_issue_266",
        fs,
        console,
        result,
    ));
}

#[test]
fn should_show_formatter_diagnostics_for_files_ignored_by_linter() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("build/file.js");
    fs.insert(
        file_path.into(),
        r#"
	value['optimizelyService'] = optimizelyService;
		"#,
    );

    let biome_json = Utf8Path::new("biome.json");
    fs.insert(
        biome_json.into(),
        r#"{
            "$schema": "https://biomejs.dev/schemas/1.6.1/schema.json",
            "assist": {
                "enabled": true
            },
            "linter": {
                "enabled": true,
                "includes": ["**", "!build/**"],
                "rules": {
                    "preset": "recommended"
                }
            }
        }"#,
    );

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", file_path.as_str()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "should_show_formatter_diagnostics_for_files_ignored_by_linter",
        fs,
        console,
        result,
    ));
}

#[test]
fn print_json() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("fix.js");
    fs.insert(file_path.into(), APPLY_SUGGESTED_BEFORE.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "check",
                "--write",
                "--unsafe",
                "--reporter=json",
                file_path.as_str(),
            ]
            .as_slice(),
        ),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "print_json",
        fs,
        console,
        result,
    ));
}

#[test]
fn print_json_pretty() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("fix.js");
    fs.insert(file_path.into(), APPLY_SUGGESTED_BEFORE.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "check",
                "--write",
                "--unsafe",
                "--reporter=json-pretty",
                file_path.as_str(),
            ]
            .as_slice(),
        ),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "print_json_pretty",
        fs,
        console,
        result,
    ));
}

#[test]
fn lint_error_without_file_paths() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("check.js");
    fs.insert(file_path.into(), LINT_ERROR.as_bytes());

    let (fs, result) = run_cli(fs, &mut console, Args::from(["check", ""].as_slice()));

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "lint_error_without_file_paths",
        fs,
        console,
        result,
    ));
}

#[test]
fn fix_ok() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();
    let file_path = Utf8Path::new("fix.js");
    fs.insert(file_path.into(), FIX_BEFORE.as_bytes());
    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--fix", file_path.as_str()].as_slice()),
    );
    assert!(result.is_ok(), "run_cli returned {result:?}");

    let mut buffer = String::new();
    fs.open(file_path)
        .unwrap()
        .read_to_string(&mut buffer)
        .unwrap();
    assert_eq!(buffer, FIX_AFTER);
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "fix_ok",
        fs,
        console,
        result,
    ));
}

#[test]
fn fix_unsafe_ok() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();
    let file_path = Utf8Path::new("fix.js");
    fs.insert(file_path.into(), FIX_BEFORE.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--fix", "--unsafe", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    let mut buffer = String::new();
    fs.open(file_path)
        .unwrap()
        .read_to_string(&mut buffer)
        .unwrap();

    assert_eq!(buffer, FIX_AFTER);
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "fix_unsafe_ok",
        fs,
        console,
        result,
    ));
}

#[test]
fn fix_noop() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("fix.js");
    fs.insert(file_path.into(), FIX_AFTER.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--fix", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "fix_noop",
        fs,
        console,
        result,
    ));
}

#[test]
fn fix_suggested_error() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();
    let file_path = Utf8Path::new("fix.js");
    fs.insert(file_path.into(), APPLY_SUGGESTED_BEFORE.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--fix", "--write", file_path.as_str()].as_slice()),
    );
    assert!(result.is_err(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "fix_suggested_error",
        fs,
        console,
        result,
    ));
}

#[test]
fn fix_unsafe_with_error() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    // last line doesn't have code fix
    let source = "let a = 4;
debugger;
console.log(a);
function _f() { arguments; }
";

    let expected = "const a = 4;
console.log(a);
function _f() {\n\targuments;\n}
";

    let test1 = Utf8Path::new("test1.js");
    fs.insert(test1.into(), source.as_bytes());
    let test2 = Utf8Path::new("test2.js");
    fs.insert(test2.into(), source.as_bytes());
    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--fix", "--unsafe", test1.as_str(), test2.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_file_contents(&fs, test1, expected);
    assert_file_contents(&fs, test2, expected);

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "fix_unsafe_with_error",
        fs,
        console,
        result,
    ));
}

#[test]
fn write_ok() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();
    let file_path = Utf8Path::new("fix.js");
    fs.insert(file_path.into(), FIX_BEFORE.as_bytes());
    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--write", file_path.as_str()].as_slice()),
    );
    assert!(result.is_ok(), "run_cli returned {result:?}");

    let mut buffer = String::new();
    fs.open(file_path)
        .unwrap()
        .read_to_string(&mut buffer)
        .unwrap();
    assert_eq!(buffer, FIX_AFTER);
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "write_ok",
        fs,
        console,
        result,
    ));
}

#[test]
fn write_unsafe_ok() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();
    let file_path = Utf8Path::new("fix.js");
    fs.insert(file_path.into(), FIX_BEFORE.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--write", "--unsafe", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    let mut buffer = String::new();
    fs.open(file_path)
        .unwrap()
        .read_to_string(&mut buffer)
        .unwrap();

    assert_eq!(buffer, FIX_AFTER);
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "write_unsafe_ok",
        fs,
        console,
        result,
    ));
}

#[test]
fn write_noop() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("fix.js");
    fs.insert(file_path.into(), FIX_AFTER.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--write", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "write_noop",
        fs,
        console,
        result,
    ));
}

#[test]
fn write_suggested_error() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();
    let file_path = Utf8Path::new("fix.js");
    fs.insert(file_path.into(), APPLY_SUGGESTED_BEFORE.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--write", "--write", file_path.as_str()].as_slice()),
    );
    assert!(result.is_err(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "write_suggested_error",
        fs,
        console,
        result,
    ));
}

#[test]
fn write_unsafe_with_error() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    // last line doesn't have code fix
    let source = "let a = 4;
debugger;
console.log(a);
function _f() { arguments; }
";

    let expected = "const a = 4;
console.log(a);
function _f() {\n\targuments;\n}
";

    let test1 = Utf8Path::new("test1.js");
    fs.insert(test1.into(), source.as_bytes());
    let test2 = Utf8Path::new("test2.js");
    fs.insert(test2.into(), source.as_bytes());
    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "check",
                "--write",
                "--unsafe",
                test1.as_str(),
                test2.as_str(),
            ]
            .as_slice(),
        ),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_file_contents(&fs, test1, expected);
    assert_file_contents(&fs, test2, expected);

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "write_unsafe_with_error",
        fs,
        console,
        result,
    ));
}

#[test]
fn should_error_if_unstaged_files_only_with_staged_flag() {
    let mut console = BufferConsole::default();
    let fs = MemoryFileSystem::default();
    // Unstaged
    fs.insert(
        Utf8Path::new("file1.js").into(),
        r#"console.log('file1');"#.as_bytes(),
    );
    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--staged"].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "should_error_if_unstaged_files_only_with_staged_flag",
        fs,
        console,
        result,
    ));
}

#[test]
fn should_error_if_unchanged_files_only_with_changed_flag() {
    let mut console = BufferConsole::default();
    let fs = MemoryFileSystem::default();
    // Unchanged
    fs.insert(
        Utf8Path::new("file1.js").into(),
        r#"console.log('file1');"#.as_bytes(),
    );
    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--changed", "--since=main"].as_slice()),
    );
    assert!(result.is_err(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "should_error_if_unchanged_files_only_with_changed_flag",
        fs,
        console,
        result,
    ));
}

#[test]
fn html_enabled_by_arg_check() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("file.html");
    fs.insert(file_path.into(), "<!DOCTYPE HTML>");

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "check",
                "--html-formatter-enabled=true",
                "--write",
                file_path.as_str(),
            ]
            .as_slice(),
        ),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_file_contents(&fs, file_path, "<!doctype html>\n");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "html_enabled_by_arg_check",
        fs,
        console,
        result,
    ));
}

#[test]
fn check_skip_parse_errors() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let valid = Utf8Path::new("valid.js");
    let invalid = Utf8Path::new("invalid.js");

    fs.insert(valid.into(), LINT_ERROR.as_bytes());
    fs.insert(invalid.into(), PARSE_ERROR.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "check",
                "--skip-parse-errors",
                valid.as_str(),
                invalid.as_str(),
            ]
            .as_slice(),
        ),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "check_skip_parse_errors",
        fs,
        console,
        result,
    ));
}

#[test]
fn check_plugin_suppressions() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    fs.insert(
        Utf8PathBuf::from("biome.json"),
        br#"{
    "plugins": ["noManualZIndex.grit"],
    "formatter": {
        "indentStyle": "space",
        "indentWidth": 4
    }
}
"#,
    );

    fs.insert(
        Utf8PathBuf::from("noManualZIndex.grit"),
        br#"language css

`z-index: $zIndexValue;` where {
    not $zIndexValue <: r"^var\(--dt-z-index-\S+\)$",
    register_diagnostic(span=$zIndexValue, message="company/plugin/noManualZIndex :: z-index values should be set using the design library.", severity="error")
}
"#,
    );

    let file_path = "style.css";
    fs.insert(
        file_path.into(),
        br#".report-this-error {
    z-index: 1;
}

.dont-report-this-error-please {
    /* biome-ignore lint/plugin/noManualZIndex: Should not report */
    z-index: 2;
}
"#,
    );

    let (fs, result) = run_cli_with_server_workspace(
        fs,
        &mut console,
        Args::from(["check", file_path].as_slice()),
    );

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "check_plugin_suppressions",
        fs,
        console,
        result,
    ));
}

#[test]
fn check_json_plugin() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    fs.insert(
        Utf8PathBuf::from("biome.json"),
        br#"{
    "plugins": ["noTestName.grit"],
    "formatter": {
        "enabled": false
    }
}"#,
    );

    fs.insert(
        Utf8PathBuf::from("noTestName.grit"),
        br#"language json

`"test"` as $val where {
    register_diagnostic(span = $val, message = "Avoid using 'test' as package name.", severity = "error")
}
"#,
    );

    let file_path = "package.json";
    fs.insert(
        file_path.into(),
        br#"{
    "name": "test",
    "version": "1.0.0"
}"#,
    );

    let (fs, result) = run_cli_with_server_workspace(
        fs,
        &mut console,
        Args::from(["check", file_path].as_slice()),
    );

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "check_json_plugin",
        fs,
        console,
        result,
    ));
}

#[test]
fn check_plugin_from_package_manifest() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    fs.insert(
        Utf8PathBuf::from("biome.json"),
        br#"{
    "plugins": ["@scope/biome-plugin/noAssign"],
    "formatter": { "enabled": false }
}"#,
    );
    fs.insert(
        Utf8PathBuf::from("node_modules/@scope/biome-plugin/package.json"),
        br#"{
    "name": "@scope/biome-plugin",
    "exports": "./index.js"
}"#,
    );
    fs.insert(
        Utf8PathBuf::from("node_modules/@scope/biome-plugin/biome-manifest.json"),
        br#"{
    "version": 1,
    "plugins": {
        "rules": [{ "noAssign": "rules/noAssign.grit" }],
        "presets": { "recommended": ["noAssign"] }
    }
}"#,
    );
    fs.insert(
        Utf8PathBuf::from("node_modules/@scope/biome-plugin/rules/noAssign.grit"),
        br#"`Object.assign($args)` where {
    register_diagnostic(
        span = $args,
        message = "Prefer object spread instead of `Object.assign()`"
    )
}"#,
    );
    let file_path = "file.js";
    fs.insert(file_path.into(), b"Object.assign({});");

    let (fs, result) = run_cli_with_server_workspace(
        fs,
        &mut console,
        Args::from(["check", file_path].as_slice()),
    );

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "check_plugin_from_package_manifest",
        fs,
        console,
        result,
    ));
}

#[test]
fn check_js_plugin_with_native_field_names() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    fs.insert(
        Utf8PathBuf::from("biome.json"),
        br#"{
    "plugins": ["noConditionalAlternate.grit"],
    "formatter": {
        "enabled": false
    }
}"#,
    );

    fs.insert(
        Utf8PathBuf::from("noConditionalAlternate.grit"),
        br#"language js

JsConditionalExpression(consequent = $cons, alternate = $alt) where {
    register_diagnostic(span = $alt, message = "Avoid the alternate branch.", severity = "error")
}
"#,
    );

    let file_path = "file.js";
    fs.insert(file_path.into(), br#"condition ? consequent : alternate;"#);

    let (fs, result) = run_cli_with_server_workspace(
        fs,
        &mut console,
        Args::from(["check", file_path].as_slice()),
    );

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "check_js_plugin_with_native_field_names",
        fs,
        console,
        result,
    ));
}

#[test]
fn check_plugin_diagnostic_offset_in_vue_file() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    fs.insert(
        Utf8PathBuf::from("biome.json"),
        br#"{
    "overrides": [
        {
            "includes": ["**/*.vue"],
            "plugins": ["noFoo.grit"]
        }
    ]
}
"#,
    );

    fs.insert(
        Utf8PathBuf::from("noFoo.grit"),
        br#"language js;

JsIdentifierBinding() as $name where {
    $name <: r"^foo$",
    register_diagnostic(
        span = $name,
        message = "Avoid using 'foo' as a variable name.",
        severity = "error"
    )
}
"#,
    );

    // The template is intentionally multi-line so that if the diagnostic offset
    // is not applied, the reported span would point into the template instead of
    // the script section.
    let file_path = "file.vue";
    fs.insert(
        file_path.into(),
        br#"<template>
<p>line 1</p>
<p>line 2</p>
<p>line 3</p>
<p>line 4</p>
<p>line 5</p>
<p>line 6</p>
<p>line 7</p>
<p>line 8</p>
<p>line 9</p>
<p>line 10</p>
</template>

<script setup lang="ts">
const foo = 'bad'
</script>
"#,
    );

    let (fs, result) =
        run_cli_with_server_workspace(fs, &mut console, Args::from(["lint", file_path].as_slice()));

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "check_plugin_diagnostic_offset_in_vue_file",
        fs,
        console,
        result,
    ));
}

#[test]
fn check_plugin_apply_rewrite() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    fs.insert(
        Utf8PathBuf::from("biome.json"),
        br#"{
    "plugins": ["useConsoleInfo.grit"],
    "formatter": { "enabled": false }
}
"#,
    );

    fs.insert(
        Utf8PathBuf::from("useConsoleInfo.grit"),
        br#"language js

`console.log($msg)` as $call where {
    register_diagnostic(span = $call, message = "Use console.info instead of console.log.", severity = "warn"),
    $call => `console.info($msg)`
}
"#,
    );

    let file_path = Utf8Path::new("input.js");
    fs.insert(file_path.into(), b"console.log(\"hello\");\n");

    let (fs, result) = run_cli_with_server_workspace(
        fs,
        &mut console,
        Args::from(["check", "--write", "--unsafe", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_file_contents(&fs, file_path, "console.info(\"hello\");\n");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "check_plugin_apply_rewrite",
        fs,
        console,
        result,
    ));
}

#[test]
fn check_plugin_rewrite_no_write() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    fs.insert(
        Utf8PathBuf::from("biome.json"),
        br#"{
    "plugins": ["useConsoleInfo.grit"],
    "formatter": { "enabled": false }
}
"#,
    );

    fs.insert(
        Utf8PathBuf::from("useConsoleInfo.grit"),
        br#"language js

`console.log($msg)` as $call where {
    register_diagnostic(span = $call, message = "Use console.info instead of console.log.", severity = "warn"),
    $call => `console.info($msg)`
}
"#,
    );

    let file_path = Utf8Path::new("input.js");
    fs.insert(file_path.into(), b"console.log(\"hello\");\n");

    let (fs, result) = run_cli_with_server_workspace(
        fs,
        &mut console,
        Args::from(["check", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_file_contents(&fs, file_path, "console.log(\"hello\");\n");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "check_plugin_rewrite_no_write",
        fs,
        console,
        result,
    ));
}

#[test]
fn check_plugin_rewrite_write_without_unsafe() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    fs.insert(
        Utf8PathBuf::from("biome.json"),
        br#"{
    "plugins": ["useConsoleInfo.grit"],
    "formatter": { "enabled": false }
}
"#,
    );

    fs.insert(
        Utf8PathBuf::from("useConsoleInfo.grit"),
        br#"language js

`console.log($msg)` as $call where {
    register_diagnostic(span = $call, message = "Use console.info instead of console.log.", severity = "warn"),
    $call => `console.info($msg)`
}
"#,
    );

    let file_path = Utf8Path::new("file.js");
    fs.insert(file_path.into(), b"console.log(\"hello\");\n");

    let (fs, result) = run_cli_with_server_workspace(
        fs,
        &mut console,
        Args::from(["check", "--write", file_path.as_str()].as_slice()),
    );

    // --write without --unsafe should NOT apply unsafe fixes
    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_file_contents(&fs, file_path, "console.log(\"hello\");\n");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "check_plugin_rewrite_write_without_unsafe",
        fs,
        console,
        result,
    ));
}

#[test]
fn check_plugin_multiple_rewrites() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    fs.insert(
        Utf8PathBuf::from("biome.json"),
        br#"{
    "plugins": ["useLoggerInfo.grit"],
    "formatter": { "enabled": false }
}
"#,
    );

    fs.insert(
        Utf8PathBuf::from("useLoggerInfo.grit"),
        br#"language js

`console.log($msg)` as $call where {
    register_diagnostic(span = $call, message = "Use logger.info instead of console.log.", severity = "warn"),
    $call => `logger.info($msg)`
}
"#,
    );

    let file_path = Utf8Path::new("input.js");
    fs.insert(
        file_path.into(),
        b"console.log(\"hello\");\nconsole.log(\"world\");\nconsole.log(\"!\");\n",
    );

    let (fs, result) = run_cli_with_server_workspace(
        fs,
        &mut console,
        Args::from(["check", "--write", "--unsafe", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_file_contents(
        &fs,
        file_path,
        "logger.info(\"hello\");\nlogger.info(\"world\");\nlogger.info(\"!\");\n",
    );
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "check_plugin_multiple_rewrites",
        fs,
        console,
        result,
    ));
}

#[test]
fn doesnt_check_file_when_assist_is_disabled() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    fs.insert(
        "biome.json".into(),
        br#"{
    "assist": {
        "actions": {
            "source": {
                "useSortedKeys": "on"
            }
        },
        "includes": [
            "**",
            "!**/src/file.json"
        ]
    }
}"#,
    );

    let file_path = Utf8Path::new("src/file.json");
    fs.insert(
        file_path.into(),
        r#"{ "z": 1, "b": 2 }
"#
        .as_bytes(),
    );

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--verbose", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "doesnt_check_file_when_assist_is_disabled",
        fs,
        console,
        result,
    ));
}

#[test]
fn check_returns_error_for_css_sorting() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    fs.insert(
        "biome.json".into(),
        r#"{
  "assist": {
    "enabled": true,
    "actions": {
      "source": {
        "useSortedProperties": "on"
      }
    }
  }
}"#,
    );

    let file_path = Utf8Path::new("src/file.css");
    fs.insert(
        file_path.into(),
        r#"body {
  padding: 1em;
  color: red;
  display: block;
}
"#
        .as_bytes(),
    );

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", file_path.as_str()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "check_returns_error_for_css_sorting",
        fs,
        console,
        result,
    ));
}

#[test]
fn check_does_not_enable_assist() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file = Utf8Path::new("file.js");

    fs.insert(
        file.into(),
        "import z from \"zod\"; \n import foo from \"foo\";".as_bytes(),
    );

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", "--assist-enabled=false", file.as_str()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "ci_does_not_enable_assist",
        fs,
        console,
        result,
    ));
}

#[test]
fn check_format_with_syntax_errors_when_flag_enabled() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let invalid = Utf8Path::new("invalid.js");
    fs.insert(invalid.into(), "while ) {}".as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "check",
                "--format-with-errors=true",
                "--write",
                invalid.as_str(),
            ]
            .as_slice(),
        ),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_file_contents(&fs, invalid, "while ) {}\n");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "check_format_with_syntax_errors_when_flag_enabled",
        fs,
        console,
        result,
    ));
}

/// Regression test for https://github.com/biomejs/biome/issues/5279
/// Tab alignment between context and changed lines in diff output should be consistent.
#[test]
fn check_tab_alignment_in_diff_output() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let config = Utf8Path::new("biome.json");
    fs.insert(
        config.into(),
        r#"{ "json": { "formatter": { "trailingCommas": "all" } } }"#.as_bytes(),
    );

    let file_path = Utf8Path::new("file.jsonc");
    fs.insert(
        file_path.into(),
        r#"{
	"$schema": "https://biomejs.dev/schemas/1.9.4/schema.json",
	"json": {
		"formatter": { "trailingCommas": "all" }
	}
}
"#
        .as_bytes(),
    );

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["check", file_path.as_str()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "check_tab_alignment_in_diff_output",
        fs,
        console,
        result,
    ));
}

#[test]
fn file_too_large_error_on_warnings() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();
    fs.insert(Utf8PathBuf::from("biome.json"), CONFIG_FILE_SIZE_LIMIT);
    // This file exceeds the limit
    let large_file = Utf8Path::new("large.js");
    fs.insert(large_file.into(), "statement1();\nstatement2();");
    // This file is within the limit
    let small_file = Utf8Path::new("small.js");
    fs.insert(small_file.into(), "a;\n");
    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "check",
                "--error-on-warnings",
                large_file.as_str(),
                small_file.as_str(),
            ]
            .as_slice(),
        ),
    );
    assert!(result.is_err(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "file_too_large_error_on_warnings",
        fs,
        console,
        result,
    ));
}

#[test]
fn check_plugin_apply_rewrite_css() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    fs.insert(
        Utf8PathBuf::from("biome.json"),
        br#"{
    "plugins": ["banRed.grit"],
    "css": { "linter": { "enabled": true } },
    "linter": {
        "rules": { "recommended": false }
    },
    "formatter": { "enabled": false }
}
"#,
    );

    fs.insert(
        Utf8PathBuf::from("banRed.grit"),
        br#"language css

`red` as $color where {
    register_diagnostic(
        span = $color,
        message = "Avoid using red.",
        severity = "warn"
    ),
    $color => `blue`
}
"#,
    );

    let file_path = Utf8Path::new("file.css");
    fs.insert(file_path.into(), b"a { color: red; }\n");

    let (fs, result) = run_cli_with_server_workspace(
        fs,
        &mut console,
        Args::from(["check", "--write", "--unsafe", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_file_contents(&fs, file_path, "a { color: blue; }\n");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "check_plugin_apply_rewrite_css",
        fs,
        console,
        result,
    ));
}

#[test]
fn check_plugin_safe_fix_write() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    fs.insert(
        Utf8PathBuf::from("biome.json"),
        br#"{
    "plugins": ["useConsoleInfo.grit"],
    "formatter": { "enabled": false }
}
"#,
    );

    fs.insert(
        Utf8PathBuf::from("useConsoleInfo.grit"),
        br#"language js

`console.log($msg)` as $call where {
    register_diagnostic(span = $call, message = "Use console.info instead of console.log.", severity = "warn", fix_kind = "safe"),
    $call => `console.info($msg)`
}
"#,
    );

    let file_path = Utf8Path::new("input.js");
    fs.insert(file_path.into(), b"console.log(\"hello\");\n");

    let (fs, result) = run_cli_with_server_workspace(
        fs,
        &mut console,
        Args::from(["check", "--write", file_path.as_str()].as_slice()),
    );

    // --write without --unsafe should apply safe fixes
    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_file_contents(&fs, file_path, "console.info(\"hello\");\n");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "check_plugin_safe_fix_write",
        fs,
        console,
        result,
    ));
}

#[test]
fn check_plugin_safe_fix_no_write() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    fs.insert(
        Utf8PathBuf::from("biome.json"),
        br#"{
    "plugins": ["useConsoleInfo.grit"],
    "formatter": { "enabled": false }
}
"#,
    );

    fs.insert(
        Utf8PathBuf::from("useConsoleInfo.grit"),
        br#"language js

`console.log($msg)` as $call where {
    register_diagnostic(span = $call, message = "Use console.info instead of console.log.", severity = "warn", fix_kind = "safe"),
    $call => `console.info($msg)`
}
"#,
    );

    let file_path = Utf8Path::new("input.js");
    fs.insert(file_path.into(), b"console.log(\"hello\");\n");

    let (fs, result) = run_cli_with_server_workspace(
        fs,
        &mut console,
        Args::from(["check", file_path.as_str()].as_slice()),
    );

    // Without --write, safe fixes should not be applied but shown as "Safe fix"
    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_file_contents(&fs, file_path, "console.log(\"hello\");\n");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "check_plugin_safe_fix_no_write",
        fs,
        console,
        result,
    ));
}

#[test]
fn check_plugin_invalid_fix_kind() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    fs.insert(
        Utf8PathBuf::from("biome.json"),
        br#"{
    "plugins": ["badFixKind.grit"],
    "formatter": { "enabled": false }
}
"#,
    );

    fs.insert(
        Utf8PathBuf::from("badFixKind.grit"),
        br#"language js

`console.log($msg)` as $call where {
    register_diagnostic(span = $call, message = "Use console.info instead.", fix_kind = "invalid"),
    $call => `console.info($msg)`
}
"#,
    );

    let file_path = Utf8Path::new("input.js");
    fs.insert(file_path.into(), b"console.log(\"hello\");\n");

    let (fs, result) = run_cli_with_server_workspace(
        fs,
        &mut console,
        Args::from(["check", file_path.as_str()].as_slice()),
    );

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "check_plugin_invalid_fix_kind",
        fs,
        console,
        result,
    ));
}

#[test]
fn check_plugin_invalid_severity() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    fs.insert(
        Utf8PathBuf::from("biome.json"),
        br#"{
    "plugins": ["badSeverity.grit"],
    "formatter": { "enabled": false }
}
"#,
    );

    fs.insert(
        Utf8PathBuf::from("badSeverity.grit"),
        br#"language js

`console.log($msg)` as $call where {
    register_diagnostic(span = $call, message = "Use console.info instead.", severity = "invalid")
}
"#,
    );

    let file_path = Utf8Path::new("input.js");
    fs.insert(file_path.into(), b"console.log(\"hello\");\n");

    let (fs, result) = run_cli_with_server_workspace(
        fs,
        &mut console,
        Args::from(["check", file_path.as_str()].as_slice()),
    );

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "check_plugin_invalid_severity",
        fs,
        console,
        result,
    ));
}

#[test]
fn check_plugin_apply_rewrite_json() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    fs.insert(
        Utf8PathBuf::from("biome.json"),
        br#"{
    "plugins": ["fixVersion.grit"],
    "json": { "linter": { "enabled": true } },
    "linter": {
        "rules": { "recommended": false }
    },
    "formatter": { "enabled": false }
}
"#,
    );

    fs.insert(
        Utf8PathBuf::from("fixVersion.grit"),
        br#"language json

`"1.0.0"` as $version where {
    register_diagnostic(
        span = $version,
        message = "Update version.",
        severity = "warn"
    ),
    $version => `"2.0.0"`
}
"#,
    );

    let file_path = Utf8Path::new("package.json");
    fs.insert(file_path.into(), b"{\"version\": \"1.0.0\"}\n");

    let (fs, result) = run_cli_with_server_workspace(
        fs,
        &mut console,
        Args::from(["check", "--write", "--unsafe", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_file_contents(&fs, file_path, "{\"version\": \"2.0.0\"}\n");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "check_plugin_apply_rewrite_json",
        fs,
        console,
        result,
    ));
}
