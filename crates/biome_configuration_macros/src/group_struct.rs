use crate::to_capitalized;
use biome_ruledoc::{RuleSummaryFragment, parse_rule_summary};
use biome_string_case::Case;
use proc_macro2::{Ident, Literal, Span, TokenStream};
use quote::quote;
use std::collections::BTreeMap;

pub fn generate_group_struct(
    group: &str,
    rules: &BTreeMap<&'static str, biome_analyze::RuleMetadata>,
    kind: biome_analyze::RuleCategory,
) -> TokenStream {
    let mut lines_recommended_rule = Vec::new();
    let mut lines_non_domain_rule_as_filter = Vec::new();
    let mut lines_all_rule_as_filter = Vec::new();
    let mut lines_rule = Vec::new();
    let mut schema_lines_rules = Vec::new();
    let mut options_names = Vec::new();
    let options_names_mod = quote::format_ident!("{}_options_names", group);
    let mut rule_enabled_check_line = Vec::new();
    let mut rule_disabled_check_line = Vec::new();
    let mut get_rule_configuration_line = Vec::new();
    let mut rule_identifiers = Vec::new();
    let mut preset_rules_map: BTreeMap<String, Vec<TokenStream>> = BTreeMap::new();

    for (index, (rule, metadata)) in rules.iter().enumerate() {
        let summary = {
            let parsed = parse_rule_summary(metadata.docs);
            let mut docs = String::new();
            if let Some(summary) = parsed
                .summary()
                .unwrap_or_else(|error| panic!("Failed to lower documentation for {rule}: {error}"))
            {
                for fragment in summary.fragments() {
                    match fragment {
                        RuleSummaryFragment::Text(text) => docs.push_str(text),
                        RuleSummaryFragment::InlineCode(code) => {
                            // Escape `[` and `<` to obtain valid Markdown.
                            docs.push_str(&code.replace('[', "\\[").replace('<', "\\<"));
                        }
                        RuleSummaryFragment::SoftBreak => docs.push(' '),
                    }
                }
            }

            let kebab_rule_name = Case::Kebab.convert(rule);
            let url = if kind == biome_analyze::RuleCategory::Action {
                format!("https://biomejs.dev/assist/actions/{}", kebab_rule_name)
            } else {
                format!("https://biomejs.dev/linter/rules/{}", kebab_rule_name)
            };

            if !docs.is_empty() {
                let docs = docs.trim_end_matches('.');
                format!("{}.\nSee {}", docs, url)
            } else {
                format!("See {}", url)
            }
        };

        let rule_position = Literal::usize_unsuffixed(index);
        let rule_identifier = quote::format_ident!("{}", Case::Snake.convert(rule));
        let rule_config_type = quote::format_ident!(
            "{}",
            if kind == biome_analyze::RuleCategory::Action {
                "RuleAssistConfiguration"
            } else if metadata.fix_kind != biome_analyze::FixKind::None {
                "RuleFixConfiguration"
            } else {
                "RuleConfiguration"
            }
        );
        let rule_base_name = Ident::new(&Case::Snake.convert(rule), Span::call_site());
        let rule_name = Ident::new(
            &format!("{}Options", to_capitalized(rule)),
            Span::call_site(),
        );
        // Populate the preset map from both `metadata.recommended` (legacy)
        // and `metadata.rule_presets` (new). Both feed into the same map.
        if metadata.recommended && metadata.domains.is_empty() {
            preset_rules_map
                .entry("Recommended".to_string())
                .or_default()
                .push(quote! {
                    RuleFilter::Rule(Self::GROUP_NAME, Self::GROUP_RULES[#rule_position])
                });

            lines_recommended_rule.push(quote! {
                #rule
            });
        }
        for preset in metadata.rule_presets {
            let preset_name = format!("{preset:?}");
            preset_rules_map
                .entry(preset_name)
                .or_default()
                .push(quote! {
                    RuleFilter::Rule(Self::GROUP_NAME, Self::GROUP_RULES[#rule_position])
                });
        }
        if metadata.domains.is_empty() {
            lines_non_domain_rule_as_filter.push(quote! {
                RuleFilter::Rule(Self::GROUP_NAME, Self::GROUP_RULES[#rule_position])
            });
        }
        lines_all_rule_as_filter.push(quote! {
            RuleFilter::Rule(Self::GROUP_NAME, Self::GROUP_RULES[#rule_position])
        });
        lines_rule.push(quote! {
             #rule
        });
        let rule_option_type = quote! {
            biome_rule_options::#rule_base_name::#rule_name
        };

        // The JSON schema names the options of a rule after the rule,
        // also when the rule shares its options type with other rules.
        let options_name = rule_name.to_string();
        options_names.push(quote! {
            pub struct #rule_name;
            impl crate::analyzer::RuleOptionsName for #rule_name {
                const NAME: &'static str = #options_name;
                type Options = #rule_option_type;
            }
        });
        let schema_type = format!(
            "Option<{rule_config_type}<crate::analyzer::NamedRuleOptions<{options_names_mod}::{rule_name}>>>"
        );
        schema_lines_rules.push(quote! {
            #[doc = #summary]
            #[serde(skip_serializing_if = "Option::is_none")]
            #[cfg_attr(feature = "schema", schemars(with = #schema_type))]
            pub #rule_identifier: Option<#rule_config_type<#rule_option_type>>
        });

        rule_enabled_check_line.push(quote! {
            if let Some(rule) = self.#rule_identifier.as_ref()
                && rule.is_enabled()
            {
                index_set.insert(RuleFilter::Rule(
                    Self::GROUP_NAME,
                    Self::GROUP_RULES[#rule_position],
                ));
            }
        });
        rule_disabled_check_line.push(quote! {
            if let Some(rule) = self.#rule_identifier.as_ref()
                && rule.is_disabled()
            {
                index_set.insert(RuleFilter::Rule(
                    Self::GROUP_NAME,
                    Self::GROUP_RULES[#rule_position],
                ));
            }
        });

        get_rule_configuration_line.push(quote! {
            #rule => self.#rule_identifier.as_ref().map(|conf| (conf.level(), conf.get_options()))
        });

        rule_identifiers.push(rule_identifier);
    }

    // Generate per-preset constants and match arms for preset_as_filters.
    // Every RulePreset variant must have a match arm, even if no rules declare it.
    // The "Recommended" entry is populated from both `metadata.recommended` (legacy bool)
    // and `metadata.rule_presets` (new), so they share a single constant.
    let all_preset_variants = &["Recommended"];
    let mut preset_const_declarations = Vec::new();
    let mut preset_match_arms = Vec::new();
    for variant_name in all_preset_variants {
        let variant_name = variant_name.to_string();
        let const_name = Ident::new(
            &format!("{}_RULES_AS_FILTERS", Case::Constant.convert(&variant_name)),
            Span::call_site(),
        );
        let preset_variant = Ident::new(&variant_name, Span::call_site());
        let filters = preset_rules_map
            .get(&variant_name)
            .cloned()
            .unwrap_or_default();
        preset_const_declarations.push(quote! {
            const #const_name: &'static [RuleFilter<'static>] = &[
                #( #filters ),*
            ];
        });
        preset_match_arms.push(quote! {
            RulePreset::#preset_variant => Self::#const_name
        });
    }

    let group_pascal_ident = Ident::new(&to_capitalized(group), Span::call_site());
    let nursery_preset_schema_skip = if group == "nursery" {
        quote! {
            #[cfg_attr(feature = "schema", schemars(skip))]
        }
    } else {
        TokenStream::new()
    };

    let get_configuration_function = if kind == biome_analyze::RuleCategory::Action {
        quote! {
            pub(crate) fn get_rule_configuration(&self, rule_name: &str) -> Option<(RuleAssistPlainConfiguration, Option<RuleOptions>)> {
                match rule_name {
                    #( #get_rule_configuration_line, )*
                    _ => None
                }
            }
        }
    } else {
        quote! {
            fn get_rule_configuration(&self, rule_name: &str) -> Option<(RulePlainConfiguration, Option<RuleOptions>)> {
                match rule_name {
                    #( #get_rule_configuration_line, )*
                    _ => None
                }
            }
        }
    };

    if kind == biome_analyze::RuleCategory::Action {
        quote! {
            #[cfg(feature = "schema")]
            mod #options_names_mod {
                #( #options_names )*
            }

            #[derive(Clone, Debug, Default, Deserializable, Eq, Merge, PartialEq, Serialize)]
            #[cfg_attr(feature = "schema", derive(JsonSchema))]
            #[serde(rename_all = "camelCase", default, deny_unknown_fields)]
            /// Configures one group of assist actions.
            pub struct #group_pascal_ident {
                /// Enables or disables the recommended actions in this group. The group's `preset`
                /// setting takes precedence when both options are set.
                #[serde(skip_serializing_if = "Option::is_none")]
                pub recommended: Option<bool>,

                /// Selects the baseline set of assist actions for this group. `recommended` enables
                /// the group's recommended actions, `all` enables all actions in the group, and
                /// `none` starts with no actions enabled in the group. Explicit action settings
                /// override this group preset, which overrides `assist.actions.preset` for the group.
                #[serde(skip_serializing_if = "Option::is_none")]
                pub preset: Option<PresetConfig>,

                #( #schema_lines_rules ),*
            }

            impl #group_pascal_ident {

                const GROUP_NAME: &'static str = #group;
                pub(crate) const GROUP_RULES: &'static [&'static str] = &[
                    #( #lines_rule ),*
                ];

                const ALL_RULES_AS_FILTERS: &'static [RuleFilter<'static>] = &[
                    #( #lines_all_rule_as_filter ),*
                ];

                #( #preset_const_declarations )*

                pub(crate) fn recommended_rules_as_filters() -> &'static [RuleFilter<'static>] {
                    Self::RECOMMENDED_RULES_AS_FILTERS
                }

                pub(crate) fn preset_as_filters(preset: PresetConfig) -> &'static [RuleFilter<'static>] {
                    match preset {
                        PresetConfig::None => &[],
                        PresetConfig::All => Self::ALL_RULES_AS_FILTERS,
                        PresetConfig::FromAnalyzer(analyzer) => match analyzer {
                            #( #preset_match_arms ),*
                        }
                    }
                }

                /// Retrieves the recommended rules
                fn is_preset_recommended(&self) -> bool {
                    if matches!(self.recommended, Some(true)) {
                        return true
                    }
                    self.preset.as_ref().is_some_and(|p| p.is_recommended())
                }

                pub(crate) fn is_recommended_unset(&self) -> bool {
                    self.recommended.is_none() && self.preset.is_none()
                }

                pub(crate) fn get_enabled_rules(&self) -> FxHashSet<RuleFilter<'static>> {
                   let mut index_set = FxHashSet::default();
                   #( #rule_enabled_check_line )*
                   index_set
                }

                pub(crate) fn get_disabled_rules(&self) -> FxHashSet<RuleFilter<'static>> {
                   let mut index_set = FxHashSet::default();
                   #( #rule_disabled_check_line )*
                   index_set
                }

                /// Checks if, given a rule name, matches one of the rules contained in this category
                pub(crate) fn has_rule(rule_name: &str) -> Option<&'static str> {
                    Some(Self::GROUP_RULES[Self::GROUP_RULES.binary_search(&rule_name).ok()?])
                }

                /// Select preset rules
                // Preset rules shouldn't populate disabled rules
                // because that will make specific rules cannot be enabled later.
                pub(crate) fn collect_preset_rules(
                    &self,
                    parent_preset: PresetConfig,
                    enabled_rules: &mut FxHashSet<RuleFilter<'static>>,
                ) {
                    // Resolve the effective preset: group's own takes priority, then parent.
                    let effective_preset = if let Some(preset) = &self.preset {
                        preset.clone()
                    } else if matches!(self.recommended, Some(true)) {
                        PresetConfig::FromAnalyzer(RulePreset::Recommended)
                    } else if self.recommended.is_none() {
                        parent_preset
                    } else {
                        // recommended: false
                        PresetConfig::None
                    };
                    enabled_rules.extend(Self::preset_as_filters(effective_preset));
                }

                #get_configuration_function
            }
        }
    } else {
        quote! {
            #[cfg(feature = "schema")]
            mod #options_names_mod {
                #( #options_names )*
            }

            #[derive(Clone, Default, Deserializable, Eq, Merge, PartialEq, Serialize)]
            #[cfg_attr(feature = "schema", derive(JsonSchema))]
            #[serde(rename_all = "camelCase", default, deny_unknown_fields)]
            /// Configures all rules in one lint group.
            pub struct #group_pascal_ident {
                /// Enables or disables the recommended rules in a non-nursery group. The group's
                /// `preset` setting takes precedence when both options are set.
                #nursery_preset_schema_skip
                #[serde(skip_serializing_if = "Option::is_none")]
                pub recommended: Option<bool>,

                /// Selects the baseline set of lint rules for a non-nursery group. `recommended`
                /// enables the group's recommended rules, `all` enables all rules in the group, and
                /// `none` starts with no rules enabled in the group. Explicit rule settings override
                /// this group preset, which overrides `linter.rules.preset` for the group.
                #nursery_preset_schema_skip
                #[serde(skip_serializing_if = "Option::is_none")]
                pub preset: Option<PresetConfig>,

                #( #schema_lines_rules ),*
            }

            impl std::fmt::Debug for #group_pascal_ident {
                #[inline(never)]
                fn fmt(&self, fmt: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                    let mut group = fmt.debug_struct(stringify!(#group_pascal_ident));
                    group.field("recommended", &self.recommended);
                    group.field("preset", &self.preset);
                    #(group.field(stringify!(#rule_identifiers), &self.#rule_identifiers);)*

                    group.finish()
                }
            }

            impl #group_pascal_ident {

                const GROUP_NAME: &'static str = #group;
                pub(crate) const GROUP_RULES: &'static [&'static str] = &[
                    #( #lines_rule ),*
                ];

                const NON_DOMAIN_RULES_AS_FILTERS: &'static [RuleFilter<'static>] = &[
                    #( #lines_non_domain_rule_as_filter ),*
                ];

                const ALL_RULES_AS_FILTERS: &'static [RuleFilter<'static>] = &[
                    #( #lines_all_rule_as_filter ),*
                ];

                #( #preset_const_declarations )*

            }

            impl RuleGroupExt for #group_pascal_ident {
                fn is_preset_recommended(&self) -> bool {
                    if matches!(self.recommended, Some(true)) {
                        return true
                    }
                    self.preset.as_ref().is_some_and(|p| p.is_recommended())
                }

                fn is_recommended_unset(&self) -> bool {
                    self.recommended.is_none() && self.preset.is_none()
                }


                fn get_enabled_rules(&self) -> FxHashSet<RuleFilter<'static>> {
                   let mut index_set = FxHashSet::default();
                   #( #rule_enabled_check_line )*
                   index_set
                }

                fn get_disabled_rules(&self) -> FxHashSet<RuleFilter<'static>> {
                   let mut index_set = FxHashSet::default();
                   #( #rule_disabled_check_line )*
                   index_set
                }

                /// Checks if, given a rule name, matches one of the rules contained in this category
                fn has_rule(rule_name: &str) -> Option<&'static str> {
                    Some(Self::GROUP_RULES[Self::GROUP_RULES.binary_search(&rule_name).ok()?])
                }

                fn recommended_rules_as_filters() -> &'static [RuleFilter<'static>] {
                    Self::RECOMMENDED_RULES_AS_FILTERS
                }

                fn non_domain_rules_as_filters() -> &'static [RuleFilter<'static>] {
                    Self::NON_DOMAIN_RULES_AS_FILTERS
                }

                fn all_rules_as_filters() -> &'static [RuleFilter<'static>] {
                    Self::ALL_RULES_AS_FILTERS
                }

                fn preset_as_filters(preset: PresetConfig) -> &'static [RuleFilter<'static>] {
                    match preset {
                        PresetConfig::None => &[],
                        PresetConfig::All => Self::all_rules_as_filters(),
                        PresetConfig::FromAnalyzer(analyzer) => match analyzer {
                            #( #preset_match_arms ),*
                        }
                    }
                }

                /// Select preset rules
                // Preset rules shouldn't populate disabled rules
                // because that will make specific rules cannot be enabled later.
                fn collect_preset_rules(
                    &self,
                    parent_preset: PresetConfig,
                    enabled_rules: &mut FxHashSet<RuleFilter<'static>>,
                ) {
                    // Resolve the effective preset: group's own takes priority, then parent.
                    let effective_preset = if let Some(preset) = &self.preset {
                        preset.clone()
                    } else if matches!(self.recommended, Some(true)) {
                        PresetConfig::FromAnalyzer(RulePreset::Recommended)
                    } else if self.recommended.is_none() {
                        parent_preset
                    } else {
                        // recommended: false
                        PresetConfig::None
                    };
                    enabled_rules.extend(Self::preset_as_filters(effective_preset));
                }

                fn set_recommended(&mut self, value: Option<bool>) {
                    self.recommended = value;
                }

                #get_configuration_function
            }

            impl From<GroupPlainConfiguration> for #group_pascal_ident {
                fn from(value: GroupPlainConfiguration) -> Self {
                    Self {
                        recommended: None,
                        preset: None,
                        #( #rule_identifiers: Some(value.into()), )*
                    }
                }
            }
        }
    }
}
