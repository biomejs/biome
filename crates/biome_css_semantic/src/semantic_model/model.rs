use biome_css_syntax::{
    AnyCssRoot, CssComplexSelector, CssComposesPropertyValue, CssCompoundSelector,
    CssContainerAtRule, CssCustomPropertyValue, CssDashedIdentifier, CssDeclaration,
    CssGenericComponentValueList, CssIdentifier, CssLegacyFilterValue, CssMediaAtRule,
    CssNestedQualifiedRule, CssQualifiedRule, CssScopeAtRule, CssStartingStyleAtRule,
    CssSupportsAtRule, CssSyntaxKind, CssSyntaxNode, CssSyntaxToken, ScssAtRootAtRule,
    ScssExpression, ScssIncludeAtRule, ScssMixinAtRule, ScssPartialCombinatorSelector,
    decode_css_identifier, property_syntax::PropertySyntaxResult,
};
use biome_rowan::{
    AstNode, AstPtr, Direction, SendNode, SyntaxKind, SyntaxResult, Text, TextRange, TextSize,
    TokenText, declare_node_union,
};
use biome_string_case::StrOnlyExtension;
use rustc_hash::FxHashMap;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::sync::Arc;

use super::SyntheticCustomProperty;

/// The façade for all semantic information of a CSS document.
///
/// This struct provides access to the root, rules, and individual nodes of the CSS document.
/// It holds a reference-counted pointer to the internal `SemanticModelData`.
#[derive(Clone, Debug)]
pub struct SemanticModel {
    pub(crate) data: Arc<SemanticModelData>,
}

impl SemanticModel {
    pub(crate) fn new(data: SemanticModelData) -> Self {
        Self {
            data: Arc::new(data),
        }
    }

    pub fn root(&self) -> AnyCssRoot {
        self.data.root()
    }

    /// Returns custom properties supplied by the embedding host.
    pub fn synthetic_custom_properties(&self) -> &[SyntheticCustomProperty] {
        &self.data.synthetic_custom_properties
    }

    /// Whether the host may supply additional custom properties.
    pub fn custom_properties_are_open(&self) -> bool {
        self.data.custom_properties_open
    }

    /// Returns all top-level rules in the CSS document.
    pub fn rules(&self) -> Vec<Rule> {
        self.data
            .top_level_rule_ids
            .iter()
            .filter_map(|id| self.rule(*id))
            .collect()
    }

    pub fn global_custom_variables(&self) -> GlobalCustomVariables<'_> {
        GlobalCustomVariables { data: &self.data }
    }

    /// Returns the declarations of the root's own declaration block, such as a `style` attribute
    /// or the top level of a CSS-in-JS template. A stylesheet has none.
    pub fn root_declarations(&self) -> impl Iterator<Item = CssModelDeclaration> + '_ {
        self.data
            .root_declarations
            .iter()
            .map(|declaration| CssModelDeclaration::from_data(self.data.clone(), declaration))
    }

    /// Returns the static prefixes of interpolated custom property names, such as `--color-` for
    /// `--color-#{$name}`, with the range of each name.
    pub fn custom_property_prefixes(&self) -> &[(Text, TextRange)] {
        &self.data.custom_property_prefixes
    }

    /// Returns declarations that assign values to custom properties.
    pub fn custom_property_declarations(&self) -> impl Iterator<Item = CssModelDeclaration> + '_ {
        self.data
            .root_declarations
            .iter()
            .chain(&self.data.scss_mixin_declarations)
            .filter(|declaration| {
                decode_css_identifier(declaration.property_name.text()).starts_with("--")
            })
            .map(|declaration| CssModelDeclaration::from_data(self.data.clone(), declaration))
            .chain(self.data.all_rules.iter().flat_map(|rule| {
                rule.declarations
                    .iter()
                    .enumerate()
                    .filter(|(_, declaration)| {
                        decode_css_identifier(declaration.property_name.text()).starts_with("--")
                    })
                    .map(|(index, _)| CssModelDeclaration::new(self.data.clone(), rule.id, index))
            }))
    }

    pub fn get_rule_by_id(&self, id: &RuleId) -> Option<Rule> {
        self.rule(*id)
    }

    /// Returns the rule that contains the given range.
    pub fn get_rule_by_range(&self, target_range: TextRange) -> Option<Rule> {
        // Generally, this function narrows down the search before finding the most specific rule for better performance.
        // But when the target range starts from 0, the BTreeMap's range method may not work as expected due to
        // the comparison semantics of TextRange.

        // Handle the edge case where the target range starts from 0.
        let rule_id = if target_range.start() == TextSize::from(0) {
            self.data
                .range_to_rule_id
                .iter()
                .rev()
                .find(|&(&range, _)| range.contains_range(target_range))
                .map(|(_, id)| id)
        } else {
            self.data
                .range_to_rule_id
                .range(..=target_range)
                .rev()
                .find(|&(&range, _)| range.contains_range(target_range))
                .map(|(_, id)| id)
        };
        rule_id.and_then(|id| self.rule(*id))
    }

    /// Returns the declarations of the rule that contains the given range, or the
    /// [root declarations](Self::root_declarations) when no rule contains it.
    pub fn get_declarations_by_range(&self, target_range: TextRange) -> Vec<CssModelDeclaration> {
        match self.get_rule_by_range(target_range) {
            Some(rule) => rule.declarations,
            None => self.root_declarations().collect(),
        }
    }

    /// Returns the declarations in scope at the given range: those of the rule that contains
    /// it, then those of each ancestor rule from the innermost outwards, then the
    /// [root declarations](Self::root_declarations).
    pub fn get_ancestor_declarations_by_range(
        &self,
        target_range: TextRange,
    ) -> impl Iterator<Item = CssModelDeclaration> + '_ {
        std::iter::successors(self.get_rule_by_range(target_range), |rule| {
            rule.parent_id().and_then(|id| self.rule(id))
        })
        .flat_map(|rule| rule.declarations)
        .chain(self.root_declarations())
    }

    /// Returns an iterator over the specificity of all rules in source order.
    pub fn specificity_of_rules(&self) -> impl Iterator<Item = Specificity> + '_ {
        self.data
            .range_to_rule_id
            .values()
            .filter_map(|id| self.rule(*id))
            .flat_map(|rule| rule.selectors().to_vec())
            .map(|selector| selector.specificity())
    }

    /// Returns whether the document declares an SCSS `@function` named `name`.
    ///
    /// Sass treats `-` and `_` as the same character in function names, so
    /// `my_function` matches `@function my-function`.
    pub fn has_scss_function(&self, name: &str) -> bool {
        self.data
            .scss_function_names
            .binary_search_by(|declared| compare_scss_function_names(declared.text(), name))
            .is_ok()
    }

    /// Returns the `@mixin` in this document that `include` refers to, or `None` if there is none,
    /// such as for `@include theme.button`.
    ///
    /// This picks the last matching mixin declared in a block that encloses `include` and defined
    /// before `called_at`, where the include is evaluated. That's normally the start of `include`
    /// itself, but an include in a mixin body is evaluated at the outermost `@include` it's reached
    /// through.
    pub fn scss_mixin_for_include(
        &self,
        include: &ScssIncludeAtRule,
        called_at: TextSize,
    ) -> Option<ScssMixinAtRule> {
        let name = include
            .name()
            .ok()?
            .as_css_identifier()?
            .value_token()
            .ok()?;
        let include_range = include.syntax().text_trimmed_range();
        self.data
            .scss_mixins
            .iter()
            .filter(|mixin| {
                mixin.range.end() <= called_at
                    && mixin.scope.contains_range(include_range)
                    && compare_scss_function_names(mixin.name.text(), name.text_trimmed())
                        == Ordering::Equal
            })
            .max_by_key(|mixin| mixin.range.start())
            .map(|mixin| mixin.node.to_node(self.data.root().syntax()))
    }

    pub fn is_media_rule(&self, rule: &Rule) -> bool {
        matches!(rule.node(&self.root()), AnyRuleStart::CssMediaAtRule(_))
    }

    fn rule(&self, id: RuleId) -> Option<Rule> {
        let rule = self.data.all_rules.get(id.index())?;
        Some(Rule::new(self.data.clone(), rule))
    }

    pub(crate) fn all_rules(&self) -> Vec<Rule> {
        self.data
            .all_rules
            .iter()
            .map(|rule| Rule::new(self.data.clone(), rule))
            .collect()
    }
}

/// Contains the internal data of a `SemanticModel`.
///
/// This struct holds the root of the CSS document, a mapping of nodes by their range,
/// and a list of all rules in the document.
#[derive(Debug)]
pub(crate) struct SemanticModelData {
    pub(crate) root: SendNode,
    pub(crate) synthetic_custom_properties: Vec<SyntheticCustomProperty>,
    pub(crate) custom_properties_open: bool,
    /// Single source of truth for all rules, indexed by RuleId
    pub(crate) all_rules: Vec<RuleData>,
    /// IDs of top-level rules only
    pub(crate) top_level_rule_ids: Vec<RuleId>,
    /// Declarations parsed outside a rule, such as declarations in a `style` attribute or at the
    /// top level of a CSS-in-JS template.
    pub(crate) root_declarations: Vec<CssModelDeclarationData>,
    /// Declarations in an SCSS mixin body or `@include` block outside a rule. Where they apply
    /// depends on the `@include` site, so only custom property lookups read them.
    pub(crate) scss_mixin_declarations: Vec<CssModelDeclarationData>,
    /// The static prefixes of interpolated custom property names, such as `--color-` for
    /// `--color-#{$name}`, with the range of each name.
    pub(crate) custom_property_prefixes: Vec<(Text, TextRange)>,
    /// Custom property names declared in `:root` or by an `@property` rule.
    ///
    /// The associated data retains the `:root` declaration. `@property` data is
    /// stored separately because the same name may be declared more than once.
    pub(crate) global_custom_variables: FxHashMap<TokenText, CssGlobalCustomVariableData>,
    /// Every authored `@property` rule in source order, including declarations
    /// shadowed by a later rule with the same name.
    pub(crate) at_property_rules: Vec<CssPropertyAtRuleData>,
    /// Maps each authored `@property` rule range to its index.
    pub(crate) at_property_by_range: FxHashMap<TextRange, usize>,
    /// The last `@property` rule with the required registration descriptors for each name.
    ///
    /// Each value indexes the last matching declaration in
    /// [`Self::at_property_rules`].
    pub(crate) last_at_property_by_name: FxHashMap<TokenText, usize>,
    /// The names of the SCSS `@function` rules declared anywhere in the
    /// document, sorted by [compare_scss_function_names].
    pub(crate) scss_function_names: Vec<TokenText>,
    /// The SCSS `@mixin` rules declared anywhere in the document, in source order.
    pub(crate) scss_mixins: Vec<ScssMixinData>,
    /// Map from text range to RuleId
    pub(crate) range_to_rule_id: BTreeMap<TextRange, RuleId>,
}

impl SemanticModelData {
    pub(crate) fn root(&self) -> AnyCssRoot {
        self.root.to_language_root::<AnyCssRoot>()
    }
}

impl PartialEq for SemanticModel {
    fn eq(&self, other: &Self) -> bool {
        let self_rules = self.all_rules();
        let other_rules = other.all_rules();
        let self_root = self.data.root();
        let other_root = other.data.root();

        self.data.synthetic_custom_properties.len() == other.data.synthetic_custom_properties.len()
            && self
                .data
                .synthetic_custom_properties
                .iter()
                .zip(&other.data.synthetic_custom_properties)
                .all(|(this, other)| this.name() == other.name())
            && self.data.custom_properties_open == other.data.custom_properties_open
            && self_rules.len() == other_rules.len()
            && self_rules
                .iter()
                .zip(other_rules.iter())
                .all(|(self_rule, other_rule)| self_rule == other_rule)
            && self.data.top_level_rule_ids == other.data.top_level_rule_ids
            && self.data.root_declarations.len() == other.data.root_declarations.len()
            && self
                .data
                .root_declarations
                .iter()
                .zip(&other.data.root_declarations)
                .all(|(this, other)| this.semantic_eq(other, &self_root, &other_root))
            && self.data.scss_mixin_declarations.len() == other.data.scss_mixin_declarations.len()
            && self
                .data
                .scss_mixin_declarations
                .iter()
                .zip(&other.data.scss_mixin_declarations)
                .all(|(this, other)| this.semantic_eq(other, &self_root, &other_root))
            && self
                .data
                .custom_property_prefixes
                .iter()
                .map(|(prefix, _)| prefix)
                .eq(other
                    .data
                    .custom_property_prefixes
                    .iter()
                    .map(|(prefix, _)| prefix))
            && self.data.range_to_rule_id.len() == other.data.range_to_rule_id.len()
            && self.data.at_property_rules.len() == other.data.at_property_rules.len()
            && self
                .data
                .at_property_rules
                .iter()
                .zip(&other.data.at_property_rules)
                .all(|(this, other)| this.semantic_eq(other, &self_root, &other_root))
            && self.data.scss_function_names == other.data.scss_function_names
            && self.data.scss_mixins == other.data.scss_mixins
            && self.data.global_custom_variables.len() == other.data.global_custom_variables.len()
            && self.data.global_custom_variables.iter().all(|(key, val)| {
                other
                    .data
                    .global_custom_variables
                    .get(key)
                    .is_some_and(|other_val| val.semantic_eq(other_val, &self_root, &other_root))
            })
    }
}

/// Stored data for an SCSS `@mixin` rule.
#[derive(Debug, Clone, Eq, PartialEq)]
pub(crate) struct ScssMixinData {
    pub(crate) name: TokenText,
    pub(crate) node: AstPtr<ScssMixinAtRule>,
    /// The range of the at-rule, including its `@`.
    pub(crate) range: TextRange,
    /// The range of the block or list the mixin is declared in, which bounds where it is visible.
    pub(crate) scope: TextRange,
}

/// Stored data for a CSS rule.
#[derive(Debug, Clone)]
pub(crate) struct RuleData {
    pub(crate) id: RuleId,
    pub(crate) node: AstPtr<AnyRuleStart>,
    pub(crate) range: TextRange,
    /// The selectors associated with this rule.
    pub(crate) selectors: Vec<SelectorData>,
    /// The declarations within this rule.
    pub(crate) declarations: Vec<CssModelDeclarationData>,
    /// The id of the parent rule
    pub(crate) parent_id: Option<RuleId>,
    /// The ids of the child rules
    pub(crate) child_ids: Vec<RuleId>,
    /// Specificity context of this rule
    /// See https://drafts.csswg.org/selectors-4/#specificity-rules
    pub(crate) specificity: Specificity,
}

/// Represents a CSS rule set, including its selectors, declarations, and nested rules.
///
/// ┌─ Rule Set ──────────────────────────┐
/// │                                     │
/// │  p {                ← Selector      │
/// │    color: red;      ← Declaration   │
/// │     │       │                       │
/// │     │       └─ Value                │
/// │     └─ Property                     |
/// |                                     |
/// │    .child {         ← children      │
/// │      color: blue;                   |
/// |    }                                |
/// │  }                                  │
/// └─────────────────────────────────────┘
///
#[derive(Debug, Clone)]
pub struct Rule {
    pub(crate) data: Arc<SemanticModelData>,
    pub(crate) id: RuleId,
    pub(crate) node: AstPtr<AnyRuleStart>,
    pub(crate) range: TextRange,
    /// The selectors associated with this rule.
    pub(crate) selectors: Vec<Selector>,
    /// The declarations within this rule.
    pub(crate) declarations: Vec<CssModelDeclaration>,
    /// The id of the parent rule
    pub(crate) parent_id: Option<RuleId>,
    /// Specificity context of this rule
    /// See https://drafts.csswg.org/selectors-4/#specificity-rules
    pub(crate) specificity: Specificity,
}

impl PartialEq for Rule {
    fn eq(&self, other: &Self) -> bool {
        self.specificity == other.specificity
            && self.id == other.id
            && self.parent_id == other.parent_id
            && self.child_ids() == other.child_ids()
            && self.selectors.len() == other.selectors.len()
            && self
                .selectors
                .iter()
                .zip(other.selectors.iter())
                .all(|(s, o)| s == o)
            && self.declarations.len() == other.declarations.len()
            && self
                .declarations
                .iter()
                .zip(other.declarations.iter())
                .all(|(s, o)| s == o)
    }
}

impl Rule {
    fn new(data: Arc<SemanticModelData>, rule: &RuleData) -> Self {
        let selectors = rule
            .selectors
            .iter()
            .enumerate()
            .map(|(index, _)| Selector::new(data.clone(), rule.id, index))
            .collect();
        let declarations = rule
            .declarations
            .iter()
            .enumerate()
            .map(|(index, _)| CssModelDeclaration::new(data.clone(), rule.id, index))
            .collect();

        Self {
            data,
            id: rule.id,
            node: rule.node.clone(),
            range: rule.range,
            selectors,
            declarations,
            parent_id: rule.parent_id,
            specificity: rule.specificity,
        }
    }

    pub fn id(&self) -> RuleId {
        self.id
    }

    pub fn node(&self, _css_root: &AnyCssRoot) -> AnyRuleStart {
        self.node.to_node(self.data.root().syntax())
    }

    pub fn range(&self, _css_root: &AnyCssRoot) -> TextRange {
        self.range
    }

    pub fn selectors(&self) -> &[Selector] {
        &self.selectors
    }

    pub fn declarations(&self) -> &[CssModelDeclaration] {
        &self.declarations
    }

    pub fn parent_id(&self) -> Option<RuleId> {
        self.parent_id
    }

    pub fn child_ids(&self) -> &[RuleId] {
        &self.data.all_rules[self.id.index()].child_ids
    }

    pub fn specificity(&self) -> Specificity {
        self.specificity
    }
}

declare_node_union! {
    pub AnyRuleStart = CssQualifiedRule | CssNestedQualifiedRule | CssContainerAtRule | CssMediaAtRule | CssScopeAtRule | CssStartingStyleAtRule | CssSupportsAtRule | ScssAtRootAtRule
}

impl AnyRuleStart {
    pub fn text_trimmed_range(&self) -> TextRange {
        match self {
            Self::CssQualifiedRule(node) => node.syntax().text_trimmed_range(),
            Self::CssNestedQualifiedRule(node) => node.syntax().text_trimmed_range(),
            Self::CssContainerAtRule(node) => node.syntax().text_trimmed_range(),
            Self::CssMediaAtRule(node) => node.syntax().text_trimmed_range(),
            Self::CssScopeAtRule(node) => node.syntax().text_trimmed_range(),
            Self::CssStartingStyleAtRule(node) => node.syntax().text_trimmed_range(),
            Self::CssSupportsAtRule(node) => node.syntax().text_trimmed_range(),
            Self::ScssAtRootAtRule(node) => node.syntax().text_trimmed_range(),
        }
    }
}

declare_node_union! {
    pub AnyCssSelectorLike = CssCompoundSelector | CssComplexSelector | ScssPartialCombinatorSelector
}

/// A resolved CSS selector represented as an ordered sequence of `(kind, text)` pairs.
///
/// Rather than building a string, the resolved selector stores the sequence of
/// tokens that make up the selector after nesting/`&` resolution. This avoids
/// string allocation and trivia contamination: only non-trivia tokens are stored,
/// so embedded whitespace or comments in the source do not affect equality.
///
/// The kind is stored alongside each token text so that the `Display` impl can
/// reconstruct the canonical whitespace representation:
/// - `CSS_SPACE_LITERAL` tokens are emitted as-is (they are already a space).
/// - Explicit combinator tokens (`>`, `+`, `~`, `||`) are surrounded by spaces.
/// - All other tokens are emitted without surrounding spaces.
///
/// For a top-level selector like `.foo > .bar` the token pairs are
/// `[(DOT, ".foo"), (CSS_SPACE_LITERAL_OR_GT, ">"), (DOT, ".bar")]`.
///
/// Two `ResolvedSelector`s are equal when all their `(kind, text)` pairs match,
/// enabling duplicate-selector detection without any string allocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedSelector(pub(crate) Vec<(CssSyntaxKind, TokenText)>);

impl ResolvedSelector {
    /// Returns an iterator over the `(kind, text)` pairs that make up this selector.
    pub fn tokens(&self) -> impl Iterator<Item = &(CssSyntaxKind, TokenText)> {
        self.0.iter()
    }

    /// Returns `true` if `kind` represents a combinator token (explicit or implicit).
    ///
    /// Combinator tokens separate compound selectors. `CSS_SPACE_LITERAL` is the
    /// implicit descendant combinator; the others are explicit.
    pub fn is_combinator(kind: CssSyntaxKind) -> bool {
        matches!(
            kind,
            CssSyntaxKind::CSS_SPACE_LITERAL
                | CssSyntaxKind::R_ANGLE
                | CssSyntaxKind::PLUS
                | CssSyntaxKind::TILDE
                | CssSyntaxKind::PIPE2
        )
    }

    /// Returns `true` if `kind` represents an explicit CSS combinator
    /// that should be surrounded by spaces when displayed.
    fn is_explicit_combinator(kind: CssSyntaxKind) -> bool {
        matches!(
            kind,
            CssSyntaxKind::R_ANGLE
                | CssSyntaxKind::PLUS
                | CssSyntaxKind::TILDE
                | CssSyntaxKind::PIPE2
        )
    }

    /// Returns the compound selectors, split at top-level combinators.
    pub fn compounds(&self) -> CompoundSelectorIterator<'_> {
        CompoundSelectorIterator { tokens: &self.0 }
    }

    /// Returns whether the selector contains an SCSS placeholder (`%name`) or interpolation
    /// (`#{...}`), whose emitted selector depends on SCSS evaluation. A `%` or `#{` inside a plain
    /// quoted string doesn't count.
    pub fn requires_scss_evaluation(&self) -> bool {
        self.0
            .iter()
            .any(|(kind, _)| *kind == CssSyntaxKind::PERCENT)
            || self.0.windows(2).any(|pair| {
                matches!(
                    pair,
                    [(CssSyntaxKind::HASH, _), (CssSyntaxKind::L_CURLY, _)]
                )
            })
    }

    /// Returns the last compound selector, which holds the element the selector styles, or `None`
    /// for an empty selector.
    ///
    /// ```css
    /// .a ul li:hover {}
    ///       ^^^^^^^^
    /// ```
    pub fn subject(&self) -> Option<CompoundSelector<'_>> {
        self.compounds().last()
    }

    /// Produces a normalized string representation of this selector for use in
    /// duplicate-selector comparison.
    ///
    /// Normalization follows the same rules as stylelint's `normalizeSelector`:
    ///
    /// 1. **Whitespace**: already stripped (trivia excluded from token list).
    /// 2. **Type selector case**: HTML tag names are case-insensitive, so bare
    ///    type selectors (`div`, `SPAN`, `P`) are lowercased.
    /// 3. **Compound selector ordering**: within a compound selector, the simple
    ///    selectors are sorted by [SimpleSelector::cmp_in_compound], so that
    ///    `.a.b` and `.b.a` are considered equal.
    ///
    /// The combinator representation is canonical: space-literal becomes `" "`,
    /// explicit combinators keep their text with surrounding spaces.
    pub fn normalize(&self) -> String {
        let mut result = String::new();
        let mut simple_selectors = Vec::new();
        for compound in self.compounds() {
            match compound.combinator() {
                Some((CssSyntaxKind::CSS_SPACE_LITERAL, _)) => result.push(' '),
                Some((_, text)) => {
                    result.push(' ');
                    result.push_str(text);
                    result.push(' ');
                }
                None => {}
            }
            simple_selectors.clear();
            simple_selectors.extend(compound.simple_selectors());
            simple_selectors.sort_unstable_by(SimpleSelector::cmp_in_compound);
            for selector in &simple_selectors {
                selector.write_normalized(&mut result);
            }
        }
        result
    }
}

/// Returns where the first selector in `tokens` ends: the index of the next token after the first
/// for which `starts` returns `true`, or the length of `tokens`. Tokens inside parentheses,
/// brackets and braces are skipped.
fn first_selector_end(
    tokens: &[(CssSyntaxKind, TokenText)],
    starts: fn(CssSyntaxKind) -> bool,
) -> usize {
    let mut depth = 0u32;
    for (index, (kind, _)) in tokens.iter().enumerate() {
        if index > 0 && depth == 0 && starts(*kind) {
            return index;
        }
        match kind {
            CssSyntaxKind::L_PAREN | CssSyntaxKind::L_BRACK | CssSyntaxKind::L_CURLY => {
                depth += 1;
            }
            CssSyntaxKind::R_PAREN | CssSyntaxKind::R_BRACK | CssSyntaxKind::R_CURLY => {
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
    }
    tokens.len()
}

/// Returned by [ResolvedSelector::compounds].
///
/// Combinators inside functional pseudo-classes, such as `>` in `:has(.a > .b)`, don't split.
/// In a selector that starts with a combinator, such as `> .a`, the first compound carries it.
pub struct CompoundSelectorIterator<'a> {
    tokens: &'a [(CssSyntaxKind, TokenText)],
}

impl<'a> Iterator for CompoundSelectorIterator<'a> {
    type Item = CompoundSelector<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.tokens.is_empty() {
            return None;
        }
        let end = first_selector_end(self.tokens, ResolvedSelector::is_combinator);
        let (compound, rest) = self.tokens.split_at(end);
        self.tokens = rest;
        Some(match compound {
            [first, tokens @ ..] if ResolvedSelector::is_combinator(first.0) => CompoundSelector {
                combinator: Some(first),
                tokens,
            },
            tokens => CompoundSelector {
                combinator: None,
                tokens,
            },
        })
    }
}

/// Returned by [CompoundSelector::simple_selectors].
///
/// A suffix added through SCSS nesting stays part of the selector it extends, so `&--x`
/// under `.a` yields the single class selector `.a--x`.
pub struct SimpleSelectorIterator<'a> {
    tokens: &'a [(CssSyntaxKind, TokenText)],
}

impl<'a> Iterator for SimpleSelectorIterator<'a> {
    type Item = SimpleSelector<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.tokens.is_empty() {
            return None;
        }
        let end = first_selector_end(self.tokens, |kind| {
            matches!(
                kind,
                CssSyntaxKind::DOT
                    | CssSyntaxKind::HASH
                    | CssSyntaxKind::L_BRACK
                    | CssSyntaxKind::COLON
                    | CssSyntaxKind::COLON2
                    | CssSyntaxKind::AMP
                    | CssSyntaxKind::PERCENT
            )
        });
        let (simple, rest) = self.tokens.split_at(end);
        self.tokens = rest;
        Some(SimpleSelector::from_tokens(simple))
    }
}

/// The simple selectors between two top-level combinators, such as `li:hover` in `ul > li:hover`.
#[derive(Debug, Clone, Copy)]
pub struct CompoundSelector<'a> {
    /// The combinator that joins this compound selector to the previous one, such as `>` in
    /// `ul > li:hover`. `None` for the first compound selector, unless the selector starts with a
    /// combinator, as `> .a` can in a nested rule.
    combinator: Option<&'a (CssSyntaxKind, TokenText)>,
    /// The tokens of the simple selectors, without the combinator.
    tokens: &'a [(CssSyntaxKind, TokenText)],
}

impl<'a> CompoundSelector<'a> {
    /// Returns the combinator that joins this compound selector to the previous one.
    pub fn combinator(&self) -> Option<&'a (CssSyntaxKind, TokenText)> {
        self.combinator
    }

    /// Returns the tokens of the simple selectors, without the combinator.
    pub fn tokens(&self) -> &'a [(CssSyntaxKind, TokenText)] {
        self.tokens
    }

    /// Returns the tokens of the simple selectors, without the combinator.
    pub fn simple_selectors(&self) -> SimpleSelectorIterator<'a> {
        SimpleSelectorIterator {
            tokens: self.tokens,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimpleSelectorKind {
    /// `div`, or `svg|a` with a namespace.
    Type,
    /// `*`
    Universal,
    /// `.a`
    Class,
    /// `#a`
    Id,
    /// `[href]`
    Attribute,
    /// `:hover`, including legacy single-colon pseudo-elements such as `:before`.
    PseudoClass,
    /// `::before`
    PseudoElement,
    /// `&` that wasn't resolved because the selector has no parent.
    Nesting,
    /// SCSS `%placeholder`
    Placeholder,
    /// SCSS `#{$name}`
    Interpolation,
}

/// One simple selector of a compound, such as `.a`, `[href]` or `:hover`.
#[derive(Debug, Clone, Copy)]
pub struct SimpleSelector<'a> {
    kind: SimpleSelectorKind,
    tokens: &'a [(CssSyntaxKind, TokenText)],
}

impl<'a> SimpleSelector<'a> {
    fn from_tokens(tokens: &'a [(CssSyntaxKind, TokenText)]) -> Self {
        let kind = match tokens {
            [(CssSyntaxKind::DOT, _), ..] => SimpleSelectorKind::Class,
            [(CssSyntaxKind::HASH, _), (CssSyntaxKind::L_CURLY, _), ..] => {
                SimpleSelectorKind::Interpolation
            }
            [(CssSyntaxKind::HASH, _), ..] => SimpleSelectorKind::Id,
            [(CssSyntaxKind::L_BRACK, _), ..] => SimpleSelectorKind::Attribute,
            [(CssSyntaxKind::COLON, _), ..] => SimpleSelectorKind::PseudoClass,
            [(CssSyntaxKind::COLON2, _), ..] => SimpleSelectorKind::PseudoElement,
            [(CssSyntaxKind::AMP, _), ..] => SimpleSelectorKind::Nesting,
            [(CssSyntaxKind::PERCENT, _), ..] => SimpleSelectorKind::Placeholder,
            [(CssSyntaxKind::STAR, _), ..] => SimpleSelectorKind::Universal,
            _ => SimpleSelectorKind::Type,
        };
        Self { kind, tokens }
    }

    pub fn kind(&self) -> SimpleSelectorKind {
        self.kind
    }

    pub fn tokens(&self) -> &'a [(CssSyntaxKind, TokenText)] {
        self.tokens
    }

    /// Returns the first identifier, such as `hover` for `:hover` or `a` for `.a`.
    pub fn name(&self) -> Option<&'a str> {
        self.tokens
            .iter()
            .find(|(kind, _)| *kind == CssSyntaxKind::IDENT)
            .map(|(_, text)| text.text())
    }

    /// Appends the selector's text to `buffer`, spacing combinators as [ResolvedSelector]'s
    /// `Display` does. Type selectors are lowercased, because HTML element names are
    /// case-insensitive.
    pub fn write_normalized(&self, buffer: &mut String) {
        for (kind, text) in self.tokens {
            if ResolvedSelector::is_explicit_combinator(*kind) {
                buffer.push(' ');
                buffer.push_str(text);
                buffer.push(' ');
            } else if self.kind == SimpleSelectorKind::Type {
                buffer.push_str(&text.to_lowercase_cow());
            } else {
                buffer.push_str(text);
            }
        }
    }

    fn bytes(&self) -> impl Iterator<Item = u8> + '_ {
        self.tokens.iter().flat_map(|(_, text)| text.bytes())
    }

    fn is_type(&self) -> bool {
        matches!(
            self.kind,
            SimpleSelectorKind::Type | SimpleSelectorKind::Universal
        )
    }

    /// Orders the simple selectors of a compound: type and universal selectors first, because CSS
    /// requires them to start a compound, then the rest by their text.
    pub fn cmp_in_compound(&self, other: &Self) -> Ordering {
        match (self.is_type(), other.is_type()) {
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            _ => self.bytes().cmp(other.bytes()),
        }
    }
}

impl std::fmt::Display for ResolvedSelector {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (kind, text) in &self.0 {
            if Self::is_explicit_combinator(*kind) {
                write!(f, " {text} ")?;
            } else {
                write!(f, "{text}")?;
            }
        }
        Ok(())
    }
}

/// Stored data for a CSS selector.
#[derive(Debug, Clone)]
pub(crate) struct SelectorData {
    pub(crate) node: AstPtr<AnyCssSelectorLike>,
    pub(crate) range: TextRange,
    /// The resolved selector, accounting for nesting and `&` references.
    /// For top-level selectors this is the token sequence from the source.
    /// For nested selectors each `&` is replaced by the parent token sequence,
    /// and a space-literal token is inserted when there is no `&`.
    pub(crate) resolved: ResolvedSelector,
    /// The specificity of the selector.
    pub(crate) specificity: Specificity,
}

/// Represents a CSS selector.
///
/// ```css
/// span {
/// ^^^^
///   color: red;
/// }
/// ```
#[derive(Debug, Clone)]
pub struct Selector {
    pub(crate) data: Arc<SemanticModelData>,
    rule_id: RuleId,
    index: usize,
}

impl Selector {
    fn new(data: Arc<SemanticModelData>, rule_id: RuleId, index: usize) -> Self {
        Self {
            data,
            rule_id,
            index,
        }
    }

    fn selector_data(&self) -> &SelectorData {
        &self.data.all_rules[self.rule_id.index()].selectors[self.index]
    }
}

impl PartialEq for Selector {
    fn eq(&self, other: &Self) -> bool {
        self.specificity() == other.specificity() && self.resolved() == other.resolved()
    }
}

impl Selector {
    pub fn node(&self) -> AnyCssSelectorLike {
        self.selector_data().node.to_node(self.data.root().syntax())
    }

    /// Returns the resolved selector, accounting for CSS nesting and `&` references.
    /// For top-level selectors this is the token sequence from the source.
    /// For nested selectors each `&` is replaced by the parent token sequence,
    /// and a space-literal token is inserted when there is no `&`.
    pub fn resolved(&self) -> &ResolvedSelector {
        &self.selector_data().resolved
    }

    pub fn range(&self) -> TextRange {
        self.selector_data().range
    }

    pub fn specificity(&self) -> Specificity {
        self.selector_data().specificity
    }
}

/// Compares SCSS function names the way Sass does, treating `_` and `-` as
/// the same character.
pub(crate) fn compare_scss_function_names(left: &str, right: &str) -> Ordering {
    let normalize = |byte| if byte == b'_' { b'-' } else { byte };
    left.bytes()
        .map(normalize)
        .cmp(right.bytes().map(normalize))
}

/// Collects the non-trivia tokens of a selector node as [`CssSyntaxToken`]s.
///
/// Trivia tokens (whitespace, comments, newlines) are skipped because the
/// meaningful content of a selector is carried entirely by non-trivia tokens
/// and the explicit/implicit combinator tokens (including `CSS_SPACE_LITERAL`).
///
/// The returned tokens retain their [`CssSyntaxKind`] so that callers can
/// detect `AMP` (`&`) tokens during resolution without re-parsing text.
pub fn selector_tokens(node: &AnyCssSelectorLike) -> Vec<CssSyntaxToken> {
    node.syntax()
        .descendants_tokens(Direction::Next)
        .filter(|tok: &CssSyntaxToken| !tok.kind().is_trivia())
        .collect()
}

/// Represents the specificity of a CSS selector.
///
/// This specificity is represented as a tuple of three `u32` values,
/// corresponding to (ID selectors, class selectors, type selectors).
/// More details https://developer.mozilla.org/en-US/docs/Web/CSS/Specificity
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Default, Copy)]
pub struct Specificity(pub u32, pub u32, pub u32);

/// In CSS, when selectors are combined (e.g., in a compound selector), their specificities are summed.
/// This implementation mirrors that behavior by adding the ID, class, and type selector counts separately.
///
/// Consider the following selector.
/// ```css
/// #id .class {}
/// ```
///
/// The specificity of each component is as follows:
/// - `#id` has a specificity of `Specificity(1, 0, 0)`
/// - `.class` has a specificity of `Specificity(0, 1, 0)`
///
/// Therefore, the combined selector `#id .class` has a specificity of:
/// - `Specificity(1 + 0, 0 + 1, 0 + 0) = Specificity(1, 1, 0)`
///
/// More details https://drafts.csswg.org/selectors/#example-d97bd125
impl std::ops::Add for Specificity {
    type Output = Self;
    fn add(self, rhs: Self) -> Self::Output {
        Self(self.0 + rhs.0, self.1 + rhs.1, self.2 + rhs.2)
    }
}

impl std::ops::AddAssign for Specificity {
    fn add_assign(&mut self, rhs: Self) {
        self.0 += rhs.0;
        self.1 += rhs.1;
        self.2 += rhs.2;
    }
}

/// Formats the `Specificity` instance to match the notation used in the official CSS specification.
///
/// More details https://www.w3.org/TR/selectors-4/#specificity-rules
impl std::fmt::Display for Specificity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "({}, {}, {})", self.0, self.1, self.2)
    }
}

/// Source handles and semantic data retained for a CSS declaration.
#[derive(Debug, Clone)]
pub(crate) struct CssModelDeclarationData {
    /// The complete declaration node.
    pub(crate) declaration: AstPtr<CssDeclaration>,
    /// The declaration name node.
    pub(crate) property: AstPtr<CssProperty>,
    /// The trimmed property-name token used for lookup and semantic equality.
    pub(crate) property_name: TokenText,
    /// The declaration value classified by its CSS or SCSS syntax shape.
    pub(crate) value: CssPropertyInitialValueKind,
}

impl CssModelDeclarationData {
    /// Compares declaration semantics using the root that owns each side's pointers.
    /// This keeps equality independent from source ranges while still comparing the
    /// property name and the meaningful value tokens.
    fn semantic_eq(&self, other: &Self, self_root: &AnyCssRoot, other_root: &AnyCssRoot) -> bool {
        self.property_name == other.property_name
            && self.value.semantic_eq(&other.value, self_root, other_root)
    }
}

/// Represents a CSS declaration (property-value pair).
///
/// ```css
/// a {
///   color: red;
///   ^^^^^^^^^^^
/// }
/// ```
#[derive(Debug, Clone)]
pub struct CssModelDeclaration {
    pub(crate) data: Arc<SemanticModelData>,
    pub(crate) declaration: AstPtr<CssDeclaration>,
    pub(crate) property: AstPtr<CssProperty>,
    pub(crate) property_name: TokenText,
    pub(crate) value: CssPropertyInitialValue,
}

impl PartialEq for CssModelDeclaration {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value && self.property_name == other.property_name
    }
}

impl CssModelDeclaration {
    fn from_data(data: Arc<SemanticModelData>, declaration: &CssModelDeclarationData) -> Self {
        Self {
            data: data.clone(),
            declaration: declaration.declaration.clone(),
            property: declaration.property.clone(),
            property_name: declaration.property_name.clone(),
            value: CssPropertyInitialValue {
                data,
                kind: declaration.value.clone(),
            },
        }
    }

    fn new(data: Arc<SemanticModelData>, rule_id: RuleId, index: usize) -> Self {
        debug_assert!(rule_id.index() < data.all_rules.len());
        let rule = data
            .all_rules
            .get(rule_id.index())
            .expect("declaration rule ID must belong to the semantic model");
        debug_assert!(index < rule.declarations.len());
        let declaration = rule
            .declarations
            .get(index)
            .expect("declaration index must belong to its rule");
        Self::from_data(data.clone(), declaration)
    }

    pub fn declaration(&self) -> CssDeclaration {
        self.declaration.to_node(self.data.root().syntax())
    }

    pub fn property(&self) -> CssProperty {
        self.property.to_node(self.data.root().syntax())
    }

    pub fn value(&self) -> &CssPropertyInitialValue {
        &self.value
    }

    /// Returns the authored property name.
    pub fn name(&self) -> &TokenText {
        &self.property_name
    }

    /// Returns the range of the complete declaration.
    pub fn range(&self) -> TextRange {
        self.declaration
            .to_node(self.data.root().syntax())
            .syntax()
            .text_trimmed_range()
    }
}

declare_node_union! {
    pub CssProperty = CssDashedIdentifier | CssIdentifier
}

impl CssProperty {
    pub fn value(&self) -> SyntaxResult<TokenText> {
        let token = match self {
            Self::CssDashedIdentifier(node) => node.value_token()?,
            Self::CssIdentifier(node) => node.value_token()?,
        };

        Ok(token.token_text_trimmed())
    }
}

/// A declaration value retained by the semantic model.
#[derive(Debug, Clone)]
pub enum CssPropertyInitialValueKind {
    /// A standard CSS component-value list.
    GenericComponent(AstPtr<CssGenericComponentValueList>),
    /// A custom-property value.
    CustomProperty(AstPtr<CssCustomPropertyValue>),
    /// A legacy Internet Explorer filter value.
    LegacyFilter(AstPtr<CssLegacyFilterValue>),
    /// A CSS Modules `composes` value.
    Composes(AstPtr<CssComposesPropertyValue>),
    /// An SCSS expression.
    ScssExpression(AstPtr<ScssExpression>),
}

impl CssPropertyInitialValueKind {
    /// Compares values from potentially different syntax trees by restoring each
    /// stored pointer with its own root. Source ranges do not affect semantic
    /// equality.
    fn semantic_eq(&self, other: &Self, self_root: &AnyCssRoot, other_root: &AnyCssRoot) -> bool {
        match (self, other) {
            (Self::GenericComponent(a), Self::GenericComponent(b)) => {
                let a = a.to_node(self_root.syntax());
                let b = b.to_node(other_root.syntax());
                semantic_value_tokens(a.syntax()) == semantic_value_tokens(b.syntax())
            }
            (Self::CustomProperty(a), Self::CustomProperty(b)) => {
                let a = a.to_node(self_root.syntax());
                let b = b.to_node(other_root.syntax());
                semantic_custom_property_tokens(a.syntax())
                    == semantic_custom_property_tokens(b.syntax())
            }
            (Self::LegacyFilter(a), Self::LegacyFilter(b)) => {
                let a = a.to_node(self_root.syntax());
                let b = b.to_node(other_root.syntax());
                semantic_custom_property_tokens(a.syntax())
                    == semantic_custom_property_tokens(b.syntax())
            }
            (Self::Composes(a), Self::Composes(b)) => {
                let a = a.to_node(self_root.syntax());
                let b = b.to_node(other_root.syntax());
                semantic_value_tokens(a.syntax()) == semantic_value_tokens(b.syntax())
            }
            (Self::ScssExpression(a), Self::ScssExpression(b)) => {
                let a = a.to_node(self_root.syntax());
                let b = b.to_node(other_root.syntax());
                semantic_value_tokens(a.syntax()) == semantic_value_tokens(b.syntax())
            }
            _ => false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CssPropertyInitialValue {
    pub(crate) data: Arc<SemanticModelData>,
    pub(crate) kind: CssPropertyInitialValueKind,
}

impl CssPropertyInitialValue {
    pub fn kind(&self) -> &CssPropertyInitialValueKind {
        &self.kind
    }

    pub fn is_composes(&self) -> bool {
        matches!(self.kind, CssPropertyInitialValueKind::Composes(_))
    }

    pub fn is_generic_component(&self) -> bool {
        matches!(self.kind, CssPropertyInitialValueKind::GenericComponent(_))
    }

    pub fn is_custom_property(&self) -> bool {
        matches!(self.kind, CssPropertyInitialValueKind::CustomProperty(_))
    }

    pub fn is_scss_expression(&self) -> bool {
        matches!(self.kind, CssPropertyInitialValueKind::ScssExpression(_))
    }
}

impl PartialEq for CssPropertyInitialValue {
    fn eq(&self, other: &Self) -> bool {
        self.kind
            .semantic_eq(&other.kind, &self.data.root(), &other.data.root())
    }
}

impl From<CssGenericComponentValueList> for CssPropertyInitialValueKind {
    fn from(value: CssGenericComponentValueList) -> Self {
        Self::GenericComponent(AstPtr::new(&value))
    }
}

impl From<CssCustomPropertyValue> for CssPropertyInitialValueKind {
    fn from(value: CssCustomPropertyValue) -> Self {
        Self::CustomProperty(AstPtr::new(&value))
    }
}

impl From<CssLegacyFilterValue> for CssPropertyInitialValueKind {
    fn from(value: CssLegacyFilterValue) -> Self {
        Self::LegacyFilter(AstPtr::new(&value))
    }
}

impl From<CssComposesPropertyValue> for CssPropertyInitialValueKind {
    fn from(value: CssComposesPropertyValue) -> Self {
        Self::Composes(AstPtr::new(&value))
    }
}

impl From<ScssExpression> for CssPropertyInitialValueKind {
    fn from(value: ScssExpression) -> Self {
        Self::ScssExpression(AstPtr::new(&value))
    }
}

/// Returns the non-trivia token kind/text pairs for a CSS value node.
///
/// This is used for semantic equality: whitespace, comments, and source ranges
/// do not affect the result, while different value tokens still make values
/// unequal.
fn semantic_value_tokens(node: &CssSyntaxNode) -> Vec<(CssSyntaxKind, TokenText)> {
    node.descendants_tokens(Direction::Next)
        .filter(|token| !token.kind().is_trivia())
        .map(|token| (token.kind(), token.token_text_trimmed()))
        .collect()
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
enum CustomPropertyTokenRole {
    Plain,
    FunctionOpen,
    InterpolationStart,
}

#[derive(Debug, Eq, PartialEq)]
struct SemanticCustomPropertyToken {
    kind: CssSyntaxKind,
    text: TokenText,
    role: CustomPropertyTokenRole,
    has_component_gap_before: bool,
}

/// Returns raw custom-property tokens and marks source-tight constructs.
///
/// The role distinguishes `url(foo)` from `url (foo)` and `#{$value}` from
/// `# {$value}`. Component gaps distinguish `//` from `/ /` while allowing
/// normalized whitespace at container boundaries.
fn semantic_custom_property_tokens(node: &CssSyntaxNode) -> Vec<SemanticCustomPropertyToken> {
    node.descendants_tokens(Direction::Next)
        .filter(|token| !token.kind().is_trivia())
        .map(|token| {
            let role = match (token.kind(), token.parent().map(|parent| parent.kind())) {
                (biome_css_syntax::T!['('], Some(CssSyntaxKind::CSS_CUSTOM_PROPERTY_FUNCTION)) => {
                    CustomPropertyTokenRole::FunctionOpen
                }
                (biome_css_syntax::T![#], Some(CssSyntaxKind::SCSS_INTERPOLATION)) => {
                    CustomPropertyTokenRole::InterpolationStart
                }
                _ => CustomPropertyTokenRole::Plain,
            };

            SemanticCustomPropertyToken {
                kind: token.kind(),
                text: token.token_text_trimmed(),
                role,
                has_component_gap_before: has_custom_property_component_gap_before(&token),
            }
        })
        .collect()
}

/// Returns whether a raw component starts after source trivia.
///
/// Example: the second `/` in `/ /`.
fn has_custom_property_component_gap_before(token: &CssSyntaxToken) -> bool {
    let Some(component) = token.ancestors().find(|node| {
        node.parent().is_some_and(|parent| {
            parent.kind() == CssSyntaxKind::CSS_CUSTOM_PROPERTY_COMPONENT_LIST
        })
    }) else {
        return false;
    };

    if component.first_token().as_ref() != Some(token) {
        return false;
    }

    component
        .prev_sibling()
        .and_then(|previous| previous.last_token())
        .is_some_and(|previous| {
            previous.text_trimmed_range().end() < token.text_trimmed_range().start()
        })
}

/// The `:root` declaration associated with one global custom-property name.
#[derive(Debug, Clone, Default)]
pub(crate) struct CssGlobalCustomVariableData {
    /// The declaration from a `:root` rule, if one is retained for the name.
    pub(crate) root: Option<CssModelDeclarationData>,
}

/// Authored descriptors and source handles retained for an `@property` rule.
///
/// Invalid or incomplete descriptor sets remain represented. Descriptor validity
/// is available through the individual fields rather than through the presence of
/// this structure.
#[derive(Debug, Clone)]
pub(crate) struct CssPropertyAtRuleData {
    /// The authored custom-property name.
    pub(crate) name: TokenText,
    /// The custom-property name node in the rule declarator.
    pub(crate) property: AstPtr<CssDashedIdentifier>,
    /// The parsed `syntax` descriptor, including missing and invalid states.
    pub(crate) syntax: PropertySyntaxResult,
    /// The `inherits` descriptor when its value is `true` or `false`.
    pub(crate) inherits: Option<bool>,
    /// Whether SCSS evaluation is required to determine the `inherits` descriptor.
    pub(crate) inherits_requires_evaluation: bool,
    /// The `initial-value` descriptor when a value node is present.
    pub(crate) initial_value: Option<CssPropertyInitialValueKind>,
    /// The absolute source range of the complete rule.
    pub(crate) range: TextRange,
}

impl CssGlobalCustomVariableData {
    /// Compares global custom variable semantics using the root that owns each
    /// side's stored pointers.
    fn semantic_eq(&self, other: &Self, self_root: &AnyCssRoot, other_root: &AnyCssRoot) -> bool {
        match (&self.root, &other.root) {
            (Some(this), Some(other)) => this.semantic_eq(other, self_root, other_root),
            (None, None) => true,
            _ => false,
        }
    }
}

impl CssPropertyAtRuleData {
    /// Returns whether the rule's descriptors form a registration candidate.
    pub(crate) fn is_registration_candidate(&self, root: &AnyCssRoot) -> bool {
        if self.inherits.is_none() && !self.inherits_requires_evaluation {
            return false;
        }
        let syntax = match &self.syntax {
            PropertySyntaxResult::Dynamic => return true,
            PropertySyntaxResult::Value(syntax) => syntax,
            PropertySyntaxResult::Missing | PropertySyntaxResult::Error(_) => return false,
        };
        if syntax.is_universal() {
            return true;
        }
        match &self.initial_value {
            Some(CssPropertyInitialValueKind::GenericComponent(initial_value)) => {
                syntax.matches_initial_value(&initial_value.to_node(root.syntax()))
            }
            Some(CssPropertyInitialValueKind::ScssExpression(initial_value)) => syntax
                .matches_scss_initial_value(&initial_value.to_node(root.syntax()))
                .unwrap_or(true),
            _ => false,
        }
    }

    fn semantic_eq(&self, other: &Self, self_root: &AnyCssRoot, other_root: &AnyCssRoot) -> bool {
        self.name == other.name
            && self.inherits == other.inherits
            && self.inherits_requires_evaluation == other.inherits_requires_evaluation
            && match (&self.initial_value, &other.initial_value) {
                (Some(this), Some(other)) => this.semantic_eq(other, self_root, other_root),
                (None, None) => true,
                _ => false,
            }
            && self.syntax.semantic_eq(&other.syntax)
    }
}

/// Represents a CSS global custom variable declaration.
/// This can be declared in the `:root` selector or using the `@property` rule.
///
/// ```css
/// :root {
///   --custom-color: red;
/// }
///
/// @property --item-size {
///   syntax: "<percentage>";
///   inherits: true;
///   initial-value: 40%;
/// }
/// ```
#[derive(Debug, Clone)]
pub struct CssGlobalCustomVariable {
    data: Arc<SemanticModelData>,
    name: TokenText,
}

impl CssGlobalCustomVariable {
    fn value(&self) -> &CssGlobalCustomVariableData {
        &self.data.global_custom_variables[&self.name]
    }

    /// Returns the custom property name.
    pub fn name(&self) -> &TokenText {
        &self.name
    }

    /// Returns whether the property has an `@property` rule.
    pub fn is_at_property(&self) -> bool {
        self.data.last_at_property_by_name.contains_key(&self.name)
    }

    /// Returns whether the property is declared in a `:root` rule.
    pub fn is_root(&self) -> bool {
        self.value().root.is_some()
    }

    /// Returns the semantic data for the `@property` rule, if present.
    pub fn at_property(&self) -> Option<CustomProperty> {
        let index = *self.data.last_at_property_by_name.get(&self.name)?;
        Some(CustomProperty {
            data: self.data.clone(),
            index,
        })
    }
}

/// The descriptors and source data declared by an `@property` rule.
///
/// This view represents the authored rule even when its descriptors do not
/// form a valid browser registration.
#[derive(Debug, Clone)]
pub struct CustomProperty {
    data: Arc<SemanticModelData>,
    index: usize,
}

impl CustomProperty {
    fn value(&self) -> &CssPropertyAtRuleData {
        // SAFETY: Instances are created only from indices stored by the semantic model builder.
        &self.data.at_property_rules[self.index]
    }

    /// Returns the authored custom property name.
    pub fn name(&self) -> &TokenText {
        &self.value().name
    }

    /// Returns the custom property name node from the rule declarator.
    pub fn name_node(&self) -> CssDashedIdentifier {
        self.value().property.to_node(self.data.root().syntax())
    }

    /// Returns the parsed `syntax` descriptor.
    pub fn syntax(&self) -> &PropertySyntaxResult {
        &self.value().syntax
    }

    /// Returns the `inherits` descriptor when it is `true` or `false`.
    pub fn inherits(&self) -> Option<bool> {
        self.value().inherits
    }

    /// Returns the `initial-value` descriptor, if present.
    pub fn initial_value(&self) -> Option<CssPropertyInitialValue> {
        self.value()
            .initial_value
            .clone()
            .map(|kind| CssPropertyInitialValue {
                data: self.data.clone(),
                kind,
            })
    }

    /// Returns the absolute source range of the `@property` rule.
    pub fn range(&self) -> TextRange {
        self.value().range
    }
}

/// A view over global custom properties indexed by name.
///
/// Properties supplied by the embedding host, listed by
/// [`SemanticModel::synthetic_custom_properties`], are visible only through
/// [`Self::contains_key`].
#[derive(Debug)]
pub struct GlobalCustomVariables<'a> {
    pub(crate) data: &'a Arc<SemanticModelData>,
}

impl<'a> GlobalCustomVariables<'a> {
    /// Returns every authored registration candidate in source order.
    pub(crate) fn at_property_registration_candidates(
        &self,
    ) -> impl DoubleEndedIterator<Item = CustomProperty> + '_ {
        let root = self.data.root();
        self.data
            .at_property_rules
            .iter()
            .enumerate()
            .filter(move |(_, rule)| rule.is_registration_candidate(&root))
            .map(|(index, _)| CustomProperty {
                data: self.data.clone(),
                index,
            })
    }

    /// Returns whether the stylesheet declares a custom property with `name`,
    /// or the embedding host supplies one.
    pub fn contains_key(&self, name: impl AsRef<str>) -> bool {
        let name = name.as_ref();
        self.data.global_custom_variables.contains_key(name)
            || name.strip_prefix("--").is_some_and(|name| {
                self.data
                    .synthetic_custom_properties
                    .iter()
                    .any(|property| property.name().text() == name)
            })
    }

    /// Returns the number of custom properties.
    pub fn len(&self) -> usize {
        self.data.global_custom_variables.len()
    }

    /// Returns whether the collection contains no custom properties.
    pub fn is_empty(&self) -> bool {
        self.data.global_custom_variables.is_empty()
    }

    /// Returns the custom property with `name`, if present.
    pub fn get(&self, name: impl AsRef<str>) -> Option<CssGlobalCustomVariable> {
        let (name, _) = self
            .data
            .global_custom_variables
            .get_key_value(name.as_ref())?;
        Some(CssGlobalCustomVariable {
            data: self.data.clone(),
            name: name.clone(),
        })
    }

    /// Returns `@property` registration candidates in the source order of their last valid
    /// descriptor sets.
    ///
    /// Each custom-property name occurs at most once. When a name is authored
    /// multiple times, only its last rule with all required descriptors is returned.
    pub fn at_properties(&self) -> impl Iterator<Item = CustomProperty> + '_ {
        self.data
            .at_property_rules
            .iter()
            .enumerate()
            .filter(|(index, rule)| {
                self.data
                    .last_at_property_by_name
                    .get(&rule.name)
                    .is_some_and(|last| last == index)
            })
            .map(|(index, _)| CustomProperty {
                data: self.data.clone(),
                index,
            })
    }

    /// Returns the authored `@property` rule at `range`, including definitions
    /// shadowed by a later rule with the same name.
    pub fn at_property_by_range(&self, range: TextRange) -> Option<CustomProperty> {
        let index = *self.data.at_property_by_range.get(&range)?;
        Some(CustomProperty {
            data: self.data.clone(),
            index,
        })
    }

    /// Returns all custom properties in unspecified order.
    pub fn iter(&self) -> impl Iterator<Item = (&TokenText, CssGlobalCustomVariable)> + '_ {
        self.data.global_custom_variables.keys().map(|name| {
            (
                name,
                CssGlobalCustomVariable {
                    data: self.data.clone(),
                    name: name.clone(),
                },
            )
        })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RuleId(u32);

impl RuleId {
    pub fn new(index: usize) -> Self {
        // SAFETY: We didn't handle files exceeding `u32::MAX` bytes.
        // Thus, it isn't possible to exceed `u32::MAX` bindings.
        Self(index as u32)
    }

    pub fn index(self) -> usize {
        self.0 as usize
    }
}
