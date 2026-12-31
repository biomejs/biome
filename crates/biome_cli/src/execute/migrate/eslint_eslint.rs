use super::eslint_plugin_names::{ObjectPlugins, PluginScope};
use super::{
    eslint_jest, eslint_jsxa11y, eslint_react, eslint_svelte, eslint_typescript, eslint_unicorn,
    eslint_vue, ignorefile,
};
use biome_deserialize::{
    Deserializable, DeserializableType, DeserializableTypes, DeserializableValue,
    DeserializationContext, DeserializationDiagnostic, DeserializationVisitor, MapMembers, Merge,
};
use biome_deserialize_macros::Deserializable;
use biome_rowan::TextRange;
use biome_rule_options::use_consistent_function_style::{
    FunctionStyle, UseConsistentFunctionStyleOptions,
};
use biome_rule_options::use_consistent_unicode_bom::UnicodeBom;
use biome_rule_options::use_uint8_array_hex::UseUint8ArrayHexOptions;
use rustc_hash::FxHashMap;
use std::borrow::Cow;
use std::hash::{Hash, Hasher};
use std::ops::DerefMut;
use std::vec;
use std::{any::TypeId, marker::PhantomData, ops::Deref};

/// This modules includes implementations for deserializing an eslint configuration.
///
/// The defined types follow the ESLint configuration schema described at
/// <https://github.com/eslint/eslint/blob/ce838adc3b673e52a151f36da0eedf5876977514/lib/shared/types.js>.
///
/// See [super::eslint_to_biome] for converting an ESLint config to a Biome config.

#[derive(Debug)]
pub(crate) enum AnyConfigData {
    Flat(FlatConfigData),
    Legacy(LegacyConfigData),
}
impl From<FlatConfigData> for AnyConfigData {
    fn from(value: FlatConfigData) -> Self {
        Self::Flat(value)
    }
}
impl From<LegacyConfigData> for AnyConfigData {
    fn from(value: LegacyConfigData) -> Self {
        Self::Legacy(value)
    }
}

#[derive(Debug, Default)]
pub(crate) struct FlatConfigData(pub(crate) Vec<FlatConfigObject>);
impl Deserializable for FlatConfigData {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        struct Visitor;
        impl<S> DeserializationVisitor<S> for Visitor {
            type Output = FlatConfigData;
            const EXPECTED_TYPE: DeserializableTypes = DeserializableTypes::ARRAY;
            fn visit_array(
                self,
                ctx: &mut dyn DeserializationContext<State = S>,
                items: &mut dyn ExactSizeIterator<
                    Item = Option<Box<dyn DeserializableValue<State = S>>>,
                >,
                _range: TextRange,
                name: &str,
            ) -> Option<Self::Output> {
                // The plugins of all objects are read first, because an object can configure the
                // rules of a plugin that is defined by a later object.
                let items: Vec<_> = items.flatten().collect();
                let plugins: Vec<_> = items
                    .iter()
                    .map(|item| ObjectPlugins::deserialize(ctx, item, name).unwrap_or_default())
                    .collect();
                Some(FlatConfigData(
                    items
                        .iter()
                        .zip(&plugins)
                        .filter_map(|(item, object)| {
                            let plugins = PluginScope::new(object, &plugins);
                            item.deserialize(ctx, FlatConfigObjectVisitor { plugins }, name)
                        })
                        .collect(),
                ))
            }
        }
        value.deserialize(ctx, Visitor, name)
    }
}

#[derive(Debug, Default)]
pub(crate) struct FlatConfigObject {
    pub(crate) files: NestableVec<Box<str>>,
    /// The glob patterns that ignore to lint.
    pub(crate) ignores: Vec<Box<str>>,
    // using `Option` is important to distinguish a global ignores from a config objerct
    pub(crate) language_options: Option<FlatLanguageOptions>,
    // using `Option` is important to distinguish a global ignores from a config objerct
    pub(crate) rules: Option<Rules>,
}
impl FlatConfigObject {
    /// Rteurns `true` if this config contains only `ignores`.
    ///
    /// See https://eslint.org/docs/latest/use/configure/configuration-files-new#globally-ignoring-files-with-ignores
    pub(crate) fn is_global_ignores(&self) -> bool {
        !self.ignores.is_empty()
            && self.files.is_empty()
            && self.language_options.is_none()
            && self.rules.is_none()
    }

    /// Rteurns `true` if this config doesn't specify `files` or `ignores`.
    pub(crate) fn is_global_config(&self) -> bool {
        self.ignores.is_empty() && self.files.is_empty()
    }
}

/// Deserializes a [FlatConfigObject], and gives the rules the conventional names of their plugins.
struct FlatConfigObjectVisitor<'a> {
    plugins: PluginScope<'a>,
}
impl<S> DeserializationVisitor<S> for FlatConfigObjectVisitor<'_> {
    type Output = FlatConfigObject;
    const EXPECTED_TYPE: DeserializableTypes = DeserializableTypes::MAP;
    fn visit_map(
        self,
        ctx: &mut dyn DeserializationContext<State = S>,
        members: &mut MapMembers<'_, S>,
        _range: TextRange,
        _name: &str,
    ) -> Option<Self::Output> {
        let mut result = FlatConfigObject::default();
        for (key, value) in members.flatten() {
            let Some(key) = biome_deserialize::Text::deserialize(ctx, &key, "") else {
                continue;
            };
            match key.text() {
                "files" => {
                    result.files =
                        Deserializable::deserialize(ctx, &value, &key).unwrap_or_default();
                }
                "ignores" => {
                    result.ignores =
                        Deserializable::deserialize(ctx, &value, &key).unwrap_or_default();
                }
                "languageOptions" => {
                    result.language_options =
                        Deserializable::deserialize(ctx, &value, &key).unwrap_or_default();
                }
                "rules" if value.visitable_type(ctx) != Some(DeserializableType::Null) => {
                    result.rules =
                        Rules::deserialize_with_plugins(ctx, &value, &key, Some(self.plugins));
                }
                _ => {}
            }
        }
        Some(result)
    }
}
impl Merge for FlatConfigObject {
    fn merge_with(&mut self, other: Self) {
        self.files.extend(other.files);
        self.ignores.extend(other.ignores);
        self.language_options.merge_with(other.language_options);
        self.rules.merge_with(other.rules);
    }
}

#[derive(Debug, Default, Deserializable)]
#[deserializable(unknown_fields = "allow")]
pub(crate) struct FlatLanguageOptions {
    pub(crate) globals: Globals,
}
impl Merge for FlatLanguageOptions {
    fn merge_with(&mut self, other: Self) {
        self.globals.merge_with(other.globals);
    }
}

#[derive(Debug, Default, Deserializable)]
#[deserializable(unknown_fields = "allow")]
pub(crate) struct EslintPackageJson {
    pub(crate) eslint_config: Option<LegacyConfigData>,
    pub(crate) eslint_ignore: Vec<IgnorePattern>,
}

#[derive(Debug, Default, Deserializable)]
#[deserializable(unknown_fields = "allow")]
pub(crate) struct LegacyConfigData {
    pub(crate) extends: ShorthandVec<String>,
    pub(crate) globals: Globals,
    /// The glob patterns that ignore to lint.
    pub(crate) ignore_patterns: ShorthandVec<IgnorePattern>,
    /// The parser options.
    pub(crate) rules: Rules,
    pub(crate) overrides: Vec<OverrideConfigData>,
}
impl Merge for LegacyConfigData {
    fn merge_with(&mut self, mut other: Self) {
        self.extends.merge_with(other.extends);
        self.globals.merge_with(other.globals);
        self.ignore_patterns.merge_with(other.ignore_patterns);
        self.rules.merge_with(other.rules);
        self.overrides.append(&mut other.overrides);
    }
}

#[derive(Debug, Default)]
pub(crate) struct IgnorePattern(pub(crate) Box<str>);
impl Deref for IgnorePattern {
    type Target = Box<str>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl AsRef<str> for IgnorePattern {
    fn as_ref(&self) -> &str {
        self.0.as_ref()
    }
}
impl biome_deserialize::Deserializable for IgnorePattern {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        let s = biome_deserialize::Text::deserialize(ctx, value, name)?;
        Some(Self(ignorefile::convert_pattern(s.text()).into_boxed_str()))
    }
}

//? ESLint plugins export metadata in their main export.
/// This includes presets in the `configs` field.
#[derive(Debug, Default, Deserializable)]
#[deserializable(unknown_fields = "allow")]
pub(crate) struct PluginExport {
    pub(crate) configs: FxHashMap<String, LegacyConfigData>,
}

#[derive(Debug, Default, Deserializable)]
pub(crate) struct Globals(pub(crate) FxHashMap<Box<str>, GlobalConf>);
impl Globals {
    pub(crate) fn enabled(self) -> impl Iterator<Item = Box<str>> {
        self.0.into_iter().filter_map(|(global_name, global_conf)| {
            global_conf.is_enabled().then_some(global_name)
        })
    }
}
impl Deref for Globals {
    type Target = FxHashMap<Box<str>, GlobalConf>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl Merge for Globals {
    fn merge_with(&mut self, other: Self) {
        self.0.extend(other.0);
    }
}

#[derive(Debug)]
pub(crate) enum GlobalConf {
    Flag(bool),
    Qualifier(GlobalConfQualifier),
}
impl GlobalConf {
    pub(crate) fn is_enabled(&self) -> bool {
        match self {
            Self::Flag(result) => *result,
            Self::Qualifier(qualifier) => !matches!(qualifier, GlobalConfQualifier::Off),
        }
    }
}
impl Deserializable for GlobalConf {
    fn deserialize<V: biome_deserialize::DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        if value.visitable_type(ctx)? == DeserializableType::Str {
            Deserializable::deserialize(ctx, value, name).map(Self::Qualifier)
        } else {
            Deserializable::deserialize(ctx, value, name).map(Self::Flag)
        }
    }
}

#[derive(Debug, Deserializable)]
pub(crate) enum GlobalConfQualifier {
    Off,
    Readable,
    Readonly,
    Writable,
    Writeable,
}

#[derive(Debug, Default, Deserializable)]
#[deserializable(unknown_fields = "allow")]
pub(crate) struct OverrideConfigData {
    pub(crate) extends: ShorthandVec<Box<str>>,
    pub(crate) globals: Globals,
    /// The glob patterns for excluded files.
    pub(crate) excluded_files: ShorthandVec<Box<str>>,
    /// The glob patterns for target files.
    pub(crate) files: ShorthandVec<Box<str>>,
    pub(crate) rules: Rules,
}

#[derive(Debug, Default)]
pub(crate) struct ShorthandVec<T>(Vec<T>);
impl<T> Merge for ShorthandVec<T> {
    fn merge_with(&mut self, mut other: Self) {
        self.0.append(&mut other.0);
    }
}
impl<T> From<T> for ShorthandVec<T> {
    fn from(value: T) -> Self {
        Self(vec![value])
    }
}
impl<T> Deref for ShorthandVec<T> {
    type Target = Vec<T>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl<T> DerefMut for ShorthandVec<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
impl<T> IntoIterator for ShorthandVec<T> {
    type Item = T;
    type IntoIter = vec::IntoIter<T>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}
impl<T: Deserializable> Deserializable for ShorthandVec<T> {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        Some(Self(
            if value.visitable_type(ctx)? == DeserializableType::Array {
                Deserializable::deserialize(ctx, value, name)?
            } else {
                Vec::from_iter([Deserializable::deserialize(ctx, value, name)?])
            },
        ))
    }
}

#[derive(Debug, Default)]
pub(crate) struct NestableVec<T>(Vec<T>);
impl<T> Deref for NestableVec<T> {
    type Target = Vec<T>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl<T> DerefMut for NestableVec<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
impl<T> IntoIterator for NestableVec<T> {
    type Item = T;
    type IntoIter = vec::IntoIter<T>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}
impl<T> From<Vec<T>> for NestableVec<T> {
    fn from(value: Vec<T>) -> Self {
        Self(value)
    }
}
impl<T: Deserializable> Deserializable for NestableVec<T> {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        value
            .deserialize(ctx, NestableVecVisitor::<T>::new(), name)
            .map(Self)
    }
}

struct NestableVecVisitor<T> {
    _ty: PhantomData<T>,
}
impl<T> NestableVecVisitor<T> {
    fn new() -> Self {
        Self { _ty: PhantomData }
    }
}
impl<S, T: Deserializable> DeserializationVisitor<S> for NestableVecVisitor<T> {
    type Output = Vec<T>;
    const EXPECTED_TYPE: DeserializableTypes = DeserializableTypes::ARRAY;
    fn visit_array(
        self,
        ctx: &mut dyn DeserializationContext<State = S>,
        items: &mut dyn ExactSizeIterator<Item = Option<Box<dyn DeserializableValue<State = S>>>>,
        _range: TextRange,
        name: &str,
    ) -> Option<Self::Output> {
        let mut output = Vec::new();
        for item in items.flatten() {
            if item.visitable_type(ctx)? == DeserializableType::Array {
                output.extend(Vec::<T>::deserialize(ctx, &item, name)?);
            } else {
                output.push(T::deserialize(ctx, &item, name)?);
            }
        }
        Some(output)
    }
}

/// Model the possible shapes of an ESLint's rule configuration
#[derive(Debug, Clone)]
pub(crate) enum RuleConf<T = (), U = ()> {
    // `{ rule: <severity> }` and `{ rule: [<severity>] }`
    Severity(Severity),
    // `{ rule: <severity> }` and `{ rule: [<severity>, <option1>] }`
    Option(Severity, T),
    // `{ rule: <severity> }` and `{ rule: [<severity>, <option1>, <option2>] }`
    Options(Severity, T, U),
    // `{ rule: <severity> }` and `{ rule: [<severity>, <option1.1>, <option1.2>, ...] }`
    Spread(Severity, Vec<T>),
}
impl<T, U> RuleConf<T, U> {
    pub(crate) fn severity(&self) -> Severity {
        match self {
            Self::Severity(severity) => *severity,
            Self::Option(severity, _) => *severity,
            Self::Options(severity, _, _) => *severity,
            Self::Spread(severity, _) => *severity,
        }
    }
}
impl<T> RuleConf<T, ()> {
    pub(crate) fn into_vec(self) -> Vec<T> {
        match self {
            Self::Severity(_) => vec![],
            Self::Option(_, value) | Self::Options(_, value, _) => vec![value],
            Self::Spread(_, result) => result,
        }
    }
}
impl<T: Default, U: Default> RuleConf<T, U> {
    pub(crate) fn option_or_default(self) -> T {
        match self {
            Self::Severity(_) | Self::Options(_, _, _) | Self::Spread(_, _) => T::default(),
            Self::Option(_, option) => option,
        }
    }
}
impl<T: Deserializable + 'static, U: Deserializable + 'static> Deserializable for RuleConf<T, U> {
    fn deserialize<V: biome_deserialize::DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        struct Visitor<T, U>(PhantomData<(T, U)>);
        impl<S, T: Deserializable + 'static, U: Deserializable + 'static> DeserializationVisitor<S>
            for Visitor<T, U>
        {
            type Output = RuleConf<T, U>;
            const EXPECTED_TYPE: DeserializableTypes = DeserializableTypes::ARRAY;
            fn visit_array(
                self,
                ctx: &mut dyn DeserializationContext<State = S>,
                values: &mut dyn ExactSizeIterator<
                    Item = Option<Box<dyn DeserializableValue<State = S>>>,
                >,
                range: TextRange,
                _name: &str,
            ) -> Option<Self::Output> {
                let mut values = values.flatten();
                let Some(first_value) = values.next() else {
                    ctx.report(
                        DeserializationDiagnostic::new("A severity is expected.").with_range(range),
                    );
                    return None;
                };
                let severity = Deserializable::deserialize(ctx, &first_value, "")?;
                if TypeId::of::<T>() == TypeId::of::<()>() {
                    return Some(RuleConf::Severity(severity));
                }
                let Some(second_value) = values.next() else {
                    return Some(RuleConf::Severity(severity));
                };
                let Some(option) = T::deserialize(ctx, &second_value, "") else {
                    // Recover by ignoring the failed deserialization
                    return Some(RuleConf::Severity(severity));
                };
                let Some(third_value) = values.next() else {
                    return Some(RuleConf::Option(severity, option));
                };
                if TypeId::of::<U>() != TypeId::of::<()>() {
                    if let Some(option2) = U::deserialize(ctx, &third_value, "") {
                        return Some(RuleConf::Options(severity, option, option2));
                    } else {
                        // Recover by ignoring the failed deserialization
                        return Some(RuleConf::Option(severity, option));
                    }
                }
                let Some(option2) = T::deserialize(ctx, &third_value, "") else {
                    // Recover by ignoring the failed deserialization
                    return Some(RuleConf::Option(severity, option));
                };
                let mut spread = Vec::new();
                spread.push(option);
                spread.push(option2);
                spread.extend(values.filter_map(|val| T::deserialize(ctx, &val, "")));
                Some(RuleConf::Spread(severity, spread))
            }
        }
        if matches!(
            value.visitable_type(ctx)?,
            DeserializableType::Number | DeserializableType::Str
        ) {
            Deserializable::deserialize(ctx, value, name).map(RuleConf::Severity)
        } else {
            value.deserialize(ctx, Visitor(PhantomData), name)
        }
    }
}

#[derive(Clone, Copy, Debug, Deserializable)]
#[deserializable(try_from = "NumberOrString")]
pub(crate) enum Severity {
    Off,
    Warn,
    Error,
}
impl TryFrom<NumberOrString> for Severity {
    type Error = &'static str;

    fn try_from(value: NumberOrString) -> Result<Self, &'static str> {
        match value {
            NumberOrString::Number(n) => match n {
                0 => Ok(Self::Off),
                1 => Ok(Self::Warn),
                2 => Ok(Self::Error),
                _ => Err("Severity should be 0, 1 or 2."),
            },
            NumberOrString::String(s) => match s.as_ref() {
                "off" => Ok(Self::Off),
                "warn" => Ok(Self::Warn),
                "error" => Ok(Self::Error),
                _ => Err("Severity should be 'off', 'warn' or 'error'."),
            },
        }
    }
}
impl From<Severity> for biome_configuration::RulePlainConfiguration {
    fn from(value: Severity) -> Self {
        match value {
            Severity::Off => Self::Off,
            Severity::Warn => Self::Warn,
            Severity::Error => Self::Error,
        }
    }
}
#[derive(Debug, Clone)]
enum NumberOrString {
    Number(u64),
    String(String),
}
impl Deserializable for NumberOrString {
    fn deserialize<V: biome_deserialize::DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        Some(if value.visitable_type(ctx)? == DeserializableType::Str {
            Self::String(Deserializable::deserialize(ctx, value, name)?)
        } else {
            Self::Number(Deserializable::deserialize(ctx, value, name)?)
        })
    }
}

#[derive(Debug, Default)]
pub(crate) struct Rules(pub(crate) rustc_hash::FxHashSet<Rule>);
impl Merge for Rules {
    fn merge_with(&mut self, other: Self) {
        self.0.extend(other.0);
    }
}
impl Deref for Rules {
    type Target = rustc_hash::FxHashSet<Rule>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl Deserializable for Rules {
    fn deserialize<V: biome_deserialize::DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        Self::deserialize_with_plugins(ctx, value, name, None)
    }
}
impl Rules {
    /// Deserializes rules, and gives them the conventional names of their plugins in `plugins`.
    fn deserialize_with_plugins<V: biome_deserialize::DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
        plugins: Option<PluginScope>,
    ) -> Option<Self> {
        struct Visitor<'a> {
            plugins: Option<PluginScope<'a>>,
        }
        impl<S> DeserializationVisitor<S> for Visitor<'_> {
            type Output = Rules;
            const EXPECTED_TYPE: DeserializableTypes = DeserializableTypes::MAP;
            fn visit_map(
                self,
                ctx: &mut dyn DeserializationContext<State = S>,
                members: &mut MapMembers<'_, S>,
                _range: biome_rowan::TextRange,
                name: &str,
            ) -> Option<Self::Output> {
                use biome_deserialize::Text;
                let mut result = rustc_hash::FxHashSet::default();
                for (key, value) in members.flatten() {
                    let Some(rule_name) = Text::deserialize(ctx, &key, "") else {
                        continue;
                    };
                    let rule_name = match self.plugins {
                        Some(plugins) => plugins.conventional_rule_id(rule_name.text()),
                        None => Cow::Borrowed(rule_name.text()),
                    };
                    match rule_name.as_ref() {
                        // Eslint rules with options that we handle
                        "array-callback-return" => {
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name) {
                                result.insert(Rule::ArrayCallbackReturn(conf));
                            }
                        }
                        "class-methods-use-this" => {
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name) {
                                result.insert(Rule::ClassMethodsUseThis(conf));
                            }
                        }
                        "eqeqeq" => {
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name) {
                                result.insert(Rule::Eqeqeq(conf));
                            }
                        }
                        "func-style" => {
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name) {
                                result.insert(Rule::FuncStyle(conf));
                            }
                        }
                        "max-depth" => {
                            // Migrating a limit that Biome can't represent with the default
                            // maximum would change the behavior, so the rule isn't migrated.
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name)
                                && !matches!(
                                    conf,
                                    RuleConf::Option(_, MaxDepthOptions::Unsupported)
                                )
                            {
                                result.insert(Rule::MaxDepth(conf));
                            }
                        }
                        "max-nested-callbacks" => {
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name) {
                                result.insert(Rule::MaxNestedCallbacks(conf));
                            }
                        }
                        "max-statements" => {
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name) {
                                result.insert(Rule::MaxStatements(conf));
                            }
                        }
                        "no-console" => {
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name) {
                                result.insert(Rule::NoConsole(conf));
                            }
                        }
                        "no-restricted-properties" => {
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name) {
                                result.insert(Rule::NoRestrictedProperties(conf));
                            }
                        }
                        "no-restricted-globals" => {
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name) {
                                result.insert(Rule::NoRestrictedGlobals(conf));
                            }
                        }
                        "no-unused-vars" => {
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name) {
                                result.insert(Rule::NoUnusedVars(conf));
                            }
                        }
                        "unicode-bom" => {
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name) {
                                result.insert(Rule::UnicodeBom(conf));
                            }
                        }
                        // Eslint plugin rules with options that we handle
                        "jest/consistent-test-it" | "vitest/consistent-test-it" => {
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name) {
                                result.insert(Rule::JestConsistentTestIt(conf));
                            }
                        }
                        "react/forbid-elements" => {
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name) {
                                result.insert(Rule::ReactForbidElements(conf));
                            }
                        }
                        "jsx-a11y/aria-role" => {
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name) {
                                result.insert(Rule::Jsxa11yArioaRoles(conf));
                            }
                        }
                        "@typescript-eslint/array-type" => {
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name) {
                                result.insert(Rule::TypeScriptArrayType(conf));
                            }
                        }
                        "@typescript-eslint/consistent-type-imports" => {
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name) {
                                result.insert(Rule::TypeScriptConsistentTypeImports(conf));
                            }
                        }
                        "@typescript-eslint/explicit-member-accessibility" => {
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name) {
                                result.insert(Rule::TypeScriptExplicitMemberAccessibility(conf));
                            }
                        }
                        "@typescript-eslint/naming-convention" => {
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name) {
                                result.insert(Rule::TypeScriptNamingConvention(conf));
                            }
                        }
                        "@typescript-eslint/no-shadow" => {
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name) {
                                result.insert(Rule::TypeScriptNoShadow(conf));
                            }
                        }
                        "@typescript-eslint/no-unused-vars" => {
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name) {
                                result.insert(Rule::TypeScriptNoUnusedVars(conf));
                            }
                        }
                        "@typescript-eslint/no-base-to-string" => {
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name) {
                                result.insert(Rule::TypeScriptNoBaseToString(conf));
                            }
                        }
                        "@typescript-eslint/switch-exhaustiveness-check" => {
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name) {
                                result.insert(Rule::TypeScriptSwitchExhaustivenessCheck(conf));
                            }
                        }
                        "svelte/block-lang" => {
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name) {
                                result.insert(Rule::SvelteBlockLang(conf));
                            }
                        }
                        "svelte/no-restricted-html-elements" => {
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name) {
                                result.insert(Rule::SvelteNoRestrictedHtmlElements(conf));
                            }
                        }
                        "svelte/no-unnecessary-state-wrap" => {
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name) {
                                result.insert(Rule::SvelteNoUnnecessaryStateWrap(conf));
                            }
                        }
                        "vue/block-lang" => {
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name) {
                                result.insert(Rule::VueBlockLang(conf));
                            }
                        }
                        "vue/no-restricted-html-elements" => {
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name) {
                                result.insert(Rule::VueNoRestrictedHtmlElements(conf));
                            }
                        }
                        "vue/no-undef-properties" => {
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name) {
                                result.insert(Rule::VueNoUndefProperties(conf));
                            }
                        }
                        "unicorn/consistent-json-file-read" => {
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name) {
                                result.insert(Rule::UnicornConsistentJsonFileRead(conf));
                            }
                        }
                        "unicorn/filename-case" => {
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name) {
                                result.insert(Rule::UnicornFilenameCase(conf));
                            }
                        }
                        "unused-imports/no-unused-vars" => {
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name) {
                                result.insert(Rule::UnusedImportsNoUnusedVars(conf));
                            }
                        }
                        "unicorn/numeric-separators-style" => {
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name) {
                                result.insert(Rule::UnicornNumericSeparatorsStyle(conf));
                            }
                        }
                        "unicorn/prefer-uint8array-hex" => {
                            if let Some(conf) = RuleConf::deserialize(ctx, &value, name) {
                                result.insert(Rule::UnicornPreferUint8ArrayHex(conf));
                            }
                        }
                        // Other rules
                        rule_name => {
                            if let Some(conf) = RuleConf::<()>::deserialize(ctx, &value, name) {
                                result.insert(Rule::Any(
                                    Cow::Owned(rule_name.to_string()),
                                    conf.severity(),
                                ));
                            }
                        }
                    }
                }
                Some(Rules(result))
            }
        }
        value.deserialize(ctx, Visitor { plugins }, name)
    }
}

#[derive(Clone, Copy, Debug, Default, Deserializable)]
pub(crate) enum EqeqeqMode {
    #[default]
    Always,
    Smart,
    #[deserializable(rename = "allow-null")]
    AllowNull,
}

#[derive(Clone, Copy, Debug, Default, Deserializable)]
pub(crate) struct EqeqeqNullOptions {
    null: Option<EqeqeqNullMode>,
}

#[derive(Clone, Copy, Debug, Deserializable)]
pub(crate) enum EqeqeqNullMode {
    Always,
    Ignore,
    Never,
}

impl From<RuleConf<EqeqeqMode, EqeqeqNullOptions>>
    for biome_rule_options::no_double_equals::NoDoubleEqualsOptions
{
    fn from(value: RuleConf<EqeqeqMode, EqeqeqNullOptions>) -> Self {
        let (mode, null_options) = match value {
            RuleConf::Option(_, mode) => (mode, EqeqeqNullOptions::default()),
            RuleConf::Options(_, mode, options) => (mode, options),
            _ => (EqeqeqMode::default(), EqeqeqNullOptions::default()),
        };
        // Biome cannot express smart's literal/typeof exceptions or require loose null equality.
        let ignore_null = match mode {
            EqeqeqMode::Always => matches!(
                null_options.null,
                Some(EqeqeqNullMode::Ignore | EqeqeqNullMode::Never)
            ),
            EqeqeqMode::Smart | EqeqeqMode::AllowNull => true,
        };
        Self {
            ignore_null: Some(ignore_null),
        }
    }
}

#[derive(Debug, Default, Deserializable)]
pub struct NoConsoleOptions {
    /// Allowed calls on the console object.
    pub allow: Box<[Box<str>]>,
}
impl From<NoConsoleOptions> for biome_rule_options::no_console::NoConsoleOptions {
    fn from(val: NoConsoleOptions) -> Self {
        Self {
            allow: (!val.allow.is_empty()).then_some(val.allow),
        }
    }
}

/// Options of `no-unused-vars`, shared by `@typescript-eslint/no-unused-vars`
/// and `unused-imports/no-unused-vars`.
///
/// Only the options with a Biome equivalent are kept.
/// The `*IgnorePattern` options are regular expressions,
/// whereas Biome's `ignore` option only matches exact names.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct NoUnusedVarsOptions {
    pub(crate) ignore_rest_siblings: Option<bool>,
    pub(crate) ignore_using_declarations: Option<bool>,
}

/// How a base configuration configures one of the `no-unused-vars` rules.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct BaseNoUnusedVarsRule {
    /// Whether the base configuration enables the rule.
    pub(crate) is_enabled: bool,
    /// The options that the base configuration provides for the rule, even if it disables it.
    pub(crate) options: Option<NoUnusedVarsOptions>,
}

impl BaseNoUnusedVarsRule {
    fn new(conf: &RuleConf<NoUnusedVarsOptions>) -> Self {
        Self {
            is_enabled: !matches!(conf.severity(), Severity::Off),
            options: match conf {
                RuleConf::Option(_, options) => Some(*options),
                _ => None,
            },
        }
    }
}

/// How a base configuration configures each of the `no-unused-vars` rules.
///
/// ESLint keeps the options of a rule when a configuration that applies on top of the base one
/// only sets the severity of that rule.
/// The options of the other rules are not inherited, even if they migrate to the same Biome rule.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct BaseNoUnusedVarsRules {
    eslint: BaseNoUnusedVarsRule,
    typescript: BaseNoUnusedVarsRule,
    unused_imports: BaseNoUnusedVarsRule,
}

impl BaseNoUnusedVarsRules {
    /// Returns how the base configuration configures the ESLint rule `eslint_name`.
    pub(crate) fn get(&self, eslint_name: &str) -> BaseNoUnusedVarsRule {
        match eslint_name {
            "no-unused-vars" => self.eslint,
            "@typescript-eslint/no-unused-vars" => self.typescript,
            "unused-imports/no-unused-vars" => self.unused_imports,
            _ => BaseNoUnusedVarsRule::default(),
        }
    }
}

impl Rules {
    pub(crate) fn eqeqeq_options(&self) -> Option<(EqeqeqMode, EqeqeqNullOptions)> {
        self.0.iter().find_map(|rule| match rule {
            Rule::Eqeqeq(RuleConf::Option(_, mode)) => Some((*mode, EqeqeqNullOptions::default())),
            Rule::Eqeqeq(RuleConf::Options(_, mode, options)) => Some((*mode, *options)),
            Rule::Eqeqeq(_) => Some((EqeqeqMode::default(), EqeqeqNullOptions::default())),
            _ => None,
        })
    }

    pub(crate) fn inherit_eqeqeq_options(&mut self, base: Option<(EqeqeqMode, EqeqeqNullOptions)>) {
        let Some((mode, options)) = base else {
            return;
        };
        let rule = self
            .0
            .extract_if(|rule| matches!(rule, Rule::Eqeqeq(RuleConf::Severity(_))))
            .next();
        if let Some(Rule::Eqeqeq(RuleConf::Severity(severity))) = rule {
            self.0
                .insert(Rule::Eqeqeq(RuleConf::Options(severity, mode, options)));
        }
    }

    /// Returns how these rules configure each of the `no-unused-vars` rules.
    pub(crate) fn base_no_unused_vars_rules(&self) -> BaseNoUnusedVarsRules {
        let mut result = BaseNoUnusedVarsRules::default();
        for rule in &self.0 {
            match rule {
                Rule::NoUnusedVars(conf) => result.eslint = BaseNoUnusedVarsRule::new(conf),
                Rule::TypeScriptNoUnusedVars(conf) => {
                    result.typescript = BaseNoUnusedVarsRule::new(conf);
                }
                Rule::UnusedImportsNoUnusedVars(conf) => {
                    result.unused_imports = BaseNoUnusedVarsRule::new(conf);
                }
                _ => {}
            }
        }
        result
    }
}

impl NoUnusedVarsOptions {
    const ESLINT_DEFAULT_IGNORE_REST_SIBLINGS: bool = false;
    const ESLINT_DEFAULT_IGNORE_USING_DECLARATIONS: bool = false;
}

impl Deserializable for NoUnusedVarsOptions {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        // The string form (`"all"` or `"local"`) only sets `vars`, which has no Biome equivalent.
        if value.visitable_type(ctx)? == DeserializableType::Str {
            return Some(Self::default());
        }

        NoUnusedVarsObjectOptions::deserialize(ctx, value, name).map(Into::into)
    }
}

#[derive(Debug, Default, Deserializable)]
#[deserializable(unknown_fields = "allow")]
pub(crate) struct NoUnusedVarsObjectOptions {
    ignore_rest_siblings: Option<bool>,
    ignore_using_declarations: Option<bool>,
}

impl From<NoUnusedVarsObjectOptions> for NoUnusedVarsOptions {
    fn from(value: NoUnusedVarsObjectOptions) -> Self {
        Self {
            ignore_rest_siblings: value.ignore_rest_siblings,
            ignore_using_declarations: value.ignore_using_declarations,
        }
    }
}

/// ESLint replaces all the options of a rule when a configuration provides an options object,
/// and applies its own defaults to the omitted ones.
/// Every option is set explicitly, so Biome neither applies its own defaults
/// nor inherits values from a base configuration.
impl From<NoUnusedVarsOptions>
    for biome_rule_options::no_unused_variables::NoUnusedVariablesOptions
{
    fn from(value: NoUnusedVarsOptions) -> Self {
        Self {
            ignore_rest_siblings: Some(
                value
                    .ignore_rest_siblings
                    .unwrap_or(NoUnusedVarsOptions::ESLINT_DEFAULT_IGNORE_REST_SIBLINGS),
            ),
            ignore_using_declarations: Some(
                value
                    .ignore_using_declarations
                    .unwrap_or(NoUnusedVarsOptions::ESLINT_DEFAULT_IGNORE_USING_DECLARATIONS),
            ),
            ignore: None,
        }
    }
}

#[derive(Debug, Default, Deserializable)]
#[deserializable(unknown_fields = "allow")]
pub(crate) struct FuncStyleOptions {
    allow_arrow_functions: Option<bool>,
}

impl FuncStyleOptions {
    pub(crate) fn into_biome_options(
        self,
        style: FunctionStyle,
    ) -> UseConsistentFunctionStyleOptions {
        UseConsistentFunctionStyleOptions {
            style: Some(style),
            allow_arrow_functions: self.allow_arrow_functions,
        }
    }
}

#[derive(Debug)]
pub(crate) enum MaxDepthOptions {
    /// The configured maximum, or `None` when ESLint uses its default.
    Max(Option<u8>),
    /// The options set a maximum that Biome can't represent.
    ///
    /// Deserialization reports a diagnostic for the invalid value.
    Unsupported,
}

impl Deserializable for MaxDepthOptions {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        // Returning `None` would make `RuleConf` fall back to the severity alone,
        // which migrates the rule with the default maximum.
        let max = if value.visitable_type(ctx)? == DeserializableType::Number {
            Deserializable::deserialize(ctx, value, name).map(Some)
        } else {
            MaxDepthObjectOptions::deserialize(ctx, value, name).map(MaxDepthObjectOptions::max)
        };
        Some(max.map_or(Self::Unsupported, Self::Max))
    }
}

#[derive(Debug, Default, Deserializable)]
pub(crate) struct MaxDepthObjectOptions {
    #[deserializable(bail_on_error)]
    max: Option<u8>,
    #[deserializable(bail_on_error)]
    maximum: Option<u8>,
}

impl MaxDepthObjectOptions {
    fn max(self) -> Option<u8> {
        // ESLint reads `maximum || max`: the deprecated `maximum` wins unless it is zero.
        self.maximum.filter(|maximum| *maximum != 0).or(self.max)
    }
}

impl MaxDepthOptions {
    /// Returns the Biome options, or `None` if Biome can't represent the ESLint options.
    pub(crate) fn into_biome_options(
        self,
    ) -> Option<biome_rule_options::no_excessive_nested_blocks::NoExcessiveNestedBlocksOptions>
    {
        match self {
            // ESLint and Biome share the same default maximum, so an omitted value is kept omitted.
            Self::Max(max) => Some(
                biome_rule_options::no_excessive_nested_blocks::NoExcessiveNestedBlocksOptions {
                    max,
                    ignore_at_rules: None,
                },
            ),
            Self::Unsupported => None,
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct MaxNestedCallbacksOptions {
    max: Option<u8>,
}

impl MaxNestedCallbacksOptions {
    const ESLINT_DEFAULT_MAX: u8 = 10;
}

impl Deserializable for MaxNestedCallbacksOptions {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        if value.visitable_type(ctx)? == DeserializableType::Number {
            return Some(Self {
                max: Deserializable::deserialize(ctx, value, name),
            });
        }

        MaxNestedCallbacksObjectOptions::deserialize(ctx, value, name).map(Into::into)
    }
}

#[derive(Debug, Default, Deserializable)]
pub(crate) struct MaxNestedCallbacksObjectOptions {
    max: Option<u8>,
    maximum: Option<u8>,
}

impl From<MaxNestedCallbacksObjectOptions> for MaxNestedCallbacksOptions {
    fn from(value: MaxNestedCallbacksObjectOptions) -> Self {
        Self {
            max: value.max.or(value.maximum),
        }
    }
}

impl From<MaxNestedCallbacksOptions>
    for biome_rule_options::no_excessive_nested_callbacks::NoExcessiveNestedCallbacksOptions
{
    fn from(value: MaxNestedCallbacksOptions) -> Self {
        Self {
            max: Some(
                value
                    .max
                    .unwrap_or(MaxNestedCallbacksOptions::ESLINT_DEFAULT_MAX),
            ),
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct MaxStatementsOptions {
    max: Option<u16>,
}

impl Deserializable for MaxStatementsOptions {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        if value.visitable_type(ctx)? == DeserializableType::Number {
            return Some(Self {
                max: Deserializable::deserialize(ctx, value, name),
            });
        }

        MaxStatementsObjectOptions::deserialize(ctx, value, name).map(Into::into)
    }
}

#[derive(Debug, Default, Deserializable)]
pub(crate) struct MaxStatementsObjectOptions {
    max: Option<u16>,
    maximum: Option<u16>,
}

impl From<MaxStatementsObjectOptions> for MaxStatementsOptions {
    fn from(value: MaxStatementsObjectOptions) -> Self {
        // ESLint gives precedence to the deprecated `maximum` option.
        Self {
            max: value.maximum.or(value.max),
        }
    }
}

#[derive(Debug, Default, Deserializable)]
pub(crate) struct MaxStatementsTopLevelOptions {
    #[deserializable(rename = "ignoreTopLevelFunctions")]
    ignore_top_level_functions: Option<bool>,
}

impl MaxStatementsOptions {
    pub(crate) fn into_biome_options(
        self,
        top_level_options: Option<MaxStatementsTopLevelOptions>,
    ) -> biome_rule_options::no_excessive_statements_per_function::NoExcessiveStatementsPerFunctionOptions
{
        biome_rule_options::no_excessive_statements_per_function::NoExcessiveStatementsPerFunctionOptions {
            max: self.max,
            ignore_top_level_functions: top_level_options
                .and_then(|options| options.ignore_top_level_functions),
        }
    }
}

#[derive(Debug, Default, Deserializable)]
pub(crate) struct ArrayCallbackReturnOptions {
    #[deserializable(rename = "allowImplicit")]
    allow_implicit: Option<bool>,
    #[deserializable(rename = "checkForEach")]
    check_for_each: Option<bool>,
}

impl From<ArrayCallbackReturnOptions>
    for biome_rule_options::use_iterable_callback_return::UseIterableCallbackReturnOptions
{
    fn from(value: ArrayCallbackReturnOptions) -> Self {
        Self {
            allow_implicit: value.allow_implicit,
            check_for_each: value.check_for_each,
        }
    }
}

#[derive(Debug, Default, Deserializable)]
#[deserializable(unknown_fields = "allow")]
pub(crate) struct ClassMethodsUseThisOptions {
    #[deserializable(rename = "exceptMethods")]
    ignore_methods: Box<[Box<str>]>,
    #[deserializable(rename = "enforceForClassFields")]
    enforce_for_class_fields: Option<bool>,
    #[deserializable(rename = "ignoreOverrideMethods")]
    ignore_override_methods: Option<bool>,
    #[deserializable(rename = "ignoreClassesWithImplements")]
    ignore_classes_with_implements: Option<EslintIgnoreClassesWithImplements>,
}
impl ClassMethodsUseThisOptions {
    pub(crate) fn into_biome_options(
        self,
    ) -> Option<biome_rule_options::use_this_in_class_methods::UseThisInClassMethodsOptions> {
        let options = biome_rule_options::use_this_in_class_methods::UseThisInClassMethodsOptions {
            ignore_methods: (!self.ignore_methods.is_empty()).then_some(self.ignore_methods),
            ignore_override_methods: self.ignore_override_methods,
            ignore_classes_with_implements: self.ignore_classes_with_implements.map(Into::into),
        };

        let _ = self.enforce_for_class_fields;

        (options.ignore_methods.is_some()
            || options.ignore_override_methods.is_some()
            || options.ignore_classes_with_implements.is_some())
        .then_some(options)
    }
}

#[derive(Clone, Copy, Debug, Deserializable)]
pub(crate) enum EslintIgnoreClassesWithImplements {
    #[deserializable(rename = "all")]
    All,
    #[deserializable(rename = "public-fields")]
    PublicFields,
}
impl From<EslintIgnoreClassesWithImplements>
    for biome_rule_options::use_this_in_class_methods::IgnoreClassesWithImplements
{
    fn from(value: EslintIgnoreClassesWithImplements) -> Self {
        match value {
            EslintIgnoreClassesWithImplements::All => Self::All,
            EslintIgnoreClassesWithImplements::PublicFields => Self::PublicFields,
        }
    }
}

#[derive(Debug)]
pub(crate) enum NoRestrictedGlobal {
    Plain(String),
    WithMessage(GlobalWithMessage),
}
impl NoRestrictedGlobal {
    pub(crate) fn name(&self) -> &str {
        match self {
            Self::Plain(name) => name.as_str(),
            Self::WithMessage(named) => named.name.as_str(),
        }
    }

    pub(crate) fn message(&self) -> Option<&str> {
        match self {
            Self::Plain(_) => None,
            Self::WithMessage(named) => Some(named.message.as_str()),
        }
    }
}
impl Deserializable for NoRestrictedGlobal {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        if value.visitable_type(ctx)? == DeserializableType::Str {
            Deserializable::deserialize(ctx, value, name).map(NoRestrictedGlobal::Plain)
        } else {
            Deserializable::deserialize(ctx, value, name).map(NoRestrictedGlobal::WithMessage)
        }
    }
}
#[derive(Debug, Default, Deserializable)]
pub(crate) struct GlobalWithMessage {
    name: String,
    message: String,
}

#[derive(Debug, Default, Deserializable)]
pub(crate) struct NoRestrictedPropertyOption {
    object: Option<Box<str>>,
    property: Option<Box<str>>,
    message: Option<Box<str>>,
    allow_objects: Box<[Box<str>]>,
    allow_properties: Box<[Box<str>]>,
}

impl From<NoRestrictedPropertyOption>
    for biome_rule_options::no_js_restricted_properties::RestrictedPropertyEntry
{
    fn from(value: NoRestrictedPropertyOption) -> Self {
        Self {
            object: value.object,
            property: value.property,
            message: value.message,
            allow_objects: value.allow_objects,
            allow_properties: value.allow_properties,
        }
    }
}

#[derive(Debug)]
pub(crate) enum Rule {
    /// Any rule without its options.
    Any(Cow<'static, str>, Severity),
    // Eslint rules with its options
    // We use this to configure equivalent Bione's rules.
    ArrayCallbackReturn(RuleConf<ArrayCallbackReturnOptions>),
    ClassMethodsUseThis(RuleConf<ClassMethodsUseThisOptions>),
    Eqeqeq(RuleConf<EqeqeqMode, EqeqeqNullOptions>),
    FuncStyle(RuleConf<FunctionStyle, FuncStyleOptions>),
    MaxDepth(RuleConf<MaxDepthOptions>),
    MaxNestedCallbacks(RuleConf<MaxNestedCallbacksOptions>),
    MaxStatements(RuleConf<MaxStatementsOptions, MaxStatementsTopLevelOptions>),
    NoConsole(RuleConf<Box<NoConsoleOptions>>),
    NoRestrictedProperties(RuleConf<Box<NoRestrictedPropertyOption>>),
    NoRestrictedGlobals(RuleConf<Box<NoRestrictedGlobal>>),
    NoUnusedVars(RuleConf<NoUnusedVarsOptions>),
    UnicodeBom(RuleConf<UnicodeBom>),
    // Eslint plugins
    JestConsistentTestIt(RuleConf<eslint_jest::ConsistentTestItOptions>),
    Jsxa11yArioaRoles(RuleConf<Box<eslint_jsxa11y::AriaRoleOptions>>),
    ReactForbidElements(RuleConf<eslint_react::ForbidElementsOptions>),
    TypeScriptArrayType(RuleConf<eslint_typescript::ArrayTypeOptions>),
    TypeScriptConsistentTypeImports(RuleConf<eslint_typescript::ConsistentTypeImportsOptions>),
    TypeScriptExplicitMemberAccessibility(
        RuleConf<eslint_typescript::ExplicitMemberAccessibilityOptions>,
    ),
    TypeScriptNoBaseToString(RuleConf<eslint_typescript::NoBaseToStringOptions>),
    TypeScriptNamingConvention(RuleConf<Box<eslint_typescript::NamingConventionSelection>>),
    TypeScriptNoShadow(RuleConf<eslint_typescript::NoShadowOptions>),
    TypeScriptNoUnusedVars(RuleConf<NoUnusedVarsOptions>),
    TypeScriptSwitchExhaustivenessCheck(
        RuleConf<eslint_typescript::SwitchExhaustivenessCheckOptions>,
    ),
    SvelteBlockLang(RuleConf<eslint_svelte::BlockLangOptions>),
    SvelteNoRestrictedHtmlElements(RuleConf<eslint_svelte::RestrictedHtmlElement>),
    SvelteNoUnnecessaryStateWrap(RuleConf<SvelteNoUnnecessaryStateWrapOptions>),
    UnicornConsistentJsonFileRead(RuleConf<eslint_unicorn::ConsistentJsonFileReadOption>),
    UnicornFilenameCase(RuleConf<eslint_unicorn::FilenameCaseOptions>),
    UnicornNumericSeparatorsStyle(RuleConf<eslint_unicorn::NumericSeparatorsStyleOptions>),
    UnicornPreferUint8ArrayHex(RuleConf<UseUint8ArrayHexOptions>),
    UnusedImportsNoUnusedVars(RuleConf<NoUnusedVarsOptions>),
    VueBlockLang(RuleConf<eslint_vue::BlockLangOptions>),
    VueNoRestrictedHtmlElements(RuleConf<eslint_vue::RestrictedHtmlElement>),
    VueNoUndefProperties(RuleConf<eslint_vue::NoUndefPropertiesOptions>),
    // If you add new variants, don't forget to update [Rules::deserialize_with_plugins].
}
impl Rule {
    pub(crate) fn name(&self) -> Cow<'static, str> {
        match self {
            Self::Any(name, _) => name.clone(),
            Self::ArrayCallbackReturn(_) => Cow::Borrowed("array-callback-return"),
            Self::ClassMethodsUseThis(_) => Cow::Borrowed("class-methods-use-this"),
            Self::Eqeqeq(_) => Cow::Borrowed("eqeqeq"),
            Self::FuncStyle(_) => Cow::Borrowed("func-style"),
            Self::MaxDepth(_) => Cow::Borrowed("max-depth"),
            Self::MaxNestedCallbacks(_) => Cow::Borrowed("max-nested-callbacks"),
            Self::MaxStatements(_) => Cow::Borrowed("max-statements"),
            Self::NoConsole(_) => Cow::Borrowed("no-console"),
            Self::NoRestrictedProperties(_) => Cow::Borrowed("no-restricted-properties"),
            Self::NoRestrictedGlobals(_) => Cow::Borrowed("no-restricted-globals"),
            Self::NoUnusedVars(_) => Cow::Borrowed("no-unused-vars"),
            Self::UnicodeBom(_) => Cow::Borrowed("unicode-bom"),
            Self::JestConsistentTestIt(_) => Cow::Borrowed("jest/consistent-test-it"),
            Self::Jsxa11yArioaRoles(_) => Cow::Borrowed("jsx-a11y/aria-role"),
            Self::ReactForbidElements(_) => Cow::Borrowed("react/forbid-elements"),
            Self::TypeScriptArrayType(_) => Cow::Borrowed("@typescript-eslint/array-type"),
            Self::TypeScriptConsistentTypeImports(_) => {
                Cow::Borrowed("@typescript-eslint/consistent-type-imports")
            }
            Self::TypeScriptExplicitMemberAccessibility(_) => {
                Cow::Borrowed("@typescript-eslint/explicit-member-accessibility")
            }
            Self::TypeScriptNoBaseToString(_) => {
                Cow::Borrowed("@typescript-eslint/no-base-to-string")
            }
            Self::TypeScriptNamingConvention(_) => {
                Cow::Borrowed("@typescript-eslint/naming-convention")
            }
            Self::TypeScriptNoShadow(_) => Cow::Borrowed("@typescript-eslint/no-shadow"),
            Self::TypeScriptNoUnusedVars(_) => Cow::Borrowed("@typescript-eslint/no-unused-vars"),
            Self::TypeScriptSwitchExhaustivenessCheck(_) => {
                Cow::Borrowed("@typescript-eslint/switch-exhaustiveness-check")
            }
            Self::SvelteBlockLang(_) => Cow::Borrowed("svelte/block-lang"),
            Self::SvelteNoRestrictedHtmlElements(_) => {
                Cow::Borrowed("svelte/no-restricted-html-elements")
            }
            Self::SvelteNoUnnecessaryStateWrap(_) => {
                Cow::Borrowed("svelte/no-unnecessary-state-wrap")
            }
            Self::UnicornConsistentJsonFileRead(_) => {
                Cow::Borrowed("unicorn/consistent-json-file-read")
            }
            Self::VueBlockLang(_) => Cow::Borrowed("vue/block-lang"),
            Self::UnicornFilenameCase(_) => Cow::Borrowed("unicorn/filename-case"),
            Self::UnicornNumericSeparatorsStyle(_) => {
                Cow::Borrowed("unicorn/numeric-separators-style")
            }
            Self::UnicornPreferUint8ArrayHex(_) => Cow::Borrowed("unicorn/prefer-uint8array-hex"),
            Self::UnusedImportsNoUnusedVars(_) => Cow::Borrowed("unused-imports/no-unused-vars"),
            Self::VueNoRestrictedHtmlElements(_) => {
                Cow::Borrowed("vue/no-restricted-html-elements")
            }
            Self::VueNoUndefProperties(_) => Cow::Borrowed("vue/no-undef-properties"),
        }
    }
}
impl Eq for Rule {}
impl PartialEq for Rule {
    fn eq(&self, other: &Self) -> bool {
        self.name() == other.name()
    }
}
impl Hash for Rule {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.name().hash(state);
    }
}

#[derive(Debug, Default, Deserializable)]
pub(crate) struct SvelteNoUnnecessaryStateWrapOptions {
    #[deserializable(rename = "additionalReactiveClasses")]
    pub(crate) additional_reactive_classes: Box<[Box<str>]>,
    #[deserializable(rename = "allowReassign")]
    pub(crate) allow_reassign: Option<bool>,
}

impl From<SvelteNoUnnecessaryStateWrapOptions>
    for biome_rule_options::no_svelte_unnecessary_state_wrap::NoSvelteUnnecessaryStateWrapOptions
{
    fn from(value: SvelteNoUnnecessaryStateWrapOptions) -> Self {
        Self {
            additional_reactive_classes: (!value.additional_reactive_classes.is_empty())
                .then_some(value.additional_reactive_classes),
            allow_reassign: value.allow_reassign,
        }
    }
}

/// A value that is either a single item or an array of items.
#[derive(Debug)]
pub(crate) struct OneOrMany<T>(pub(crate) Vec<T>);
impl<T: Deserializable> Deserializable for OneOrMany<T> {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        if value.visitable_type(ctx)? == DeserializableType::Array {
            Vec::deserialize(ctx, value, name).map(Self)
        } else {
            T::deserialize(ctx, value, name).map(|item| Self(vec![item]))
        }
    }
}
