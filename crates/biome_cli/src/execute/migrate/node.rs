use std::process::Command;

use crate::{CliDiagnostic, diagnostics::MigrationDiagnostic};

/// Imports `specifier` using Node's `import()` or node's `require()` and
/// returns the JSONified content of its default export.
///
/// A default export that is a promise, or any object with a `then` method, is awaited.
/// Cyclic references are replaced with `null`.
pub(crate) fn load_config(specifier: &str) -> Result<Resolution, CliDiagnostic> {
    // The scripts read `specifier` from `process.argv` because interpolating it
    // would let a quote in the specifier end the string literal.
    let content_output = Command::new("node")
        .env("NODE_NO_WARNINGS", "1")
        .arg("--eval")
        .arg(format!(
            "{STRINGIFY_FUNCTION} import(process.argv[1]).then((c) => c.default).then((c) => console.log(stringify(c)))"
        ))
        .args(["--", specifier])
        .output();
    match content_output {
        Err(_) => {
            Err(CliDiagnostic::MigrateError(MigrationDiagnostic {
                reason: "The `node` program doesn't exist or cannot be invoked by Biome.\n`node` is invoked to resolve configurations written in JavaScript.\nThis includes shared configurations and plugin configurations imported with `extends`.".to_string()
            }))
        },
        Ok(output) => {
            let path_output = Command::new("node")
                .env("NODE_NO_WARNINGS", "1")
                .arg("--print")
                .arg("require.resolve(process.argv[1])")
                .args(["--", specifier])
                .output();
            let resolved_path = path_output.ok().map_or(String::new(), |path_output| String::from_utf8_lossy(&path_output.stdout).trim().to_string());
            if !output.stderr.is_empty() {
                // Try with `require` before giving up.
                let output2 = Command::new("node")
                    .env("NODE_NO_WARNINGS", "1")
                    .arg("--eval")
                    .arg(format!(
                        "{STRINGIFY_FUNCTION} {PROMISED_DEFAULT_FUNCTION} Promise.resolve(promisedDefault(require(process.argv[1]))).then((c) => console.log(stringify(c)))"
                    ))
                    .args(["--", specifier])
                    .output();
                if let Ok(output2) = output2
                    && output2.stderr.is_empty() {
                        return Ok(Resolution {
                            content: String::from_utf8_lossy(&output2.stdout).to_string(),
                            resolved_path,
                        });
                    }
                let stderr = String::from_utf8_lossy(&output.stderr);
                return Err(CliDiagnostic::MigrateError(MigrationDiagnostic {
                    reason: format!("`node` was invoked to resolve '{specifier}'. This invocation failed with the following error:\n{stderr}")
                }));
            }
            Ok(Resolution {
                content: String::from_utf8_lossy(&output.stdout).to_string(),
                resolved_path,
            })
        }
    }
}

#[derive(Debug)]
pub(crate) struct Resolution {
    /// Resolved path of the file.
    /// May be empty if the resolution failed.
    pub(crate) resolved_path: String,
    /// File content in JSON
    pub(crate) content: String,
}

/// JavaScript function that serializes a value to JSON and replaces cyclic references with `null`.
///
/// It copies the value because frozen and getter-only properties can't be overwritten.
/// `null` and `undefined` throw to trigger the `require()` fallback.
const STRINGIFY_FUNCTION: &str = "function stringify(root) {
    const ancestors = new Set();
    const copies = new Map();
    function copy(key, original) {
        if (ancestors.has(original)) return null;
        let val = original;
        if (val != null && typeof val.toJSON == 'function') val = val.toJSON(key);
        // Functions aren't serializable, and a copied `toJSON` method must not be called again.
        if (typeof val == 'function') return undefined;
        if (val === null || typeof val != 'object') return val;
        // `JSON.stringify` unwraps these objects.
        if (val instanceof String || val instanceof Number || val instanceof Boolean) return val;
        if (ancestors.has(val)) return null;
        if (copies.has(val)) return copies.get(val);
        ancestors.add(original).add(val);
        const result = Array.isArray(val)
            ? Array.from(val, (item, index) => copy(String(index), item))
            : Object.fromEntries(Object.entries(val).map(([k, v]) => [k, copy(k, v)]));
        ancestors.delete(original);
        ancestors.delete(val);
        copies.set(val, result);
        return result;
    }
    if (root == null) throw new TypeError('The configuration is null or undefined');
    return JSON.stringify(copy('', root), null, 2);
}";

/// JavaScript function that returns the default export of an ES module if it is a promise.
/// Any other value is returned unchanged.
///
/// `require()` returns the namespace of an ES module instead of its default export.
const PROMISED_DEFAULT_FUNCTION: &str = "function promisedDefault(exported) {
    const isNamespace = Object.prototype.toString.call(exported) == '[object Module]';
    return isNamespace && typeof exported.default?.then == 'function' ? exported.default : exported;
}";

#[cfg(test)]
mod tests {
    use super::load_config;
    use biome_fs::TemporaryFs;

    /// Loads `source` as an ES module and returns its serialized default export.
    fn load_module(source: &str) -> serde_json::Value {
        // A `data:` URL avoids platform-specific paths in the import specifier.
        let resolution = load_config(&format!("data:text/javascript,{source}"))
            .expect("the configuration should load");
        serde_json::from_str(&resolution.content).expect("the content should be valid JSON")
    }

    #[test]
    fn loads_plain_default_export() {
        assert_eq!(
            load_module(r#"export default [{ rules: { eqeqeq: "error" } }];"#),
            serde_json::json!([{ "rules": { "eqeqeq": "error" } }])
        );
        // Prettier and Stylelint accept the name of a shared configuration.
        assert_eq!(
            load_module(r#"export default "shared-config";"#),
            serde_json::json!("shared-config")
        );
    }

    #[test]
    fn awaits_default_export() {
        let expected = serde_json::json!([{ "rules": { "eqeqeq": "error" } }]);
        for source in [
            r#"export default Promise.resolve([{ rules: { eqeqeq: "error" } }]);"#,
            r#"export default (async () => [{ rules: { eqeqeq: "error" } }])();"#,
            r#"export default { own: 1, then(done) { done([{ rules: { eqeqeq: "error" } }]); } };"#,
        ] {
            assert_eq!(load_module(source), expected, "{source}");
        }
    }

    #[test]
    fn reports_rejected_default_export() {
        let error = load_config(
            r#"data:text/javascript,export default Promise.reject(new Error("broken config"));"#,
        )
        .expect_err("the configuration should not load");
        assert!(format!("{error:?}").contains("broken config"), "{error:?}");
    }

    #[test]
    fn awaits_required_module() {
        let mut fs = TemporaryFs::new("migrate_node_awaits_required_module");
        // `import()` rejects directories, so only `require()` can load this module.
        fs.create_file(
            "config/index.js",
            r#"module.exports = Promise.resolve({ rules: { eqeqeq: "error" } });"#,
        );
        let specifier = format!("{}/config", fs.cli_path()).replace('\\', "/");
        let resolution = load_config(&specifier).expect("the configuration should load");
        let content: serde_json::Value = serde_json::from_str(&resolution.content).unwrap();
        assert_eq!(
            content,
            serde_json::json!({ "rules": { "eqeqeq": "error" } })
        );
    }

    #[test]
    fn rejects_missing_default_export() {
        load_config("data:text/javascript,export const rules = {};")
            .expect_err("a missing default export should not be serialized");
    }

    #[test]
    fn replaces_cycles_with_null() {
        let expected = serde_json::json!([{ "plugins": { "a": { "configs": { "base": { "plugins": { "a": null } } } } } }]);
        for source in [
            // Writable property
            "const a = { configs: { base: { plugins: {} } } }; a.configs.base.plugins.a = a; export default [{ plugins: { a } }];",
            // Getter without a setter
            "const a = { configs: { base: { plugins: { get a() { return a; } } } } }; export default [{ plugins: { a } }];",
            // Frozen object
            "const a = { configs: { base: { plugins: {} } } }; a.configs.base.plugins.a = a; Object.freeze(a.configs.base.plugins); export default [{ plugins: { a } }];",
            // Getters behind a promise
            "const a = { configs: { base: { plugins: { get a() { return a; } } } } }; export default Promise.resolve([{ plugins: { get a() { return a; } } }]);",
        ] {
            assert_eq!(load_module(source), expected, "{source}");
        }
    }

    #[test]
    fn replaces_cycles_through_new_objects() {
        for (source, expected) in [
            (
                "const p = { configs: {} }; p.configs.a = { get plugins() { return { p }; } }; export default [{ plugins: { p } }, p.configs.a];",
                serde_json::json!([
                    { "plugins": { "p": { "configs": { "a": { "plugins": { "p": null } } } } } },
                    { "plugins": { "p": null } }
                ]),
            ),
            (
                "const p = { get recommended() { return { plugins: { p } }; } }; export default [{ plugins: { p } }];",
                serde_json::json!([{ "plugins": { "p": { "recommended": { "plugins": { "p": null } } } } }]),
            ),
            (
                "const o = { toJSON() { return { ...this }; } }; o.self = o; export default o;",
                serde_json::json!({ "self": null }),
            ),
        ] {
            assert_eq!(load_module(source), expected, "{source}");
        }
    }

    #[test]
    fn preserves_json_semantics() {
        assert_eq!(
            load_module(
                r#"export default { date: new Date(0), boxed: new String("a"), re: /a/, list: [undefined, () => {}, , 1], fn() {}, missing: undefined, ["__proto__"]: 1 };"#
            ),
            serde_json::json!({
                "date": "1970-01-01T00:00:00.000Z",
                "boxed": "a",
                "re": {},
                "list": [null, null, null, 1],
                "__proto__": 1
            })
        );
    }

    #[test]
    fn reports_unserializable_promise_of_requirable_module() {
        let mut fs = TemporaryFs::new("migrate_node_unserializable_promise");
        // Depending on its version, Node.js can also load this module with `require()`.
        fs.create_file("config.mjs", "export default Promise.resolve(null);");
        let path = format!("{}/config.mjs", fs.cli_path()).replace('\\', "/");
        load_config(&path).expect_err("a promise of `null` should not be serialized");
    }

    #[test]
    fn preserves_repeated_references() {
        assert_eq!(
            load_module(
                r#"const rules = { eqeqeq: "error" }; export default [{ rules }, { rules }];"#
            ),
            serde_json::json!([
                { "rules": { "eqeqeq": "error" } },
                { "rules": { "eqeqeq": "error" } }
            ])
        );
    }
}
