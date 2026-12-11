use crate::TestArgs as Args;
use crate::snap_test::SnapshotPayload;
use crate::{FORMATTED, assert_cli_snapshot, run_cli, run_cli_with_server_workspace};
use biome_console::BufferConsole;
use biome_fs::{FileSystemExt, MemoryFileSystem};
use camino::Utf8Path;

const SUPPRESS_BEFORE: &str = "(1 >= -0)";
const SUPPRESS_AFTER: &str =
    "// biome-ignore lint/suspicious/noCompareNegZero: ignored using `--suppress`\n(1 >= -0)";

const SUPPRESS_WITH_REASON: &str =
    "// biome-ignore lint/suspicious/noCompareNegZero: We love Biome\n(1 >= -0)";

#[test]
fn ok() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("check.js");
    fs.insert(file_path.into(), FORMATTED.as_bytes());

    let (_, result) = run_cli(
        fs,
        &mut console,
        Args::from(["lint", "--suppress", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");
}

#[test]
fn err_when_both_write_and_suppress_are_passed() {
    let fs = MemoryFileSystem::new_read_only();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("check.js");
    fs.insert(file_path.into(), FORMATTED.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["lint", "--write", "--suppress", file_path.as_str()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "err_when_both_write_and_suppress_are_passed",
        fs,
        console,
        result,
    ));
}

#[test]
fn suppress_ok() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("fix.js");
    fs.insert(file_path.into(), SUPPRESS_BEFORE.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["lint", "--suppress", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    let mut buffer = String::new();
    fs.open(file_path)
        .unwrap()
        .read_to_string(&mut buffer)
        .unwrap();

    assert_eq!(buffer, SUPPRESS_AFTER);

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "suppress_ok",
        fs,
        console,
        result,
    ));
}

#[test]
fn suppress_multiple_ok() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("fix.js");
    fs.insert(
        file_path.into(),
        [SUPPRESS_BEFORE, SUPPRESS_BEFORE].join("\n").as_bytes(),
    );

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["lint", "--suppress", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    let mut buffer = String::new();
    fs.open(file_path)
        .unwrap()
        .read_to_string(&mut buffer)
        .unwrap();

    assert_eq!(buffer, [SUPPRESS_AFTER, SUPPRESS_AFTER].join("\n"));

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "suppress_multiple_ok",
        fs,
        console,
        result,
    ));
}

#[test]
fn suppress_multiple_rules_after_jsdoc() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("fix.js");
    fs.insert(
        file_path.into(),
        br#"import { error } from "module";

/**
 * Handles errors.
 */
function handler(error, unused) {
	error();
}
"#,
    );

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "lint",
                "--suppress",
                "--reason=test",
                "--only=lint/suspicious/noShadow",
                "--only=lint/correctness/noUnusedFunctionParameters",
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

    assert_eq!(
        buffer,
        r#"import { error } from "module";

/**
 * Handles errors.
 */
// biome-ignore lint/suspicious/noShadow: test
// biome-ignore lint/correctness/noUnusedFunctionParameters: test
function handler(error, unused) {
	error();
}
"#
    );
}

#[test]
fn suppress_only_ok() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("fix.js");
    fs.insert(file_path.into(), SUPPRESS_BEFORE.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "lint",
                "--suppress",
                "--only=lint/suspicious/noCompareNegZero",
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

    assert_eq!(buffer, SUPPRESS_AFTER);

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "suppress_only_ok",
        fs,
        console,
        result,
    ));
}

#[test]
fn suppress_skip_ok() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("fix.js");
    fs.insert(file_path.into(), SUPPRESS_BEFORE.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "lint",
                "--suppress",
                "--skip=lint/suspicious/noCompareNegZero",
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

    assert_eq!(buffer, SUPPRESS_BEFORE);

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "suppress_skip_ok",
        fs,
        console,
        result,
    ));
}

#[test]
fn err_when_only_reason() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("fix.js");
    fs.insert(file_path.into(), SUPPRESS_BEFORE.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["lint", "--reason", file_path.as_str()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    let mut buffer = String::new();
    fs.open(file_path)
        .unwrap()
        .read_to_string(&mut buffer)
        .unwrap();

    assert_eq!(buffer, SUPPRESS_BEFORE);

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "err_when_only_reason",
        fs,
        console,
        result,
    ));
}

#[test]
fn custom_explanation_with_reason() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("fix.js");
    fs.insert(file_path.into(), SUPPRESS_BEFORE.as_bytes());

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "lint",
                "--suppress",
                "--reason=We love Biome",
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

    assert_eq!(buffer, SUPPRESS_WITH_REASON);

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "custom_explanation_with_reason",
        fs,
        console,
        result,
    ));
}

#[test]
fn unused_suppression_after_top_level() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("file.js");
    fs.insert(
        file_path.into(),
        *b"/**
* biome-ignore-all lint/style/useConst: reason
*/


let foo = 2;
/**
* biome-ignore lint/style/useConst: reason
*/
let bar = 33;",
    );

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["lint", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "unused_suppression_after_top_level",
        fs,
        console,
        result,
    ));
}

#[test]
fn check_respects_top_level_assist_suppression() {
    let source = r#"// biome-ignore-all lint: unused imports are intentional
// biome-ignore-all assist: preserve import order

import b from "b";
import a from "a";
"#;
    for args in [
        vec!["check", "file.js"],
        vec!["check", "--write", "file.js"],
    ] {
        let fs = MemoryFileSystem::default();
        let mut console = BufferConsole::default();
        let file_path = Utf8Path::new("file.js");
        fs.insert(file_path.into(), source.as_bytes());

        let (fs, result) = run_cli(fs, &mut console, Args::from(args.as_slice()));

        assert!(result.is_ok(), "{args:?} returned {result:?}");

        let mut buffer = String::new();
        fs.open(file_path)
            .unwrap()
            .read_to_string(&mut buffer)
            .unwrap();
        assert_eq!(buffer, source, "{args:?} changed the file");
    }
}

#[test]
fn misplaced_top_level_suppression() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("file.js");
    fs.insert(
        file_path.into(),
        *b"
let foo = 2;
/**
* biome-ignore-all lint/style/useConst: reason
* biome-ignore-all lint/suspicious/noDebugger: reason
*/
debugger
let bar = 33;",
    );

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["lint", file_path.as_str()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "misplaced_top_level_suppression",
        fs,
        console,
        result,
    ));
}

#[test]
fn unused_range_suppression() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("file.js");
    fs.insert(
        file_path.into(),
        *b"
// biome-ignore-all lint/suspicious/noDoubleEquals: single rule
a == b;
// biome-ignore-start lint/suspicious/noDoubleEquals: single rule
a == b;
a == b;
// biome-ignore-end lint/suspicious/noDoubleEquals: single rule",
    );

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["lint", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "unused_range_suppression",
        fs,
        console,
        result,
    ));
}

#[test]
fn syntax_rule_line_suppression() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("file.ts");
    fs.insert(
        file_path.into(),
        *b"
// biome-ignore syntax/correctness/noTypeOnlyImportAttributes: bug
import type { ChalkInstance } from \"chalk\" with { \"resolution-mode\": \"import\" };

function sommething(chalk: ChalkInstance) {
  console.log(chalk.yellow('we do something here'));
}",
    );

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["lint", file_path.as_str()].as_slice()),
    );

    if result.is_err() {
        println!("{result:#?}");
    }

    assert!(result.is_ok(), "run_cli returned {result:#?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "syntax_rule_line_suppression",
        fs,
        console,
        result,
    ));
}

#[test]
fn syntax_rule_range_suppression() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("file.ts");
    fs.insert(
        file_path.into(),
        *b"
// biome-ignore-start syntax/correctness/noTypeOnlyImportAttributes: bug
import type { ChalkInstance } from \"chalk\" with { \"resolution-mode\": \"import\" };
import type { ChalkInstance2 } from \"chalk2\" with { \"resolution-mode\": \"import\" };
// biome-ignore-end syntax/correctness/noTypeOnlyImportAttributes: bug

function sommething(chalk: ChalkInstance) {
  console.log(chalk.yellow('we do something here'));
}",
    );

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["lint", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "syntax_rule_range_suppression",
        fs,
        console,
        result,
    ));
}

#[test]
fn syntax_rule_range_suppression_category_only() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("file.ts");
    fs.insert(
        file_path.into(),
        *b"
// biome-ignore-start lint: explanation
const foo = 1;
// biome-ignore-end lint: explanation",
    );

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["lint", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "syntax_rule_range_suppression_category_only",
        fs,
        console,
        result,
    ));
}

#[test]
fn syntax_rule_top_suppression() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("file.ts");
    fs.insert(
        file_path.into(),
        *b"
// biome-ignore-all syntax/correctness/noTypeOnlyImportAttributes: bug
import type { ChalkInstance } from \"chalk\" with { \"resolution-mode\": \"import\" };
import type { ChalkInstance2 } from \"chalk2\" with { \"resolution-mode\": \"import\" };

function sommething(chalk: ChalkInstance) {
  console.log(chalk.yellow('we do something here'));
}",
    );

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["lint", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "syntax_rule_top_suppression",
        fs,
        console,
        result,
    ));
}

#[test]
fn err_when_missing_range_end() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("file.ts");
    fs.insert(
        file_path.into(),
        *b"
// biome-ignore-start syntax/correctness/noTypeOnlyImportAttributes: bug
import type { ChalkInstance } from \"chalk\" with { \"resolution-mode\": \"import\" };
import type { ChalkInstance2 } from \"chalk2\" with { \"resolution-mode\": \"import\" };

function sommething(chalk: ChalkInstance) {
  console.log(chalk.yellow('we do something here'));
}",
    );

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["lint", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "err_when_missing_range_end",
        fs,
        console,
        result,
    ));
}

#[test]
fn should_emit_diagnostics_for_incorrect_reason() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("file.ts");
    fs.insert(
        file_path.into(),
        *b"// biome-ignore-all lint/style/useConst:
var foo = 2;
// biome-ignore-all lint/style/useConst: <explanation>
var bar = 33;",
    );

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["lint", file_path.as_str()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "should_emit_diagnostics_for_incorrect_reason",
        fs,
        console,
        result,
    ));
}

#[test]
fn suppress_plugin_diagnostics() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    fs.insert(
        "biome.json".into(),
        br#"{
    "plugins": ["noFoo.grit"]
}
"#,
    );
    fs.insert(
        "noFoo.grit".into(),
        br#"language js

`foo($args)` where {
    register_diagnostic(span=$args, message="Do not call foo", severity="error")
}
"#,
    );

    let file_path = Utf8Path::new("file.js");
    fs.insert(file_path.into(), *b"debugger;\nfoo(1);\n");

    let (fs, result) = run_cli_with_server_workspace(
        fs,
        &mut console,
        Args::from(["lint", "--suppress", file_path.as_str()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    let mut buffer = String::new();
    fs.open(file_path)
        .unwrap()
        .read_to_string(&mut buffer)
        .unwrap();

    assert_eq!(
        buffer,
        "// biome-ignore lint/suspicious/noDebugger: ignored using `--suppress`\ndebugger;\n// biome-ignore lint/plugin/noFoo: ignored using `--suppress`\nfoo(1);\n"
    );

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "suppress_plugin_diagnostics",
        fs,
        console,
        result,
    ));
}

#[test]
fn suppress_plugin_diagnostics_with_reason() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    fs.insert(
        "biome.json".into(),
        br#"{
    "plugins": ["noFoo.grit", "logBar.grit"]
}
"#,
    );
    fs.insert(
        "noFoo.grit".into(),
        br#"language js

`foo($args)` where {
    register_diagnostic(span=$args, message="Do not call foo", severity="error")
}
"#,
    );
    fs.insert(
        "logBar.grit".into(),
        br#"language js

`bar($args)` where {
    log(message="Found bar", variable=$args)
}
"#,
    );

    let file_path = Utf8Path::new("file.js");
    fs.insert(file_path.into(), *b"foo(1);\nbar(2);\n");

    let (fs, result) = run_cli_with_server_workspace(
        fs,
        &mut console,
        Args::from(
            [
                "lint",
                "--suppress",
                "--reason=We love Biome",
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

    // `logBar` only logs, so it doesn't get a suppression comment.
    assert_eq!(
        buffer,
        "// biome-ignore lint/plugin/noFoo: We love Biome\nfoo(1);\nbar(2);\n"
    );

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "suppress_plugin_diagnostics_with_reason",
        fs,
        console,
        result,
    ));
}

#[test]
fn suppress_rejects_plugin_name_unusable_in_suppressions() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    fs.insert(
        "biome.json".into(),
        br#"{
    "plugins": ["no foo.grit"]
}
"#,
    );
    fs.insert(
        "no foo.grit".into(),
        br#"language js

`foo($args)` where {
    register_diagnostic(span=$args, message="Do not call foo", severity="error")
}
"#,
    );

    let file_path = Utf8Path::new("file.js");
    fs.insert(file_path.into(), *b"foo(1);\n");

    let (fs, result) = run_cli_with_server_workspace(
        fs,
        &mut console,
        Args::from(["lint", "--suppress", file_path.as_str()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "suppress_rejects_plugin_name_unusable_in_suppressions",
        fs,
        console,
        result,
    ));
}

#[test]
fn tailwind_parse_line_suppression() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("file.ts");
    fs.insert(
        file_path.into(),
        br#"const cc = ["a", "b"];
// biome-ignore syntax/tailwind/parse: Array.prototype.join, not a Tailwind helper
const joined = cc.join(", ");
export { joined };
"#,
    );

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "lint",
                "--only=nursery/useTailwindSortedClasses",
                file_path.as_str(),
            ]
            .as_slice(),
        ),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "tailwind_parse_line_suppression",
        fs,
        console,
        result,
    ));
}

#[test]
fn suppress_tailwind_parse_diagnostics() {
    let fs = MemoryFileSystem::default();
    let mut console = BufferConsole::default();

    let file_path = Utf8Path::new("file.ts");
    fs.insert(
        file_path.into(),
        br#"const cc = ["a", "b"];
const joined = cc.join(", ");
export { joined };
"#,
    );

    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "lint",
                "--only=nursery/useTailwindSortedClasses",
                "--suppress",
                "--reason=not a Tailwind helper",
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

    assert_eq!(
        buffer,
        "const cc = [\"a\", \"b\"];\n// biome-ignore syntax/tailwind/parse: not a Tailwind helper\nconst joined = cc.join(\", \");\nexport { joined };\n"
    );

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "suppress_tailwind_parse_diagnostics",
        fs,
        console,
        result,
    ));
}
