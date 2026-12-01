//! Flat configurations choose the name of each plugin, such as `plugins: { ts: plugin }`.
//! This module finds the conventional names of rules, so that they are recognized.

use biome_deserialize::{
    Deserializable, DeserializableType, DeserializableTypes, DeserializableValue,
    DeserializationContext, DeserializationVisitor, MapMembers,
};
use biome_deserialize_macros::Deserializable;
use biome_rowan::TextRange;
use rustc_hash::{FxHashMap, FxHashSet};
use std::borrow::Cow;

/// Maps reported names and package names to the conventional names of plugins that Biome knows.
const PLUGIN_NAMES: &[(&str, &str)] = &[
    ("@convex-dev/eslint-plugin", "@convex-dev"),
    ("@e18e/eslint-plugin", "e18e"),
    ("e18e", "e18e"),
    ("@eslint-react/eslint-plugin", "@eslint-react"),
    ("@eslint/css", "css"),
    ("@eslint/json", "json"),
    ("@eslint/markdown", "markdown"),
    ("@graphql-eslint/eslint-plugin", "@graphql-eslint"),
    ("@html-eslint/eslint-plugin", "@html-eslint"),
    ("@mysticatea/eslint-plugin", "@mysticatea"),
    ("@next/eslint-plugin-next", "@next/next"),
    ("@react-native/eslint-plugin", "@react-native"),
    ("@shadcn/lint", "shadcn"),
    ("shadcn", "shadcn"),
    ("@stylistic/eslint-plugin", "@stylistic"),
    ("@tanstack/eslint-plugin-query", "@tanstack/query"),
    ("@typescript-eslint/eslint-plugin", "@typescript-eslint"),
    ("@vitest/eslint-plugin", "vitest"),
    ("eslint-plugin-vitest", "vitest"),
    ("vitest", "vitest"),
    ("eslint-plugin-astro", "astro"),
    ("eslint-plugin-barrel-files", "barrel-files"),
    ("better-tailwindcss", "better-tailwindcss"),
    ("eslint-plugin-better-tailwindcss", "better-tailwindcss"),
    ("eslint-plugin-drizzle", "drizzle"),
    ("eslint-plugin-import", "import"),
    ("eslint-plugin-import-access", "import-access"),
    ("eslint-plugin-jest", "jest"),
    ("eslint-plugin-jsdoc", "jsdoc"),
    ("eslint-plugin-jsx-a11y", "jsx-a11y"),
    ("eslint-plugin-n", "n"),
    ("eslint-plugin-no-secrets", "no-secrets"),
    ("eslint-plugin-package-json", "package-json"),
    (
        "eslint-plugin-package-json-dependencies",
        "package-json-dependencies",
    ),
    ("eslint-plugin-perfectionist", "perfectionist"),
    ("eslint-plugin-playwright", "playwright"),
    ("eslint-plugin-promise", "promise"),
    ("eslint-plugin-qwik", "qwik"),
    ("eslint-plugin-react", "react"),
    ("eslint-plugin-react-dom", "react-dom"),
    ("eslint-plugin-react-hooks", "react-hooks"),
    ("eslint-plugin-react-jsx", "react-jsx"),
    (
        "eslint-plugin-react-naming-convention",
        "react-naming-convention",
    ),
    ("eslint-plugin-react-native", "react-native"),
    (
        "eslint-plugin-react-prefer-function-component",
        "react-prefer-function-component",
    ),
    ("eslint-plugin-react-refresh", "react-refresh"),
    ("eslint-plugin-react-rsc", "react-rsc"),
    ("eslint-plugin-react-x", "@eslint-react"),
    ("eslint-plugin-regexp", "regexp"),
    ("eslint-plugin-solid", "solid"),
    ("eslint-plugin-sonarjs", "sonarjs"),
    ("eslint-plugin-svelte", "svelte"),
    ("eslint-plugin-tailwindcss", "tailwindcss"),
    ("eslint-plugin-turbo", "turbo"),
    ("eslint-plugin-typescript-sort-keys", "typescript-sort-keys"),
    ("eslint-plugin-unicorn", "unicorn"),
    ("eslint-plugin-unused-imports", "unused-imports"),
    ("unused-imports", "unused-imports"),
    ("eslint-plugin-vue", "vue"),
    ("eslint-plugin-yml", "yml"),
];

/// Maps prefixes of documentation URLs to the conventional names of plugins.
const DOCUMENTATION_URLS: &[(&str, &str)] = &[
    ("https://docs.convex.dev/eslint", "@convex-dev"),
    ("https://eslint-plugin-package-json.dev/", "package-json"),
    ("https://eslint-react.xyz/", "@eslint-react"),
    ("https://eslint.style/", "@stylistic"),
    ("https://eslint.vuejs.org/", "vue"),
    ("https://github.com/eslint/css/", "css"),
    ("https://github.com/eslint/json/", "json"),
    ("https://github.com/eslint/markdown/", "markdown"),
    (
        "https://github.com/facebook/react/issues/14920",
        "react-hooks",
    ),
    (
        "https://github.com/mysticatea/eslint-plugin/",
        "@mysticatea",
    ),
    ("https://github.com/shadcn-ui/lint/", "shadcn"),
    ("https://html-eslint.org/", "@html-eslint"),
    ("https://nextjs.org/docs/messages/", "@next/next"),
    ("https://perfectionist.dev/", "perfectionist"),
    ("https://qwik.dev/docs/advanced/", "qwik"),
    ("https://reactjs.org/docs/hooks-rules", "react-hooks"),
    ("https://tanstack.com/query/", "@tanstack/query"),
    ("https://the-guild.dev/graphql/eslint/", "@graphql-eslint"),
    ("https://typescript-eslint.io/", "@typescript-eslint"),
];

fn name_from_package(package: &str) -> Option<&'static str> {
    PLUGIN_NAMES
        .iter()
        .find_map(|(key, name)| (*key == package).then_some(*name))
}

/// Returns `true` if `alias` is a conventional name of the plugin `name`.
fn is_conventional_name(name: &str, alias: &str) -> bool {
    // `eslint-plugin-react-x` is used under both names.
    alias == name || (name == "@eslint-react" && alias == "react-x")
}

/// Returns another conventional name for which the migration of a rule collides.
fn colliding_name(name: &str, rule_name: &str) -> Option<&'static str> {
    match (name, rule_name) {
        ("@eslint-react", _) => Some("react-x"),
        ("vitest", "consistent-test-it") => Some("jest"),
        ("jest", "consistent-test-it") => Some("vitest"),
        _ => None,
    }
}

/// Returns `true` if the rules of the plugin `name` can be documented as rules of `documented`.
fn shares_documentation(name: &str, documented: &str) -> bool {
    // The packages of `eslint-react` share a website, and contain rules of `react-hooks`.
    name == documented
        || (matches!(
            name,
            "@eslint-react" | "react-dom" | "react-jsx" | "react-naming-convention" | "react-rsc"
        ) && matches!(documented, "@eslint-react" | "react-hooks"))
}

/// Splits a rule identifier into a plugin name and a rule name, like ESLint does.
///
/// Only plugin names that start with `@` can contain a slash: `@next/next/no-img-element` belongs
/// to `@next/next`, and `node/prefer-global/process` belongs to `node`.
fn split_rule_id(rule_id: &str) -> Option<(&str, &str)> {
    if rule_id.starts_with('@') {
        rule_id.rsplit_once('/')
    } else {
        rule_id.split_once('/')
    }
}

/// Plugins that a configuration object defines, and identifiers of the rules that it configures.
#[derive(Debug, Default)]
pub(crate) struct ObjectPlugins {
    plugins: FxHashMap<Box<str>, Plugin>,
    rule_ids: FxHashSet<Box<str>>,
}

impl Deserializable for ObjectPlugins {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        let object = LenientMap::<ConfigObject>::deserialize(ctx, value, name)?;
        let ConfigObject { plugins, rules } = object.0.unwrap_or_default();
        Some(Self {
            plugins: plugins
                .0
                .unwrap_or_default()
                .into_iter()
                // Cyclic references are loaded as `null`.
                .filter_map(|(alias, plugin)| Some((alias, plugin.0?)))
                .collect(),
            rule_ids: rules.0.unwrap_or_default().0,
        })
    }
}

/// Plugins that the rules of a configuration object can refer to.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PluginScope<'a> {
    object: &'a ObjectPlugins,
    all: &'a [ObjectPlugins],
}

impl<'a> PluginScope<'a> {
    /// Creates the scope of `object`, which is one of `all` objects of the configuration.
    pub(crate) fn new(object: &'a ObjectPlugins, all: &'a [ObjectPlugins]) -> Self {
        Self { object, all }
    }

    /// Returns `rule_id` with the conventional name of its plugin.
    ///
    /// It is unchanged if the plugin isn't identified, or if the configuration already uses the
    /// resulting identifier. Otherwise, one rule could discard the other.
    pub(crate) fn conventional_rule_id<'r>(&self, rule_id: &'r str) -> Cow<'r, str> {
        if let Some((alias, rule_name)) = split_rule_id(rule_id)
            && let Some(name) = self.plugin_name(alias, rule_name)
            && !is_conventional_name(name, alias)
        {
            let result = format!("{name}/{rule_name}");
            let other = colliding_name(name, rule_name).map(|name| format!("{name}/{rule_name}"));
            let mut rule_ids = self.all.iter().map(|object| &object.rule_ids);
            let is_used = rule_ids.any(|rule_ids| {
                rule_ids.contains(result.as_str())
                    || other
                        .as_deref()
                        .is_some_and(|other| rule_ids.contains(other))
            });
            if !is_used {
                return Cow::Owned(result);
            }
        }
        Cow::Borrowed(rule_id)
    }

    /// Returns the conventional name of the plugin that `alias` designates for a rule.
    ///
    /// If the object doesn't define `alias`, then all other definitions must agree.
    fn plugin_name(&self, alias: &str, rule_name: &str) -> Option<&'static str> {
        if let Some(plugin) = self.object.plugins.get(alias) {
            return plugin.conventional_name(rule_name);
        }
        let mut names = self
            .all
            .iter()
            .filter_map(|object| object.plugins.get(alias))
            .map(|plugin| plugin.conventional_name(rule_name));
        let name = names.next()??;
        names.all(|other| other == Some(name)).then_some(name)
    }
}

#[derive(Debug, Default, Deserializable)]
#[deserializable(unknown_fields = "allow")]
struct ConfigObject {
    plugins: LenientMap<FxHashMap<Box<str>, LenientMap<Plugin>>>,
    rules: LenientMap<MapKeys>,
}

#[derive(Debug, Default, Deserializable)]
#[deserializable(unknown_fields = "allow")]
struct Plugin {
    meta: LenientMap<PluginMeta>,
    rules: LenientMap<FxHashMap<Box<str>, LenientMap<PluginRule>>>,
}

#[derive(Debug, Default, Deserializable)]
#[deserializable(unknown_fields = "allow")]
struct PluginMeta {
    name: LenientStr,
}

#[derive(Debug, Default, Deserializable)]
#[deserializable(unknown_fields = "allow")]
struct PluginRule {
    meta: LenientMap<PluginRuleMeta>,
}

#[derive(Debug, Default, Deserializable)]
#[deserializable(unknown_fields = "allow")]
struct PluginRuleMeta {
    docs: LenientMap<PluginRuleDocs>,
}

#[derive(Debug, Default, Deserializable)]
#[deserializable(unknown_fields = "allow")]
struct PluginRuleDocs {
    url: LenientStr,
}

impl Plugin {
    /// Returns the conventional name of the plugin that a rule comes from.
    ///
    /// A plugin can bundle rules of other plugins. A rule comes from the plugin with the reported
    /// name, unless its documentation designates another one. Without a reported name, only the
    /// documentation identifies the rule.
    fn conventional_name(&self, rule_name: &str) -> Option<&'static str> {
        let documented = self
            .rule_url(rule_name)
            .map_or(DocumentedPlugin::Unspecified, DocumentedPlugin::from_url);
        let Some(reported) = self.meta.0.as_ref().and_then(|meta| meta.name.0.as_deref()) else {
            return match documented {
                DocumentedPlugin::Known(name) => Some(name),
                DocumentedPlugin::Unknown | DocumentedPlugin::Unspecified => None,
            };
        };
        let reported = name_from_package(reported)?;
        match documented {
            DocumentedPlugin::Known(name) => {
                shares_documentation(reported, name).then_some(reported)
            }
            DocumentedPlugin::Unknown => None,
            DocumentedPlugin::Unspecified => Some(reported),
        }
    }

    fn rule_url(&self, rule_name: &str) -> Option<&str> {
        let rule = self.rules.0.as_ref()?.get(rule_name)?.0.as_ref()?;
        rule.meta.0.as_ref()?.docs.0.as_ref()?.url.0.as_deref()
    }
}

/// Plugin that the documentation of a rule designates.
enum DocumentedPlugin {
    Known(&'static str),
    /// ESLint itself, or a package that isn't in [PLUGIN_NAMES].
    Unknown,
    Unspecified,
}

impl DocumentedPlugin {
    /// Identifies a plugin by the prefix of `url`, or by a package name in its path.
    fn from_url(url: &str) -> Self {
        let known = DOCUMENTATION_URLS
            .iter()
            .find_map(|(prefix, name)| url.starts_with(prefix).then_some(*name));
        if let Some(name) = known {
            return Self::Known(name);
        }
        if url.starts_with("https://eslint.org/") {
            return Self::Unknown;
        }
        // The first segments are the scheme and the host.
        match url
            .split(['/', '?', '#'])
            .skip(3)
            .find(|segment| segment.starts_with("eslint-plugin-"))
        {
            Some(package) => name_from_package(package).map_or(Self::Unknown, Self::Known),
            None => Self::Unspecified,
        }
    }
}

/// Keys of a map.
#[derive(Debug, Default)]
struct MapKeys(FxHashSet<Box<str>>);

impl Deserializable for MapKeys {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        struct Visitor;
        impl<S> DeserializationVisitor<S> for Visitor {
            type Output = MapKeys;
            const EXPECTED_TYPE: DeserializableTypes = DeserializableTypes::MAP;
            fn visit_map(
                self,
                ctx: &mut dyn DeserializationContext<State = S>,
                members: &mut MapMembers<'_, S>,
                _range: TextRange,
                _name: &str,
            ) -> Option<Self::Output> {
                Some(MapKeys(
                    members
                        .flatten()
                        .filter_map(|(key, _)| Deserializable::deserialize(ctx, &key, ""))
                        .collect(),
                ))
            }
        }
        value.deserialize(ctx, Visitor, name)
    }
}

/// A map, or `None` for any other type. Users can't fix the content of a plugin, so a mismatch
/// isn't reported.
#[derive(Debug)]
struct LenientMap<T>(Option<T>);

impl<T> Default for LenientMap<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T: Deserializable> Deserializable for LenientMap<T> {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        Some(Self(
            if value.visitable_type(ctx) == Some(DeserializableType::Map) {
                T::deserialize(ctx, value, name)
            } else {
                None
            },
        ))
    }
}

/// The string counterpart of [LenientMap].
#[derive(Debug, Default)]
struct LenientStr(Option<Box<str>>);

impl Deserializable for LenientStr {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        Some(Self(
            if value.visitable_type(ctx) == Some(DeserializableType::Str) {
                Box::<str>::deserialize(ctx, value, name)
            } else {
                None
            },
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::execute::migrate::eslint_eslint::{FlatConfigData, Rule, RuleConf};
    use biome_deserialize::json::deserialize_from_json_str;
    use biome_json_parser::JsonParserOptions;
    use std::collections::BTreeSet;

    fn load(config: &str) -> FlatConfigData {
        let (data, diagnostics) =
            deserialize_from_json_str::<FlatConfigData>(config, JsonParserOptions::default(), "")
                .consume();
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        data.expect("the configuration should be deserialized")
    }

    /// Returns the sorted rule names of each configuration object.
    fn rule_names(config: &str) -> Vec<Vec<String>> {
        load(config)
            .0
            .iter()
            .map(|object| {
                let mut names: Vec<_> = object
                    .rules
                    .iter()
                    .flat_map(|rules| rules.iter())
                    .map(|rule| rule.name().to_string())
                    .collect();
                names.sort();
                names
            })
            .collect()
    }

    #[test]
    fn splits_rule_ids_like_eslint() {
        for (rule_id, expected) in [
            ("eqeqeq", None),
            ("ts/no-shadow", Some(("ts", "no-shadow"))),
            (
                "node/prefer-global/process",
                Some(("node", "prefer-global/process")),
            ),
            (
                "@next/next/no-img-element",
                Some(("@next/next", "no-img-element")),
            ),
            ("@stylistic/indent", Some(("@stylistic", "indent"))),
        ] {
            assert_eq!(split_rule_id(rule_id), expected, "{rule_id}");
        }
    }

    #[test]
    fn identifies_plugins() {
        for (plugin, expected) in [
            (
                r#"{ "meta": { "name": "@typescript-eslint/eslint-plugin" } }"#,
                "@typescript-eslint/r",
            ),
            (r#"{ "meta": { "name": "eslint-plugin-n" } }"#, "n/r"),
            (r#"{ "meta": { "name": "vitest" } }"#, "vitest/r"),
            (
                r#"{ "meta": { "name": "@next/eslint-plugin-next" } }"#,
                "@next/next/r",
            ),
            // The packages `eslint-plugin-json` and `@eslint/json` are unrelated.
            (r#"{ "meta": { "name": "@eslint/json" } }"#, "json/r"),
            (r#"{ "meta": { "name": "eslint-plugin-json" } }"#, "alias/r"),
            // Plugins that report no name
            (
                r#"{ "rules": { "r": { "meta": { "docs": { "url": "https://eslint.style/rules/js/r" } } } } }"#,
                "@stylistic/r",
            ),
            (
                r#"{ "rules": { "r": { "meta": { "docs": { "url": "https://github.com/jest-community/eslint-plugin-jest/blob/v28/docs/rules/r.md" } } }, "s": {} } }"#,
                "jest/r",
            ),
            // The reported name takes precedence over the documentation.
            (
                r#"{ "meta": { "name": "company" }, "rules": { "r": { "meta": { "docs": { "url": "https://eslint.style/rules/js/r" } } } } }"#,
                "alias/r",
            ),
            // Unexpected content is ignored.
            ("{}", "alias/r"),
            ("null", "alias/r"),
            (r#""plugin""#, "alias/r"),
            (r#"{ "meta": [], "rules": 1 }"#, "alias/r"),
            (
                r#"{ "meta": { "name": 1 }, "rules": { "r": null, "s": { "meta": { "docs": { "url": false } } } } }"#,
                "alias/r",
            ),
        ] {
            let config = format!(
                r#"[{{ "plugins": {{ "alias": {plugin} }}, "rules": {{ "alias/r": "error" }} }}]"#
            );
            assert_eq!(rule_names(&config), [[expected]], "{plugin}");
        }
    }

    #[test]
    fn keeps_unidentified_names() {
        // `import-x` has no Biome equivalent, but Biome supports `import`.
        assert_eq!(
            rule_names(
                r#"[{ "plugins": { "import": { "meta": { "name": "eslint-plugin-import-x" } } }, "rules": { "import/first": 2, "eqeqeq": 2, "vue/no-dupe-keys": 2 } }]"#
            ),
            [["eqeqeq", "import/first", "vue/no-dupe-keys"]]
        );
    }

    #[test]
    fn resolves_names_across_objects() {
        const TS: &str = r#"{ "meta": { "name": "@typescript-eslint/eslint-plugin" } }"#;
        const N: &str = r#"{ "meta": { "name": "eslint-plugin-n" } }"#;
        for (config, expected) in [
            // A plugin applies to the rules of other objects, regardless of their order.
            (
                format!(
                    r#"[{{ "rules": {{ "a/r": 2 }} }}, {{ "plugins": {{ "a": {TS} }} }}, {{ "rules": {{ "a/r": 2 }} }}]"#
                ),
                vec![
                    vec!["@typescript-eslint/r"],
                    vec![],
                    vec!["@typescript-eslint/r"],
                ],
            ),
            // A name that designates several plugins is only resolved by the objects that define it.
            (
                format!(
                    r#"[{{ "files": ["a"], "plugins": {{ "a": {TS} }}, "rules": {{ "a/r": 2 }} }}, {{ "files": ["b"], "plugins": {{ "a": {N} }}, "rules": {{ "a/r": 2 }} }}, {{ "rules": {{ "a/r": 2 }} }}]"#
                ),
                vec![vec!["@typescript-eslint/r"], vec!["n/r"], vec!["a/r"]],
            ),
            // An unidentified plugin isn't confused with a plugin of another object.
            (
                format!(
                    r#"[{{ "files": ["a"], "plugins": {{ "a": {TS} }} }}, {{ "files": ["b"], "plugins": {{ "a": {{}} }}, "rules": {{ "a/r": 2 }} }}, {{ "rules": {{ "a/r": 2 }} }}]"#
                ),
                vec![vec![], vec!["a/r"], vec!["a/r"]],
            ),
            // The loader replaces cyclic references with `null`.
            (
                format!(
                    r#"[{{ "plugins": {{ "a": {TS} }} }}, {{ "plugins": {{ "a": null }}, "rules": {{ "a/r": 2 }} }}]"#
                ),
                vec![vec![], vec!["@typescript-eslint/r"]],
            ),
        ] {
            assert_eq!(rule_names(&config), expected, "{config}");
        }
    }

    #[test]
    fn deserializes_options_of_renamed_rules() {
        let config = load(
            r#"[{ "plugins": { "ts": { "meta": { "name": "@typescript-eslint/eslint-plugin" } } }, "rules": { "ts/no-unused-vars": ["error", { "ignoreRestSiblings": true }] } }]"#,
        );
        let rules = config.0[0].rules.as_ref().unwrap();
        assert!(
            rules
                .iter()
                .any(|rule| matches!(rule, Rule::TypeScriptNoUnusedVars(RuleConf::Option(..)))),
            "{rules:?}"
        );
    }

    #[test]
    fn ignores_null_properties() {
        let config = load(r#"[{ "plugins": null, "languageOptions": null, "rules": null }]"#);
        assert!(config.0[0].language_options.is_none());
        assert!(config.0[0].rules.is_none());
    }

    /// Returns the rule names of a configuration that registers `plugin` as `alias`.
    fn aliased_rule_names(alias: &str, plugin: &str, rules: &[&str]) -> Vec<String> {
        let rules: Vec<_> = rules
            .iter()
            .map(|rule| format!(r#""{alias}/{rule}": 2"#))
            .collect();
        let rules = rules.join(", ");
        rule_names(&format!(
            r#"[{{ "plugins": {{ "{alias}": {plugin} }}, "rules": {{ {rules} }} }}]"#
        ))
        .concat()
    }

    #[test]
    fn attributes_rules_of_bundles_individually() {
        const RULES: &str = r#""rules": {
            "own": { "meta": { "docs": { "url": "https://github.com/vitest-dev/eslint-plugin-vitest/blob/main/docs/rules/own.md" } } },
            "site": { "meta": { "docs": { "url": "https://example.com/site" } } },
            "foreign": { "meta": { "docs": { "url": "https://eslint.style/rules/foreign" } } },
            "core": { "meta": { "docs": { "url": "https://eslint.org/docs/latest/rules/core" } } },
            "react": { "meta": { "docs": { "url": "https://eslint-react.xyz/docs/rules/react" } } },
            "unknown": { "meta": { "docs": { "url": "https://github.com/levibuzolic/eslint-plugin-no-only-tests" } } },
            "local": {}
        }"#;
        const NAMES: &[&str] = &[
            "own", "site", "foreign", "core", "react", "unknown", "local",
        ];
        assert_eq!(
            aliased_rule_names(
                "test",
                &format!(r#"{{ "meta": {{ "name": "vitest" }}, {RULES} }}"#),
                NAMES
            ),
            [
                "test/core",
                "test/foreign",
                "test/react",
                "test/unknown",
                "vitest/local",
                "vitest/own",
                "vitest/site"
            ]
        );
        assert_eq!(
            aliased_rule_names("test", &format!("{{ {RULES} }}"), NAMES),
            [
                "@eslint-react/react",
                "@stylistic/foreign",
                "test/core",
                "test/local",
                "test/site",
                "test/unknown",
                "vitest/own"
            ]
        );
    }

    #[test]
    fn identifies_plugins_by_documentation() {
        for (url, expected) in [
            ("https://nextjs.org/docs/messages/r", "@next/next/r"),
            (
                "https://the-guild.dev/graphql/eslint/rules/r",
                "@graphql-eslint/r",
            ),
            ("https://qwik.dev/docs/advanced/eslint/#r", "qwik/r"),
            ("https://reactjs.org/docs/hooks-rules.html", "react-hooks/r"),
            (
                "https://tanstack.com/query/v4/docs/eslint/r",
                "@tanstack/query/r",
            ),
            (
                "https://github.com/mysticatea/eslint-plugin/blob/v13.0.0/docs/rules/r.md",
                "@mysticatea/r",
            ),
            ("https://eslint.org/docs/latest/rules/r", "a/r"),
            (
                "https://github.com/facebook/react/issues/14920",
                "react-hooks/r",
            ),
            ("https://github.com/facebook/react/issues/1", "a/r"),
            ("https://nextjs.org/blog", "a/r"),
            ("https://eslint.style.example.com/r", "a/r"),
            (
                "https://sveltejs.github.io/eslint-plugin-svelte/rules/@typescript-eslint/r/",
                "svelte/r",
            ),
            ("../../docs/rules/r.md", "a/r"),
            ("", "a/r"),
        ] {
            let plugin = format!(
                r#"{{ "rules": {{ "r": {{ "meta": {{ "docs": {{ "url": "{url}" }} }} }} }} }}"#
            );
            assert_eq!(
                aliased_rule_names("a", &plugin, &["r"]),
                [expected],
                "{url}"
            );
        }
    }

    #[test]
    fn resolves_sub_plugins() {
        for (alias, package, expected) in [
            (
                "@eslint-react/dom",
                "eslint-plugin-react-dom",
                "react-dom/r",
            ),
            (
                "@eslint-react/naming-convention",
                "eslint-plugin-react-naming-convention",
                "react-naming-convention/r",
            ),
        ] {
            for url in [
                "https://eslint-react.xyz/docs/rules/r",
                // `eslint-react` also contains rules of `eslint-plugin-react-hooks`.
                "https://github.com/facebook/react/issues/14920",
            ] {
                let plugin = format!(
                    r#"{{ "meta": {{ "name": "{package}" }}, "rules": {{ "r": {{ "meta": {{ "docs": {{ "url": "{url}" }} }} }} }} }}"#
                );
                assert_eq!(
                    aliased_rule_names(alias, &plugin, &["r"]),
                    [expected],
                    "{alias} {url}"
                );
            }
        }
    }

    #[test]
    fn prefers_equivalent_conventional_names() {
        for (package, aliased, conventional) in [
            (
                "eslint-plugin-react-x",
                "a/no-missing-key",
                "react-x/no-missing-key",
            ),
            ("vitest", "a/consistent-test-it", "jest/consistent-test-it"),
            (
                "eslint-plugin-jest",
                "a/consistent-test-it",
                "vitest/consistent-test-it",
            ),
        ] {
            let config = format!(
                r#"[{{ "plugins": {{ "a": {{ "meta": {{ "name": "{package}" }} }} }}, "rules": {{ "{aliased}": "off" }} }}, {{ "rules": {{ "{conventional}": "error" }} }}]"#
            );
            assert_eq!(rule_names(&config)[0], [aliased], "{config}");
        }
    }

    #[test]
    fn keeps_conventional_names_of_shared_packages() {
        // The presets of `@eslint-react` register `eslint-plugin-react-x` under their own name.
        let plugin = r#"{ "meta": { "name": "eslint-plugin-react-x" } }"#;
        for (alias, expected) in [
            ("@eslint-react", "@eslint-react/r"),
            ("react-x", "react-x/r"),
            ("react", "@eslint-react/r"),
        ] {
            assert_eq!(
                aliased_rule_names(alias, plugin, &["r"]),
                [expected],
                "{alias}"
            );
        }
    }

    #[test]
    fn prefers_rules_with_conventional_names() {
        const PLUGINS: &str =
            r#""plugins": { "ts": { "meta": { "name": "@typescript-eslint/eslint-plugin" } } }"#;
        const ALIASED: &str = r#""ts/no-unused-vars": "off""#;
        const CONVENTIONAL: &str =
            r#""@typescript-eslint/no-unused-vars": ["error", { "ignoreRestSiblings": true }]"#;
        for config in [
            format!("[{{ {PLUGINS}, \"rules\": {{ {ALIASED}, {CONVENTIONAL} }} }}]"),
            format!("[{{ {PLUGINS}, \"rules\": {{ {CONVENTIONAL}, {ALIASED} }} }}]"),
            format!(
                "[{{ {PLUGINS}, \"rules\": {{ {ALIASED} }} }}, {{ \"rules\": {{ {CONVENTIONAL} }} }}]"
            ),
            format!(
                "[{{ {PLUGINS}, \"rules\": {{ {CONVENTIONAL} }} }}, {{ \"rules\": {{ {ALIASED} }} }}]"
            ),
        ] {
            let data = load(&config);
            let rules: Vec<_> = data
                .0
                .iter()
                .filter_map(|object| object.rules.as_ref())
                .collect();
            let mut names: Vec<_> = rules
                .iter()
                .flat_map(|rules| rules.iter())
                .map(Rule::name)
                .collect();
            names.sort();
            assert_eq!(
                names,
                ["@typescript-eslint/no-unused-vars", "ts/no-unused-vars"],
                "{config}"
            );
            assert!(
                rules
                    .iter()
                    .flat_map(|rules| rules.iter())
                    .any(|rule| matches!(rule, Rule::TypeScriptNoUnusedVars(RuleConf::Option(..)))),
                "{config}"
            );
        }
    }

    #[test]
    fn names_every_plugin_with_migrated_rules() {
        let known: BTreeSet<_> = PLUGIN_NAMES.iter().map(|(_, name)| *name).collect();
        let migrated: BTreeSet<_> = include_str!("eslint_any_rule_to_biome.rs")
            .lines()
            .filter_map(|line| line.trim().strip_prefix('"')?.strip_suffix("\" => {"))
            .filter_map(|rule_id| split_rule_id(rule_id).map(|(plugin, _)| plugin))
            .collect();
        assert!(migrated.len() > 40, "{migrated:?}");
        let missing: Vec<_> = migrated
            .difference(&known)
            // An equivalent name of `@eslint-react`
            .filter(|name| **name != "react-x")
            .collect();
        assert!(missing.is_empty(), "missing from PLUGIN_NAMES: {missing:?}");
        for (_, name) in DOCUMENTATION_URLS {
            assert!(known.contains(name), "{name}");
        }
    }
}
