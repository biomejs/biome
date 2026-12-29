# Biome Service

The Biome Service is where we implement the [Workspace](src/workspace.rs).

The workspace is where Biome keeps all internal state of projects, such as open
documents, but also more advanced service data, such as the instances of our
[project layout](../biome_project_layout/) and our
[module graph](../biome_module_graph/).

Note that there are two implementations of the `Workspace` trait:

* [`WorkspaceServer`](src/workspace/server.rs) maintains the state itself, and
  is used both inside the daemon as well as in the CLI when it runs in
  daemonless mode.
* [`WorkspaceClient`](src/workspace/client.rs) is used for creating connections
  to the daemon and communicating with the `WorkspaceServer`.

## Watcher

The [language server](../biome_lsp/src/session.rs) and the
[CLI with `--watch`](../biome_cli/src/runner/mod.rs) both request watched
scans through [`ScanProjectParams::watch`](src/workspace.rs). The
[scanner](src/scanner.rs) sends logical folder paths to the workspace
watcher during the initial scan. The watcher resolves symbolic links and
updates the alias maps in instruction order.

The daemon runs the [workspace watcher](src/scanner/watcher.rs) to keep the
project index in sync with the filesystem. The CLI has its own
[watcher](../biome_cli/src/runner/impls/watchers/default.rs) that monitors
the command's input paths and reruns the command on changed files.

### Debugging

To debug CLI watch mode, run `cargo run --bin=biome -- lint --watch <path>`
and edit a file under the watched path.

To debug the workspace watcher, use the VS Code or Zed extension, or
run the CLI against the daemon.

1. Start the daemon using `cargo run --bin=biome -- start`. Note there won't be
   much output to inspect, but the daemon will write its logs in your
   [cache folder](../biome_fs/src/utils.rs).
2. Run `cargo run --bin=biome -- lint --use-server --watch --only=suspicious/noImportCycles <path>`.
   `--use-server` connects to the daemon and `--watch` requests a watched scan.
   Selecting `noImportCycles` triggers a project scan so the daemon watches
   every folder the scanner traverses.
3. Edit an import in a JavaScript file under the watched path.

### Tests

See the [workspace watcher tests](src/scanner/watcher.tests.rs),
[CLI watch mode tests](../biome_cli/tests/cases/watcher.rs), and
[end-to-end LSP tests](../biome_lsp/src/server.tests.rs).

## Add a new language to the Workspace

New languages must be added via [Rust features](https://doc.rust-lang.org/cargo/reference/features.html). This keeps the
core lean because `biome_service` is used by the CLI, LSP, WASM bindings, tests, codegen, benchmarks, and helper crates.

Language features **must opt in**. A language feature must use the `lang_*` prefix, for example `lang_yaml`.
When the language is ready to ship, enable that feature from the entry points that should expose it, such as `biome_cli`,
`biome_lsp`, and `biome_wasm`.

`biome_languages` owns file source detection and the `DocumentFileSource` variants. Add the language feature there first:

```toml
lang_yaml = []
```

Then gate the source module, re-export, enum variant, conversion, and path/extension/language-id detection in
`biome_languages/src/lib.rs` behind `#[cfg(feature = "lang_yaml")]`.

`biome_service` must have a feature with the same name. That feature must enable the corresponding `biome_languages`
feature and every optional crate the service handler needs:

```toml
lang_yaml = [
  "biome_configuration/lang_yaml",
  "biome_languages/lang_yaml",
  "dep:biome_yaml_formatter",
  "dep:biome_yaml_parser",
  "dep:biome_yaml_syntax",
]
```

The service feature must also gate the language handler fields, initialization, modules, imports, and
`DocumentFileSource` match arms in `file_handlers/mod.rs`.

Keep `biome_languages/lang_*` and `biome_service/lang_*` aligned. Cargo features are scoped per package, so enabling
`biome_languages/lang_yaml` does not enable `biome_service/lang_yaml`. If any normal dependency enables
`biome_languages/lang_yaml` while `biome_service/lang_yaml` is off, `DocumentFileSource::Yaml(_)` exists but the service
handler match arm is compiled out, causing non-exhaustive matches.

Do not enable `biome_languages/lang_*` from parser, formatter, syntax, or analyzer crates unless their normal library code
really needs `DocumentFileSource` or file source detection. If only tests need those APIs, put `biome_languages` in
`[dev-dependencies]` with the language feature.

If schema generation exposes a `DocumentFileSource` variant through `biome_languages/schema`, make sure
`biome_service/schema` also enables the matching `biome_service/lang_*` feature. Otherwise `just gen-schema` can compile
`biome_languages` with the enum variant while compiling `biome_service` without the handler.

Other crates may need forwarding features, depending on the language:

```toml
# biome_configuration_macros, when the language has analyzer/configuration macro support
lang_yaml = ["dep:biome_yaml_analyze", "dep:biome_yaml_syntax"]

# biome_configuration
lang_yaml = ["biome_configuration_macros/lang_yaml"]

# biome_test_utils or other helper crates
lang_yaml = ["biome_service/lang_yaml"]
```
