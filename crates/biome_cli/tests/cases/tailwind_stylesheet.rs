//! CLI integration tests for the `tailwind.stylesheet` option.

use crate::TestArgs as Args;
use crate::run_cli_with_dyn_fs;
use crate::snap_test::{SnapshotPayload, assert_cli_snapshot};
use biome_console::BufferConsole;
use biome_fs::TemporaryFs;

#[test]
fn use_tailwind_sorted_classes_reads_tailwind_stylesheet() {
    let mut console = BufferConsole::default();
    let mut fs = TemporaryFs::new("use_tailwind_sorted_classes_reads_tailwind_stylesheet");

    fs.create_file(
        "biome.json",
        r#"{
    "tailwind": { "stylesheet": "./src/app.css" },
    "linter": { "rules": { "nursery": { "useTailwindSortedClasses": "error" } } }
}"#,
    );
    fs.create_file(
        "src/app.css",
        r#"@import "tailwindcss";
@import "./theme.css";

@utility btn-primary {
    color: white;
    background-color: blue;
}

@custom-variant theme-midnight (&:where([data-theme=midnight] *));
"#,
    );
    fs.create_file(
        "src/theme.css",
        r#"@theme {
    --color-brand: #00f;
    --breakpoint-3xl: 120rem;
}
"#,
    );
    fs.create_file(
        "src/App.jsx",
        r#"export const sorted = <div className="flex bg-brand" />;
export const theme = <div className="bg-brand flex" />;
export const utility = <div className="btn-primary flex" />;
export const variant = <div className="theme-midnight:flex hover:flex flex" />;
export const breakpoint = <div className="3xl:flex 2xl:flex" />;
"#,
    );

    let result = run_cli_with_dyn_fs(
        Box::new(fs.create_os()),
        &mut console,
        Args::from(
            [
                "lint",
                "--only=nursery/useTailwindSortedClasses",
                fs.cli_path(),
            ]
            .as_slice(),
        ),
    );

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "use_tailwind_sorted_classes_reads_tailwind_stylesheet",
        fs.create_mem(),
        console,
        result,
    ));
}

#[test]
fn nested_configs_resolve_tailwind_stylesheet() {
    let mut console = BufferConsole::default();
    let mut fs = TemporaryFs::new("nested_configs_resolve_tailwind_stylesheet");

    fs.create_file(
        "biome.json",
        r#"{
    "root": true,
    "tailwind": { "stylesheet": "./web/app.css" },
    "linter": { "rules": { "nursery": { "useTailwindSortedClasses": "error" } } }
}"#,
    );
    fs.create_file(
        "web/app.css",
        "@import \"tailwindcss\";\n@theme { --color-brand: #00f; }\n",
    );
    // Inherits the root stylesheet, which must still resolve from the root.
    fs.create_file("web/biome.json", r#"{ "root": false, "extends": "//" }"#);
    fs.create_file(
        "web/App.jsx",
        "export const a = <div className=\"bg-brand flex\" />;\n",
    );
    // Replaces the root stylesheet with its own.
    fs.create_file(
        "admin/biome.json",
        r#"{ "root": false, "extends": "//", "tailwind": { "stylesheet": "./admin.css" } }"#,
    );
    fs.create_file(
        "admin/admin.css",
        "@import \"tailwindcss\";\n@theme { --color-admin: #f00; }\n",
    );
    fs.create_file(
        "admin/App.jsx",
        "export const a = <div className=\"bg-admin flex\" />;\nexport const b = <div className=\"bg-brand flex\" />;\n",
    );
    // Has no nested configuration, so it uses the root stylesheet.
    fs.create_file(
        "plain/App.jsx",
        "export const a = <div className=\"bg-brand flex\" />;\n",
    );

    let result = run_cli_with_dyn_fs(
        Box::new(fs.create_os()),
        &mut console,
        Args::from(
            [
                "lint",
                "--only=nursery/useTailwindSortedClasses",
                fs.cli_path(),
            ]
            .as_slice(),
        ),
    );

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "nested_configs_resolve_tailwind_stylesheet",
        fs.create_mem(),
        console,
        result,
    ));
}

#[test]
fn missing_tailwind_stylesheet_errors() {
    let mut console = BufferConsole::default();
    let mut fs = TemporaryFs::new("missing_tailwind_stylesheet_errors");

    fs.create_file(
        "biome.json",
        r#"{
    "tailwind": { "stylesheet": "./src/missing.css" },
    "linter": { "rules": { "nursery": { "useTailwindSortedClasses": "error" } } }
}"#,
    );
    fs.create_file(
        "src/App.jsx",
        "export const a = <div className=\"flex p-4\" />;\n",
    );

    let result = run_cli_with_dyn_fs(
        Box::new(fs.create_os()),
        &mut console,
        Args::from(
            [
                "lint",
                "--only=nursery/useTailwindSortedClasses",
                fs.cli_path(),
            ]
            .as_slice(),
        ),
    );

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "missing_tailwind_stylesheet_errors",
        fs.create_mem(),
        console,
        result,
    ));
}

#[test]
fn use_tailwind_sorted_classes_reads_package_imports() {
    let mut console = BufferConsole::default();
    let mut fs = TemporaryFs::new("use_tailwind_sorted_classes_reads_package_imports");
    fs.create_file("package.json", r#"{ "name": "app" }"#);
    fs.create_file(
        "biome.json",
        r#"{
    "tailwind": { "stylesheet": "./src/app.css" },
    "linter": { "rules": { "nursery": { "useTailwindSortedClasses": "error" } } }
}"#,
    );
    fs.create_file(
        "src/app.css",
        r#"@import "tw-animate-css";
@import "tw-animate-css/prefix";
@import "@example/theme";
"#,
    );
    fs.create_file(
        "node_modules/tw-animate-css/package.json",
        r#"{
    "name": "tw-animate-css",
    "exports": {
        ".": { "style": "./dist/tw-animate.css" },
        "./prefix": { "style": "./dist/tw-animate-prefix.css" }
    }
}"#,
    );
    fs.create_file(
        "node_modules/tw-animate-css/dist/tw-animate.css",
        "@import './utilities.css';\n",
    );
    fs.create_file(
        "node_modules/tw-animate-css/dist/utilities.css",
        "@utility animate-in { animation-name: enter; }\n",
    );
    fs.create_file(
        "node_modules/tw-animate-css/dist/tw-animate-prefix.css",
        "@utility tw-animate-in { animation-name: enter; }\n",
    );
    fs.create_file(
        "node_modules/@example/theme/package.json",
        r#"{ "name": "@example/theme", "exports": { ".": { "style": "./theme.css" } } }"#,
    );
    fs.create_file(
        "node_modules/@example/theme/theme.css",
        "@theme { --color-brand: blue; }\n",
    );
    fs.create_file(
        "src/App.jsx",
        r#"export const utility = <div className="animate-in flex" />;
export const prefix = <div className="tw-animate-in flex" />;
export const theme = <div className="bg-brand flex" />;
"#,
    );
    let result = run_cli_with_dyn_fs(
        Box::new(fs.create_os()),
        &mut console,
        Args::from(
            [
                "lint",
                "--write",
                "--unsafe",
                "--only=nursery/useTailwindSortedClasses",
                fs.cli_path(),
            ]
            .as_slice(),
        ),
    );
    let output = std::fs::read_to_string(fs.working_directory.join("src/App.jsx")).unwrap();
    assert!(output.contains("className=\"flex animate-in\""));
    assert!(output.contains("className=\"flex tw-animate-in\""));
    assert!(output.contains("className=\"flex bg-brand\""));
    assert!(result.is_ok());
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "use_tailwind_sorted_classes_reads_package_imports",
        fs.create_mem(),
        console,
        result,
    ));
}

#[test]
fn tailwind_stylesheet_functional_utilities_parse() {
    let mut console = BufferConsole::default();
    let mut fs = TemporaryFs::new("tailwind_stylesheet_functional_utilities_parse");
    fs.create_file(
        "biome.json",
        r#"{
    "tailwind": { "stylesheet": "./src/app.css" },
    "linter": { "rules": { "nursery": { "useTailwindSortedClasses": "error" } } }
}"#,
    );
    fs.create_file(
        "src/app.css",
        r#"@utility slide-in-from-top-* {
    --tw-enter-translate-y: calc(--value(integer) * var(--spacing));
    --tw-enter-translate-y: --value(--percentage-*, [*]);
}
@utility -zoom-in-* {
    --tw-enter-scale: calc(--value(number) * -1%);
}
"#,
    );
    fs.create_file(
        "src/App.jsx",
        r#"export const arbitrary = <div className="slide-in-from-top-[48%] flex" />;
export const negative = <div className="-zoom-in-50 flex" />;
export const template = <div className={`${a}x p-4 flex slide-in-from-top-[48%]`} />;
"#,
    );
    let result = run_cli_with_dyn_fs(
        Box::new(fs.create_os()),
        &mut console,
        Args::from(
            [
                "lint",
                "--only=nursery/useTailwindSortedClasses",
                fs.cli_path(),
            ]
            .as_slice(),
        ),
    );
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "tailwind_stylesheet_functional_utilities_parse",
        fs.create_mem(),
        console,
        result,
    ));
}

#[test]
fn no_tailwind_raw_colors_suggests_stylesheet_colors() {
    let mut console = BufferConsole::default();
    let mut fs = TemporaryFs::new("no_tailwind_raw_colors_suggests_stylesheet_colors");

    fs.create_file(
        "biome.json",
        r#"{
    "tailwind": { "stylesheet": "./src/app.css" },
    "linter": { "rules": { "nursery": { "noTailwindRawColors": "error" } } }
}"#,
    );
    fs.create_file(
        "src/app.css",
        r#"@import "tailwindcss";
@import "./theme.css";
"#,
    );
    // `primary` refers to another value and `pink-400` is a palette color, so
    // neither is suggested.
    fs.create_file(
        "src/theme.css",
        r#"@theme {
    --color-brand: #ec4899;
    --color-danger: oklch(0.58 0.24 27);
    --color-surface: #fff;
    --color-muted: oklch(0.97 0 0);
    --color-primary: var(--primary);
    --color-pink-400: #f472b6;
}
"#,
    );
    fs.create_file(
        "src/App.jsx",
        r#"export const pink = <div className="bg-pink-500" />;
export const gray = <div className="hover:text-slate-100/80" />;
"#,
    );
    fs.create_file(
        "src/index.html",
        "<div class=\"dark:border-t-red-600/50!\"></div>\n",
    );

    let result = run_cli_with_dyn_fs(
        Box::new(fs.create_os()),
        &mut console,
        Args::from(["lint", "--only=nursery/noTailwindRawColors", fs.cli_path()].as_slice()),
    );

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "no_tailwind_raw_colors_suggests_stylesheet_colors",
        fs.create_mem(),
        console,
        result,
    ));
}

#[test]
fn no_tailwind_restricted_classes_reads_stylesheet_utilities() {
    let mut console = BufferConsole::default();
    let mut fs = TemporaryFs::new("no_tailwind_restricted_classes_reads_stylesheet_utilities");
    fs.create_file(
        "biome.json",
        r#"{
    "html": { "linter": { "enabled": true } },
    "tailwind": { "stylesheet": "./src/app.css" },
    "linter": {
        "rules": {
            "nursery": {
                "noTailwindRestrictedClasses": {
                    "level": "error",
                    "options": {
                        "classes": {
                            "slide-in-from-top-*": "Use the enter animation preset.",
                            "enter-legacy": { "use": "slide-in-from-top-4" }
                        }
                    }
                }
            }
        }
    }
}"#,
    );
    fs.create_file(
        "src/app.css",
        r#"@utility slide-in-from-top-* {
    --tw-enter-translate-y: calc(--value(integer) * var(--spacing));
}
"#,
    );
    // `slide-in-from-top` is a utility name only because the stylesheet
    // defines it. `enter-legacy` has no fix, because its replacement is also
    // restricted.
    fs.create_file(
        "src/App.jsx",
        r#"export const a = <div className="md:slide-in-from-top-4 flex" />;
export const b = <div className="enter-legacy" />;
"#,
    );
    fs.create_file(
        "src/index.html",
        r#"<div class="slide-in-from-top-[48%] flex"></div>
"#,
    );
    let result = run_cli_with_dyn_fs(
        Box::new(fs.create_os()),
        &mut console,
        Args::from(
            [
                "lint",
                "--only=nursery/noTailwindRestrictedClasses",
                fs.cli_path(),
            ]
            .as_slice(),
        ),
    );
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "no_tailwind_restricted_classes_reads_stylesheet_utilities",
        fs.create_mem(),
        console,
        result,
    ));
}

#[test]
fn tailwind_stylesheet_outside_the_project_errors() {
    let mut console = BufferConsole::default();
    let mut fs = TemporaryFs::new("tailwind_stylesheet_outside_the_project_errors");

    fs.create_file(
        "biome.json",
        r#"{
    "tailwind": { "stylesheet": "../shared/app.css" },
    "linter": { "rules": { "nursery": { "useTailwindSortedClasses": "error" } } }
}"#,
    );
    fs.create_file(
        "src/App.jsx",
        "export const a = <div className=\"flex p-4\" />;\n",
    );

    let result = run_cli_with_dyn_fs(
        Box::new(fs.create_os()),
        &mut console,
        Args::from(
            [
                "lint",
                "--only=nursery/useTailwindSortedClasses",
                fs.cli_path(),
            ]
            .as_slice(),
        ),
    );

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "tailwind_stylesheet_outside_the_project_errors",
        fs.create_mem(),
        console,
        result,
    ));
}

#[test]
fn force_ignored_tailwind_stylesheet_errors() {
    let mut console = BufferConsole::default();
    let mut fs = TemporaryFs::new("force_ignored_tailwind_stylesheet_errors");

    fs.create_file(
        "biome.json",
        r#"{
    "files": { "includes": ["**", "!!**/generated/**"] },
    "tailwind": { "stylesheet": "./generated/app.css" },
    "linter": { "rules": { "nursery": { "useTailwindSortedClasses": "error" } } }
}"#,
    );
    fs.create_file("generated/app.css", "@theme { --color-brand: #00f; }\n");
    fs.create_file(
        "src/App.jsx",
        "export const a = <div className=\"bg-brand flex\" />;\n",
    );

    let result = run_cli_with_dyn_fs(
        Box::new(fs.create_os()),
        &mut console,
        Args::from(
            [
                "lint",
                "--only=nursery/useTailwindSortedClasses",
                fs.cli_path(),
            ]
            .as_slice(),
        ),
    );

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "force_ignored_tailwind_stylesheet_errors",
        fs.create_mem(),
        console,
        result,
    ));
}

#[test]
fn nested_config_reads_tailwind_stylesheet_when_root_linter_is_disabled() {
    let mut console = BufferConsole::default();
    let mut fs =
        TemporaryFs::new("nested_config_reads_tailwind_stylesheet_when_root_linter_is_disabled");

    fs.create_file(
        "biome.json",
        r#"{
    "formatter": { "enabled": false },
    "linter": { "enabled": false }
}"#,
    );
    fs.create_file(
        "packages/app/biome.json",
        r#"{
    "root": false,
    "extends": "//",
    "tailwind": { "stylesheet": "./app.css" },
    "linter": {
        "enabled": true,
        "rules": {
            "preset": "none",
            "nursery": { "useTailwindSortedClasses": "error" }
        }
    }
}"#,
    );
    fs.create_file(
        "packages/app/app.css",
        "@theme {\n\t--color-brand: #00f;\n}\n",
    );
    fs.create_file(
        "packages/app/App.jsx",
        "export const a = <div className=\"bg-brand flex\" />;\n",
    );

    let app_path = fs.working_directory.join("packages/app");
    let result = run_cli_with_dyn_fs(
        Box::new(fs.create_os()),
        &mut console,
        Args::from(["check", app_path.as_str()].as_slice()),
    );

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "nested_config_reads_tailwind_stylesheet_when_root_linter_is_disabled",
        fs.create_mem(),
        console,
        result,
    ));
}

/// Creates a project whose stylesheet makes `bg-brand` a known class, in a
/// folder that holds no source file. A class list such as `bg-brand flex` is
/// only reported as unsorted when Biome read the stylesheet.
fn project_with_stylesheet_in_its_own_folder(test_name: &str) -> TemporaryFs {
    let mut fs = TemporaryFs::new(test_name);
    fs.create_file(
        "biome.json",
        r#"{
    "tailwind": { "stylesheet": "./styles/app.css" },
    "linter": { "rules": { "nursery": { "useTailwindSortedClasses": "error" } } }
}"#,
    );
    fs.create_file("styles/app.css", "@import \"./theme.css\";\n");
    fs.create_file("styles/theme.css", "@theme { --color-brand: #00f; }\n");
    fs
}

#[test]
fn tailwind_stylesheet_is_read_when_linting_another_folder() {
    let mut console = BufferConsole::default();
    let mut fs =
        project_with_stylesheet_in_its_own_folder("tailwind_stylesheet_linting_another_folder");
    fs.create_file(
        "src/App.jsx",
        "export const a = <div className=\"bg-brand flex\" />;\n",
    );

    let source_path = fs.working_directory.join("src/App.jsx");
    let result = run_cli_with_dyn_fs(
        Box::new(fs.create_os()),
        &mut console,
        Args::from(
            [
                "lint",
                "--only=nursery/useTailwindSortedClasses",
                source_path.as_str(),
            ]
            .as_slice(),
        ),
    );

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "tailwind_stylesheet_is_read_when_linting_another_folder",
        fs.create_mem(),
        console,
        result,
    ));
}

/// Lints `bg-brand flex` from stdin as the file at `stdin_file_path`, and
/// applies the fix that sorts the classes.
fn lint_stdin_with_tailwind_stylesheet(test_name: &str, stdin_file_path: &str) {
    let mut console = BufferConsole::default();
    let fs = project_with_stylesheet_in_its_own_folder(test_name);
    console
        .in_buffer
        .push("export const a = <div className=\"bg-brand flex\" />;\n".to_string());

    let result = run_cli_with_dyn_fs(
        Box::new(fs.create_os()),
        &mut console,
        Args::from(
            [
                "lint",
                "--write",
                "--unsafe",
                "--only=nursery/useTailwindSortedClasses",
                "--stdin-file-path",
                stdin_file_path,
            ]
            .as_slice(),
        ),
    );

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        test_name,
        fs.create_mem(),
        console,
        result,
    ));
}

#[test]
fn tailwind_stylesheet_is_read_when_linting_stdin_in_the_configuration_folder() {
    lint_stdin_with_tailwind_stylesheet(
        "tailwind_stylesheet_is_read_when_linting_stdin_in_the_configuration_folder",
        "App.jsx",
    );
}

#[test]
fn tailwind_stylesheet_is_read_when_linting_stdin_in_another_folder() {
    lint_stdin_with_tailwind_stylesheet(
        "tailwind_stylesheet_is_read_when_linting_stdin_in_another_folder",
        "src/App.jsx",
    );
}

#[test]
fn no_tailwind_unknown_classes_reads_stylesheet() {
    let mut console = BufferConsole::default();
    let mut fs = TemporaryFs::new("no_tailwind_unknown_classes_reads_stylesheet");
    fs.create_file(
        "biome.json",
        r#"{
    "html": { "linter": { "enabled": true } },
    "tailwind": { "stylesheet": "./src/app.css" },
    "linter": {
        "rules": {
            "nursery": {
                "noTailwindUnknownClasses": "error"
            }
        }
    }
}"#,
    );
    fs.create_file(
        "src/app.css",
        r#"@import "tailwindcss";
@import "./components.css";

@theme {
    --color-brand: #00f;
}

@utility tap-target {
    min-height: 44px;
}

@utility tab-* {
    tab-size: --value(integer);
}

@custom-variant pointer-fine (@media (pointer: fine));
"#,
    );
    fs.create_file(
        "src/components.css",
        r#".card {
    border: 1px solid;
}
"#,
    );
    // Each class in `a` is known only because of the stylesheet or the file
    // it imports. Tailwind CSS doesn't apply variants to plain CSS classes, so
    // `hover:card` is unknown.
    fs.create_file(
        "src/App.jsx",
        r#"export const a = <div className="bg-brand tap-target tab-4 pointer-fine:flex card" />;
export const b = <div className="bg-brandd hover:card" />;
"#,
    );
    fs.create_file(
        "src/index.html",
        r#"<div class="text-brand card tap-targett"></div>
"#,
    );
    let result = run_cli_with_dyn_fs(
        Box::new(fs.create_os()),
        &mut console,
        Args::from(
            [
                "lint",
                "--only=nursery/noTailwindUnknownClasses",
                fs.cli_path(),
            ]
            .as_slice(),
        ),
    );
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "no_tailwind_unknown_classes_reads_stylesheet",
        fs.create_mem(),
        console,
        result,
    ));
}
