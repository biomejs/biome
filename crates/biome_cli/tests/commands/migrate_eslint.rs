use crate::TestArgs as Args;
use crate::run_cli;
use crate::snap_test::{SnapshotPayload, assert_cli_snapshot};
use biome_console::BufferConsole;
use biome_fs::MemoryFileSystem;
use camino::Utf8Path;

#[test]
fn migrate_eslint_suppressions() {
    let before = r#"// eslint-disable-next-line no-debugger -- temporary
debugger;
/* eslint-disable-next-line no-console, no-debugger */
console.log("test"); debugger;
// eslint-disable-next-line unknown-rule
debugger;
// eslint-disable-next-line no-debugger --not-a-reason
debugger;
// biome-ignore lint/suspicious/noConsole: existing
// eslint-disable-next-line no-debugger
console.log("test"); debugger;
// eslint-disable no-debugger
debugger;
// eslint-enable no-debugger
const text = "eslint-disable-next-line no-debugger";
const view = <div />;
"#;
    for (name, args) in [
        (
            "suppressions_preview",
            vec!["migrate", "eslint", "--include-suppressions"],
        ),
        (
            "suppressions_write",
            vec!["migrate", "eslint", "--include-suppressions", "--write"],
        ),
        ("suppressions_opt_in", vec!["migrate", "eslint", "--write"]),
    ] {
        let fs = MemoryFileSystem::default();
        fs.insert(
            Utf8Path::new("biome.json").into(),
            br#"{"files":{"includes":["**","!**/ignored.js"]}}"#,
        );
        fs.insert(
            Utf8Path::new(".eslintrc.json").into(),
            br#"{"ignorePatterns":["dist/**"],"rules":{"no-debugger":"error","no-console":"warn"}}"#,
        );
        fs.insert(
            Utf8Path::new(".eslintignore").into(),
            b"ignore-from-file.js\ngenerated-dir/\n",
        );
        fs.insert(Utf8Path::new("src/input.js").into(), before.as_bytes());
        let ignored = b"// eslint-disable-next-line no-debugger\ndebugger;\n";
        fs.insert(Utf8Path::new("src/ignored.js").into(), ignored);
        fs.insert(Utf8Path::new("dist/generated.js").into(), ignored);
        fs.insert(Utf8Path::new("src/ignore-from-file.js").into(), ignored);
        fs.insert(Utf8Path::new("generated-dir/build.js").into(), ignored);
        fs.insert(
            Utf8Path::new("node_modules/dependency/index.js").into(),
            ignored,
        );
        fs.insert(Utf8Path::new("src/input.ts").into(), b"// eslint-disable-next-line @typescript-eslint/no-explicit-any -- external API\nconst value: any = 0;\n");
        let mut console = BufferConsole::default();
        let (fs, result) = run_cli(fs, &mut console, Args::from(args.as_slice()));
        assert!(result.is_ok(), "run_cli returned {result:?}");
        assert_cli_snapshot(SnapshotPayload::new(
            module_path!(),
            name,
            fs,
            console,
            result,
        ));
    }
}

#[test]
fn migrate_eslint_suppressions_ignore_precedence() {
    let source = b"// eslint-disable-next-line no-debugger\ndebugger;\n";
    for (name, package_config, ignore_file) in [
        ("suppressions_package_fallback", false, None),
        (
            "suppressions_package_config",
            true,
            Some(b"!src/input.js\n!.build\n.build/*\n!.build/input.js\n".as_slice()),
        ),
    ] {
        let fs = MemoryFileSystem::default();
        fs.insert(Utf8Path::new("biome.json").into(), b"{}");
        let config =
            r#"{"ignorePatterns":["src/input.js","generated/"],"rules":{"no-debugger":"error"}}"#;
        let package = if package_config {
            format!(r#"{{"eslintConfig":{config},"eslintIgnore":["package-ignored.js"]}}"#)
        } else {
            fs.insert(Utf8Path::new(".eslintrc.json").into(), config.as_bytes());
            r#"{"eslintIgnore":["/package-ignored.js "]}"#.to_string()
        };
        fs.insert(Utf8Path::new("package.json").into(), package.as_bytes());
        if let Some(ignore_file) = ignore_file {
            fs.insert(Utf8Path::new(".eslintignore").into(), ignore_file);
        }
        fs.insert(
            Utf8Path::new("nested/.eslintrc.json").into(),
            br#"{"ignorePatterns":["input.js"]}"#,
        );
        fs.insert(
            Utf8Path::new("package/nested/package.json").into(),
            br#"{"eslintConfig":{"ignorePatterns":["input.js"]}}"#,
        );
        for path in [
            "src/input.js",
            "src/other.js",
            "generated/output.js",
            "PACKAGE-ignored.js",
            ".cache/input.js",
            ".build/input.js",
            ".build/other.js",
            "nested/input.js",
            "package/nested/input.js",
        ] {
            fs.insert(Utf8Path::new(path).into(), source);
        }
        let mut console = BufferConsole::default();
        let (fs, result) = run_cli(
            fs,
            &mut console,
            Args::from(["migrate", "eslint", "--include-suppressions", "--write"].as_slice()),
        );
        assert!(result.is_ok(), "run_cli returned {result:?}");
        assert_cli_snapshot(SnapshotPayload::new(
            module_path!(),
            name,
            fs,
            console,
            result,
        ));
    }
}

#[test]
fn migrate_eslint_suppressions_unsupported_ignore() {
    let fs = MemoryFileSystem::default();
    fs.insert(Utf8Path::new("biome.json").into(), b"{}");
    fs.insert(
        Utf8Path::new(".eslintrc.json").into(),
        br#"{"rules":{"no-debugger":"error"}}"#,
    );
    fs.insert(
        Utf8Path::new(".eslintignore").into(),
        b"dist/file[0-9].js\n",
    );
    fs.insert(
        Utf8Path::new("dist/file0.js").into(),
        b"// eslint-disable-next-line no-debugger\ndebugger;\n",
    );
    let mut console = BufferConsole::default();
    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["migrate", "eslint", "--include-suppressions", "--write"].as_slice()),
    );
    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "suppressions_unsupported_ignore",
        fs,
        console,
        result,
    ));
}

#[test]
fn migrate_eslintrcjson() {
    let biomejson = r#"{ "linter": { "enabled": true } }"#;
    let eslintrc = r##"{
        "ignorePatterns": [
            "**/*.test.js", // trailing comma amd comment
        ],
        "globals": {
            "var1": "writable",
            "var2": "readonly"
        },
        "rules": {
            "dot-notation": 0,
            "default-param-last": "off",
            "eqeqeq": "warn",
            "getter-return": [2,
                // support unknown options
                { "allowImplicit": true }
            ],
            "no-eval": 1,
            "no-extra-label": ["error"]
        },
        "overrides": [{
            "files": ["bin/*.js", "lib/*.js"],
            "excludedFiles": "*.test.js",
            "rules": {
                "eqeqeq": ["off"]
            }
        }],
        "unknownField": "ignored"
    }"##;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8Path::new("biome.json").into(), biomejson.as_bytes());
    fs.insert(Utf8Path::new(".eslintrc.json").into(), eslintrc.as_bytes());

    let mut console = BufferConsole::default();
    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["migrate", "eslint"].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "migrate_eslintrcjson",
        fs,
        console,
        result,
    ));
}

#[test]
fn migrate_eslintrc() {
    let biomejson = r#"{ "linter": { "enabled": true } }"#;
    let eslintrc = r##"{
        "ignorePatterns": [
            "**/*.test.js", // trailing comma amd comment
        ],
        "globals": {
            "var1": "writable",
            "var2": "readonly"
        },
        "rules": {
            "dot-notation": 0,
            "default-param-last": "off",
            "eqeqeq": "warn",
            "getter-return": [2,
                // support unknown options
                { "allowImplicit": true }
            ],
            "no-eval": 1,
            "no-extra-label": ["error"]
        },
        "overrides": [{
            "files": ["bin/*.js", "lib/*.js"],
            "excludedFiles": "*.test.js",
            "rules": {
                "eqeqeq": ["off"]
            }
        }],
        "unknownField": "ignored"
    }"##;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8Path::new("biome.json").into(), biomejson.as_bytes());
    fs.insert(Utf8Path::new(".eslintrc").into(), eslintrc.as_bytes());

    let mut console = BufferConsole::default();
    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["migrate", "eslint"].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "migrate_eslintrc",
        fs,
        console,
        result,
    ));
}

#[test]
fn migrate_eslintrcjson_write() {
    let biomejson = r#"{ "linter": { "enabled": true } }"#;
    let eslintrc = r#"{
        "ignorePatterns": [
            "**/*.test.js", // trailing comma amd comment
        ],
        "globals": {
            "var1": "writable",
            "var2": "readonly"
        },
        "rules": {
            "dot-notation": 0,
            "default-param-last": "off",
            "eqeqeq": "warn",
            "getter-return": [2,
                // support unknown options
                { "allowImplicit": true }
            ],
            "no-eval": 1,
            "no-extra-label": ["error"]
        },
        "overrides": [{
            "files": ["bin/*.js", "lib/*.js"],
            "excludedFiles": "*.test.js",
            "rules": {
                "eqeqeq": ["off"]
            }
        }],
        "unknownField": "ignored"
    }"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8Path::new("biome.json").into(), biomejson.as_bytes());
    fs.insert(Utf8Path::new(".eslintrc.json").into(), eslintrc.as_bytes());

    let mut console = BufferConsole::default();
    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["migrate", "eslint", "--write"].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "migrate_eslintrcjson_write",
        fs,
        console,
        result,
    ));
}

#[test]
fn migrate_eslintrcjson_fix() {
    let biomejson = r#"{ "linter": { "enabled": true } }"#;
    let eslintrc = r#"{
        "ignorePatterns": [
            "**/*.test.js", // trailing comma amd comment
        ],
        "globals": {
            "var1": "writable",
            "var2": "readonly"
        },
        "rules": {
            "dot-notation": 0,
            "default-param-last": "off",
            "eqeqeq": "warn",
            "getter-return": [2,
                // support unknown options
                { "allowImplicit": true }
            ],
            "no-eval": 1,
            "no-extra-label": ["error"]
        },
        "overrides": [{
            "files": ["bin/*.js", "lib/*.js"],
            "excludedFiles": "*.test.js",
            "rules": {
                "eqeqeq": ["off"]
            }
        }],
        "unknownField": "ignored"
    }"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8Path::new("biome.json").into(), biomejson.as_bytes());
    fs.insert(Utf8Path::new(".eslintrc.json").into(), eslintrc.as_bytes());

    let mut console = BufferConsole::default();
    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["migrate", "eslint", "--fix"].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "migrate_eslintrcjson_fix",
        fs,
        console,
        result,
    ));
}

#[test]
fn migrate_eslintrcjson_override_existing_config() {
    let biomejson = r#"{ "linter": { "rules": { "preset": "recommended", "suspicious": { "noDoubleEquals": "error" } } } }"#;
    let eslintrc = r#"{ "rules": { "eqeqeq": "off" } }"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8Path::new("biome.json").into(), biomejson.as_bytes());
    fs.insert(Utf8Path::new(".eslintrc.json").into(), eslintrc.as_bytes());

    let mut console = BufferConsole::default();
    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["migrate", "eslint"].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "migrate_eslintrcjson_override_existing_config",
        fs,
        console,
        result,
    ));
}

#[test]
fn migrate_eslintrcjson_exclude_inspired() {
    let biomejson = r#"{}"#;
    let eslintrc = r#"{ "rules": { "no-else-return": "error" } }"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8Path::new("biome.json").into(), biomejson.as_bytes());
    fs.insert(Utf8Path::new(".eslintrc.json").into(), eslintrc.as_bytes());

    let mut console = BufferConsole::default();
    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["migrate", "eslint"].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "migrate_eslintrcjson_exclude_inspired",
        fs,
        console,
        result,
    ));
}

#[test]
fn migrate_eslintrcjson_include_inspired() {
    let biomejson = r#"{}"#;
    let eslintrc = r#"{ "rules": { "no-else-return": "error" } }"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8Path::new("biome.json").into(), biomejson.as_bytes());
    fs.insert(Utf8Path::new(".eslintrc.json").into(), eslintrc.as_bytes());

    let mut console = BufferConsole::default();
    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["migrate", "eslint", "--include-inspired"].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "migrate_eslintrcjson_include_inspired",
        fs,
        console,
        result,
    ));
}

#[test]
fn migrate_eslintrcjson_rule_options() {
    let biomejson = r#"{ "linter": { "enabled": true } }"#;
    let eslintrc = r#"{
        "rules": {
            "no-restricted-globals": ["error", "event", "fdescribe"],
            "jsx-a11y/aria-role": ["error", {
                "allowedInvalidRoles": ["text"],
                "ignoreNonDOM": true
            }],
            "@typescript-eslint/array-type": ["error", { "default": "generic" }],
            "@typescript-eslint/consistent-type-imports": ["error", { "fixStyle": "inline-type-imports" }],
            "@typescript-eslint/naming-convention": ["error",
                {
                    "selector": "property",
                    "leadingUnderscore": "forbid"
                },
                {
                    "selector": "property",
                    "modifiers": ["private"],
                    "format": ["strictCamelCase"],
                    "leadingUnderscore": "require"
                },
                {
                    "selector": "interface",
                    "prefix": ["I", "IO"]
                },
                {
                    "selector": "enumMember",
                    "format": ["UPPER_CASE"]
                },
                {
                    "selector": "variable",
                    "types": ["boolean"],
                    "format": ["UPPER_CASE"]
                }
            ],
            "unicorn/filename-case": ["error", {
                "cases": {
                    "camelCase": true,
                    "pascalCase": true
                }
            }]
        },
        "overrides": [{
            "files": "default.js",
            "rules": {
                "no-restricted-globals": "error",
                "jsx-a11y/aria-role": "error",
                "@typescript-eslint/array-type": "error",
                "@typescript-eslint/naming-convention": "error",
                "unicorn/filename-case": "error"
            }
        }, {
            "files": ["alternative.js"],
            "rules": {
                "no-restricted-globals": ["error",
                    {
                        "name": "event",
                        "message": "Use local parameter instead."
                    },
                    {
                        "name": "fdescribe",
                        "message": "Do not commit fdescribe. Use describe instead."
                    }
                ],
                "@typescript-eslint/array-type": ["error", { "default": "array" }],
                "@typescript-eslint/naming-convention": ["error",
                    {
                        "selector": "default",
                        "format": ["UPPER_CASE"]
                    }
                ],
                "unicorn/filename-case": ["error", {
                    "case": "kebabCase",
                    "multipleFileExtensions": true
                }]
            }
        }]
    }"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8Path::new("biome.json").into(), biomejson.as_bytes());
    fs.insert(Utf8Path::new(".eslintrc.json").into(), eslintrc.as_bytes());

    let mut console = BufferConsole::default();
    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["migrate", "eslint", "--include-inspired"].as_slice()),
    );

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "migrate_eslintrcjson_rule_options",
        fs,
        console,
        result,
    ));
}

#[test]
fn migrate_eslintrcjson_nursery_rule_options() {
    let biomejson = r#"{ "linter": { "enabled": true } }"#;
    let eslintrc = r#"{
        "rules": {
            "@typescript-eslint/no-base-to-string": ["error", {
                "ignoredTypeNames": ["Error", "CustomStringLike"],
                "checkUnknown": true
            }]
        },
        "overrides": [{
            "files": ["default.ts"],
            "rules": {
                "@typescript-eslint/no-base-to-string": "error"
            }
        }]
    }"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8Path::new("biome.json").into(), biomejson.as_bytes());
    fs.insert(Utf8Path::new(".eslintrc.json").into(), eslintrc.as_bytes());

    let mut console = BufferConsole::default();
    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "migrate",
                "eslint",
                "--include-inspired",
                "--include-nursery",
            ]
            .as_slice(),
        ),
    );

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "migrate_eslintrcjson_nursery_rule_options",
        fs,
        console,
        result,
    ));
}

#[test]
fn migrate_eslintrcjson_class_methods_use_this_options() {
    let biomejson = r#"{ "linter": { "enabled": true } }"#;
    let eslintrc = r##"{
        "rules": {
            "class-methods-use-this": ["error", {
                "exceptMethods": ["render", "#serialize"],
                "enforceForClassFields": false,
                "ignoreOverrideMethods": true,
                "ignoreClassesWithImplements": "public-fields"
            }]
        },
        "overrides": [{
            "files": ["severity-only.js"],
            "rules": {
                "class-methods-use-this": ["warn", {
                    "enforceForClassFields": true
                }]
            }
        }]
    }"##;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8Path::new("biome.json").into(), biomejson.as_bytes());
    fs.insert(Utf8Path::new(".eslintrc.json").into(), eslintrc.as_bytes());

    let mut console = BufferConsole::default();
    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["migrate", "eslint", "--include-nursery"].as_slice()),
    );

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "migrate_eslintrcjson_class_methods_use_this_options",
        fs,
        console,
        result,
    ));
}

#[test]
fn migrate_no_restricted_properties_with_options() {
    let biomejson = r#"{}"#;
    let eslintrc = r#"{
        "rules": {
            "no-restricted-properties": ["error",
                {
                    "object": "require",
                    "property": "ensure",
                    "message": "Use dynamic import() instead."
                },
                {
                    "object": "arguments",
                    "allowProperties": ["length"]
                },
                {
                    "property": "__defineGetter__",
                    "allowObjects": ["Object"]
                }
            ]
        }
    }"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8Path::new("biome.json").into(), biomejson.as_bytes());
    fs.insert(Utf8Path::new(".eslintrc.json").into(), eslintrc.as_bytes());

    let mut console = BufferConsole::default();
    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "migrate",
                "eslint",
                "--include-inspired",
                "--include-nursery",
                "--write",
            ]
            .as_slice(),
        ),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "migrate_no_restricted_properties_with_options",
        fs,
        console,
        result,
    ));
}

#[test]
fn migrate_eslintrcjson_empty() {
    let biomejson = r#"{ "linter": { "enabled": true } }
"#;
    let eslintrc = r#"{}"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8Path::new("biome.json").into(), biomejson.as_bytes());
    fs.insert(Utf8Path::new(".eslintrc.json").into(), eslintrc.as_bytes());

    let mut console = BufferConsole::default();
    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["migrate", "eslint"].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "migrate_eslintrcjson_empty",
        fs,
        console,
        result,
    ));
}

#[test]
fn migrate_eslintrcjson_missing_biomejson() {
    let eslintrc = r#"{}"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8Path::new(".eslintrc.json").into(), eslintrc.as_bytes());

    let mut console = BufferConsole::default();
    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["migrate", "eslint"].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "migrate_eslintrcjson_missing_biomejson",
        fs,
        console,
        result,
    ));
}

#[test]
fn migrate_eslintrcyaml_unsupported() {
    let biomejson = r#"{}"#;
    let eslintrc = "";

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8Path::new("biome.json").into(), biomejson.as_bytes());
    fs.insert(Utf8Path::new(".eslintrc.yaml").into(), eslintrc.as_bytes());

    let mut console = BufferConsole::default();
    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["migrate", "eslint"].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "migrate_eslintrcyaml_unsupported",
        fs,
        console,
        result,
    ));
}

#[test]
fn migrate_eslint_config_packagejson() {
    let biomejson = r#"{ "linter": { "enabled": true } }"#;
    let packagejson = r#"{
        "name": "foo",
        "version": "0.0.0",
        "eslintConfig": {
            "rules": {
                "eqeqeq": "warn"
            }
        },
        "eslintIgnore": ["/dist", "test", "!test/x/**"]
    }"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8Path::new("biome.json").into(), biomejson.as_bytes());
    fs.insert(Utf8Path::new("package.json").into(), packagejson.as_bytes());

    let mut console = BufferConsole::default();
    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["migrate", "eslint"].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "migrate_eslint_config_packagejson",
        fs,
        console,
        result,
    ));
}

#[test]
fn migrate_no_eslint_config_packagejson() {
    let biomejson = r#"{ "linter": { "enabled": true } }"#;
    let packagejson = r#"{
        "name": "foo",
        "version": "0.0.0"
    }"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8Path::new("biome.json").into(), biomejson.as_bytes());
    fs.insert(Utf8Path::new("package.json").into(), packagejson.as_bytes());

    let mut console = BufferConsole::default();
    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["migrate", "eslint"].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "migrate_no_eslint_config_packagejson",
        fs,
        console,
        result,
    ));
}

#[test]
fn migrate_eslintignore() {
    let biomejson = r#"{ "linter": { "enabled": true } }"#;
    let eslintrc = r#"{ "rules": { "eqeqeq": "off" } }"#;
    let eslintignore = r#"
# Comment
/src
*.test.js
**/*.spec.js
test/main.js
"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8Path::new("biome.json").into(), biomejson.as_bytes());
    fs.insert(Utf8Path::new(".eslintrc.json").into(), eslintrc.as_bytes());
    fs.insert(
        Utf8Path::new(".eslintignore").into(),
        eslintignore.as_bytes(),
    );

    let mut console = BufferConsole::default();
    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["migrate", "eslint"].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "migrate_eslintignore",
        fs,
        console,
        result,
    ));
}

#[test]
fn migrate_eslintignore_and_ignore_patterns() {
    let biomejson = r#"{ "linter": { "enabled": true } }"#;
    let eslintrc = r#"{
        "ignorePatterns": ["**/*.spec.js", "!x.spec.js", "/dist"],
        "rules": { "eqeqeq": "off" }
    }"#;
    let eslintignore = r#"*.test.js"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8Path::new("biome.json").into(), biomejson.as_bytes());
    fs.insert(Utf8Path::new(".eslintrc.json").into(), eslintrc.as_bytes());
    fs.insert(
        Utf8Path::new(".eslintignore").into(),
        eslintignore.as_bytes(),
    );

    let mut console = BufferConsole::default();
    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["migrate", "eslint"].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "migrate_eslintignore_and_ignore_patterns",
        fs,
        console,
        result,
    ));
}

#[test]
fn migrate_eslintignore_negated_patterns() {
    let biomejson = r#"{ "linter": { "enabled": true } }"#;
    let eslintrc = r#"{ "rules": { "eqeqeq": "off" } }"#;
    let eslintignore = r#"
a/**
!a/b
"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8Path::new("biome.json").into(), biomejson.as_bytes());
    fs.insert(Utf8Path::new(".eslintrc.json").into(), eslintrc.as_bytes());
    fs.insert(
        Utf8Path::new(".eslintignore").into(),
        eslintignore.as_bytes(),
    );

    let mut console = BufferConsole::default();
    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["migrate", "eslint"].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "migrate_eslintignore_negated_patterns",
        fs,
        console,
        result,
    ));
}

#[test]
fn migrate_eslintrcjson_extended_rules() {
    let biomejson = r#"{ "linter": { "enabled": true } }"#;
    let eslintrc = r#"{
        "rules": {
            "dot-notation": 0,
            "@typescript-eslint/dot-notation": 2,
            "@typescript-eslint/no-dupe-class-members": 2,
            "no-dupe-class-members": 0
        }
    }"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8Path::new("biome.json").into(), biomejson.as_bytes());
    fs.insert(Utf8Path::new(".eslintrc.json").into(), eslintrc.as_bytes());

    let mut console = BufferConsole::default();
    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["migrate", "eslint"].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "migrate_eslintrcjson_extended_rules",
        fs,
        console,
        result,
    ));
}

#[test]
fn migrate_merge_with_overrides() {
    let biomejson = r#"{
        "overrides": [{
            "includes": ["*.js"],
            "linter": { "enabled": false }
        }]
    }"#;
    let eslintrc = r#"{
        "overrides": [{
            "files": ["bin/*.js", "lib/*.js", null],
            "excludedFiles": "*.test.js",
            "rules": {
                "eqeqeq": ["off"]
            }
        }]
    }"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8Path::new("biome.json").into(), biomejson.as_bytes());
    fs.insert(Utf8Path::new(".eslintrc.json").into(), eslintrc.as_bytes());

    let mut console = BufferConsole::default();
    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["migrate", "eslint"].as_slice()),
    );

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "migrate_merge_with_overrides",
        fs,
        console,
        result,
    ));
}

#[test]
fn migrate_rules_covered_by_formatter() {
    let biomejson = r#"{ "linter": { "enabled": true } }"#;
    let eslintrc = r#"{
        "rules": {
            "eol-last": "error",
            "indent": ["error", 2],
        },
    }"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8Path::new("biome.json").into(), biomejson.as_bytes());
    fs.insert(Utf8Path::new(".eslintrc").into(), eslintrc.as_bytes());

    let mut console = BufferConsole::default();
    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["migrate", "eslint"].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "migrate_rules_covered_by_formatter",
        fs,
        console,
        result,
    ));
}

#[test]
fn migrate_one_var_is_inspired() {
    let biomejson = r#"{}"#;
    let eslintrc = r#"{ "rules": { "one-var": "error" } }"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8Path::new("biome.json").into(), biomejson.as_bytes());
    fs.insert(Utf8Path::new(".eslintrc.json").into(), eslintrc.as_bytes());

    let mut console = BufferConsole::default();
    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(["migrate", "eslint"].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "migrate_one_var_is_inspired",
        fs,
        console,
        result,
    ));
}

#[test]
fn migrate_jest_consistent_test_it_no_options() {
    // With both flags and --write, biome.json should get the rule at its default options.
    let biomejson = r#"{}"#;
    let eslintrc = r#"{ "rules": { "jest/consistent-test-it": "error" } }"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8Path::new("biome.json").into(), biomejson.as_bytes());
    fs.insert(Utf8Path::new(".eslintrc.json").into(), eslintrc.as_bytes());

    let mut console = BufferConsole::default();
    let (fs, migrate_result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "migrate",
                "eslint",
                "--include-inspired",
                "--include-nursery",
                "--write",
            ]
            .as_slice(),
        ),
    );

    assert!(
        migrate_result.is_ok(),
        "run_cli returned {migrate_result:?}"
    );

    // rerun with linting to verify the configuration is valid

    let (fs, result) = run_cli(fs, &mut console, Args::from(["lint"].as_slice()));

    assert!(result.is_ok(), "run_cli rerun returned {result:?}");
    let result = migrate_result.followed_by(result);

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "migrate_jest_consistent_test_it_no_options",
        fs,
        console,
        result,
    ));
}

#[test]
fn migrate_jest_consistent_test_it_with_options() {
    // Options from ESLint (fn + withinDescribe) must be preserved in biome.json.
    let biomejson = r#"{}"#;
    let eslintrc = r#"{
        "rules": {
            "jest/consistent-test-it": ["error", {
                "fn": "it",
                "withinDescribe": "test"
            }]
        }
    }"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8Path::new("biome.json").into(), biomejson.as_bytes());
    fs.insert(Utf8Path::new(".eslintrc.json").into(), eslintrc.as_bytes());

    let mut console = BufferConsole::default();
    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "migrate",
                "eslint",
                "--include-inspired",
                "--include-nursery",
                "--write",
            ]
            .as_slice(),
        ),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "migrate_jest_consistent_test_it_with_options",
        fs,
        console,
        result,
    ));
}

#[test]
fn migrate_vitest_consistent_test_it_with_options() {
    // vitest/consistent-test-it maps to the same Biome rule; options must be preserved.
    let biomejson = r#"{}"#;
    let eslintrc = r#"{
        "rules": {
            "vitest/consistent-test-it": ["error", {
                "fn": "it",
                "withinDescribe": "test"
            }]
        }
    }"#;

    let fs = MemoryFileSystem::default();
    fs.insert(Utf8Path::new("biome.json").into(), biomejson.as_bytes());
    fs.insert(Utf8Path::new(".eslintrc.json").into(), eslintrc.as_bytes());

    let mut console = BufferConsole::default();
    let (fs, result) = run_cli(
        fs,
        &mut console,
        Args::from(
            [
                "migrate",
                "eslint",
                "--include-inspired",
                "--include-nursery",
                "--write",
            ]
            .as_slice(),
        ),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");
    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "migrate_vitest_consistent_test_it_with_options",
        fs,
        console,
        result,
    ));
}
