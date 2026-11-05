use std::iter::FusedIterator;

use crate::services::module_graph::CssModuleGraph;
use biome_analyze::{Rule, RuleDiagnostic, RuleDomain, context::RuleContext, declare_lint_rule};
use biome_console::markup;
use biome_css_syntax::selector_ext::AnyCssPseudoClassFunctionSelector;
use biome_css_syntax::{
    AnyCssNestedSelector, AnyCssRelativeSelector, AnyCssSelector, CssClassSelector,
    CssNestedQualifiedRule, CssQualifiedRule, CssSyntaxKind, CssSyntaxNode, ScssAtRootAtRule,
    ScssExtendAtRule, ScssParentSelector, decode_css_identifier,
};
use biome_languages::CssFileSource;
use biome_module_graph::{SymbolFromModuleInfo, is_class_referenced_by_importers};
use biome_rowan::{
    AstNode, AstNodeList, AstSeparatedList, SyntaxNodeText, TextRange, TokenText,
    declare_node_union,
};
use biome_rule_options::no_unused_classes::NoUnusedClassesOptions;

declare_lint_rule! {
    /// Reports CSS class selectors that are never referenced in any JSX or HTML file.
    ///
    /// This rule checks all CSS class selectors (`.foo`) in a CSS file and verifies
    /// that each class name is referenced somewhere in a `class=` or `className=`
    /// attribute in an HTML or JSX file that imports (directly or transitively) the
    /// CSS file.
    ///
    /// Classes inside `:global(.foo)` are excluded from this check, as they are
    /// intended to be used by external consumers without explicit imports.
    ///
    /// ## SCSS limitations
    ///
    /// This rule does not evaluate SCSS. A parent selector suffix, such as `&__element` in
    /// `.block { &__element {} }`, is checked under the class name Sass builds (`block__element`)
    /// for each parent selector that ends in a class. Interpolated class names are ignored, and so
    /// are parent selector suffixes whose parent a mixin decides, as in a mixin body or an
    /// `@include` content block. A class that the same file extends with `@extend` counts as used,
    /// because Sass applies its styles to the extending selector. Statically named classes inside
    /// mixin bodies are checked as authored even when the mixin is not included.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```css,file=styles.css
    /// .unused { color: red; }  /* Class "unused" is never referenced */
    /// .used { color: blue; }
    /// ```
    ///
    /// ```jsx,file=App.jsx
    /// import "./styles.css";
    /// export default () => <div className="used" />;
    /// ```
    ///
    /// ### Valid
    ///
    /// ```css,file=styles.css
    /// .button { color: blue; }
    /// .container { padding: 1rem; }
    /// ```
    ///
    /// ```jsx,file=App.jsx
    /// import "./styles.css";
    /// export default () => (
    ///     <div className="container">
    ///         <button className="button">Click</button>
    ///     </div>
    /// );
    /// ```
    ///
    pub NoUnusedClasses {
        version: "2.5.0",
        name: "noUnusedClasses",
        language: "css",
        recommended: false,
        issue_number: Some("9156"),
        domains: &[RuleDomain::Project],
    }
}

declare_node_union! {
    pub AnyClassNameSelector = CssClassSelector | ScssParentSelector
}

impl Rule for NoUnusedClasses {
    type Query = CssModuleGraph<AnyClassNameSelector>;
    type State = ClassRef;
    type Signals = Vec<Self::State>;
    type Options = NoUnusedClassesOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let node = ctx.query();

        // Skip classes inside :global(.foo) — they are globally scoped
        if is_inside_global_pseudo(node.syntax()) {
            return Vec::new();
        }

        let db = ctx.db();
        let Some(module) = db.module_for_path(ctx.file_path()) else {
            return Vec::new();
        };
        let is_scss = ctx.source_type::<CssFileSource>().is_scss();
        let is_unused = |class_name: &str| {
            !is_class_referenced_by_importers(
                db,
                SymbolFromModuleInfo::new(db, decode_css_identifier(class_name).as_ref(), module),
            ) && !(is_scss && is_extended(node.syntax(), class_name))
        };

        match node {
            AnyClassNameSelector::CssClassSelector(selector) => selector
                .name_text()
                .filter(|class_name| is_unused(class_name.text()))
                .map(ClassRef::Css)
                .into_iter()
                .collect(),
            AnyClassNameSelector::ScssParentSelector(selector) => {
                ParentSuffixClassNames::from_selector(selector)
                    .into_iter()
                    .flatten()
                    .filter(|class_name| is_unused(class_name))
                    .map(ClassRef::Scss)
                    .collect()
            }
        }
    }

    fn text_range(ctx: &RuleContext<Self>, _class: &Self::State) -> Option<TextRange> {
        Some(ctx.query().range())
    }

    fn diagnostic(ctx: &RuleContext<Self>, class: &Self::State) -> Option<RuleDiagnostic> {
        let node = ctx.query();
        let class_name = match class {
            ClassRef::Css(name) => name.text(),
            ClassRef::Scss(name) => name.as_str(),
        };
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                node.range(),
                markup! {
                    "The CSS class "<Emphasis>{class_name}</Emphasis>" is not referenced in any HTML or JSX file."
                },
            )
            .note(markup! {
                "Unused CSS classes add dead weight to your stylesheet, increase bundle size, and make the codebase harder to maintain."
            })
            .note(markup! {
                "Either use this class somewhere or remove the selector."
            }),
        )
    }
}

/// An unused class name.
pub enum ClassRef {
    /// A class written in the source, such as `foo` for `.foo`.
    Css(TokenText),
    /// A class Sass builds from a parent selector with a suffix, such as `block__element` for
    /// `&__element` in `.block { &__element {} }`.
    Scss(String),
}

/// Yields the class names Sass builds for a parent selector with a suffix, such as `block__element`
/// for `&__element` in `.block { &__element {} }`, one for each parent selector that ends in a
/// class.
struct ParentSuffixClassNames {
    parents: std::vec::IntoIter<String>,
    suffix: SyntaxNodeText,
}

impl ParentSuffixClassNames {
    /// Returns `None` if the suffix is interpolated or the parent selectors are unknown.
    fn from_selector(selector: &ScssParentSelector) -> Option<Self> {
        let suffix = selector.suffix().ok()?;
        if suffix
            .items()
            .iter()
            .any(|part| part.as_scss_interpolation().is_some())
        {
            return None;
        }
        let mut parents = Vec::new();
        push_parent_class_names(selector.syntax(), &mut parents)?;
        parents.sort_unstable();
        parents.dedup();
        Some(Self {
            parents: parents.into_iter(),
            suffix: suffix.syntax().text_trimmed(),
        })
    }
}

impl Iterator for ParentSuffixClassNames {
    type Item = String;

    fn next(&mut self) -> Option<Self::Item> {
        let mut class_name = self.parents.next()?;
        class_name.reserve(usize::from(self.suffix.len()));
        self.suffix
            .for_each_chunk(|chunk| class_name.push_str(chunk));
        Some(class_name)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.parents.size_hint()
    }
}

impl ExactSizeIterator for ParentSuffixClassNames {}
impl FusedIterator for ParentSuffixClassNames {}

/// Pushes to `class_names` the classes that end the selectors `&` refers to in the selector
/// containing `node`. Parent selectors that don't end in a class are left out.
///
/// Returns `None`, and pushes nothing, if the parent selectors are unknown: there is no style rule
/// around the selector, or a mixin decides them, as in a mixin body or an `@include` content block.
fn push_parent_class_names(node: &CssSyntaxNode, class_names: &mut Vec<String>) -> Option<()> {
    let mut ancestors = node.ancestors().skip_while(|ancestor| {
        !matches!(
            ancestor.kind(),
            CssSyntaxKind::CSS_QUALIFIED_RULE
                | CssSyntaxKind::CSS_NESTED_QUALIFIED_RULE
                | CssSyntaxKind::SCSS_AT_ROOT_AT_RULE
        )
    });
    // `&` refers to the rule around the one whose selector contains `node`. In an at-rule prelude,
    // such as `@supports selector(&-x)`, Sass doesn't resolve `&`.
    let rule = ancestors.next()?;
    let selector_range = if let Some(rule) = CssQualifiedRule::cast_ref(&rule) {
        rule.prelude().range()
    } else if let Some(rule) = CssNestedQualifiedRule::cast_ref(&rule) {
        rule.prelude().range()
    } else {
        ScssAtRootAtRule::cast_ref(&rule)?.selector()?.range()
    };
    if !selector_range.contains_range(node.text_trimmed_range()) {
        return None;
    }

    loop {
        let ancestor = ancestors.next()?;
        if let Some(rule) = CssQualifiedRule::cast_ref(&ancestor) {
            return push_trailing_class_names(rule.prelude().iter().map(Result::ok), class_names);
        }
        if let Some(rule) = CssNestedQualifiedRule::cast_ref(&ancestor) {
            let selectors = rule.prelude().iter().map(|selector| match selector.ok()? {
                AnyCssRelativeSelector::CssRelativeSelector(selector) => selector.selector().ok(),
                _ => None,
            });
            return push_trailing_class_names(selectors, class_names);
        }
        if let Some(rule) = ScssAtRootAtRule::cast_ref(&ancestor)
            && let Some(selector) = rule.selector()
        {
            let selectors = selector.selector().ok()?.as_css_selector_list()?.iter();
            return push_trailing_class_names(selectors.map(Result::ok), class_names);
        }
        if matches!(
            ancestor.kind(),
            CssSyntaxKind::SCSS_MIXIN_AT_RULE | CssSyntaxKind::SCSS_INCLUDE_AT_RULE
        ) {
            return None;
        }
    }
}

/// Pushes to `class_names` the classes that end each of `selectors`. Returns `None`, and pushes
/// nothing, if one of `selectors` is `None`.
fn push_trailing_class_names(
    selectors: impl Iterator<Item = Option<AnyCssSelector>>,
    class_names: &mut Vec<String>,
) -> Option<()> {
    let len = class_names.len();
    for selector in selectors {
        let Some(selector) = selector else {
            class_names.truncate(len);
            return None;
        };
        push_trailing_class_name(selector, class_names);
    }
    Some(())
}

/// Pushes to `class_names` the classes that end `selector`, resolving a trailing `&`/`&suffix`.
///
/// `None` means `selector` has no resolvable trailing class. Callers ignore it and keep what was
/// already pushed, so the failure does not have to propagate.
fn push_trailing_class_name(
    mut selector: AnyCssSelector,
    class_names: &mut Vec<String>,
) -> Option<()> {
    let compound = loop {
        match selector {
            AnyCssSelector::CssCompoundSelector(compound) => break compound,
            AnyCssSelector::CssComplexSelector(complex) => selector = complex.right().ok()?,
            _ => return None,
        }
    };

    if let Some(sub_selector) = compound.sub_selectors().last() {
        class_names.push(
            sub_selector
                .as_css_class_selector()?
                .name_text()?
                .text()
                .to_string(),
        );
        return Some(());
    }
    if compound.simple_selector().is_some() {
        return None;
    }
    match compound.nesting_selectors().last()? {
        AnyCssNestedSelector::CssNestedSelector(_) => {
            push_parent_class_names(compound.syntax(), class_names)
        }
        AnyCssNestedSelector::ScssParentSelector(selector) => {
            class_names.extend(ParentSuffixClassNames::from_selector(&selector)?);
            Some(())
        }
    }
}

/// Returns `true` if a Sass `@extend` in the file of `node` extends the class `class_name`. Sass
/// then adds the extending selector to every rule of the class, so the class's styles are used
/// wherever the extending selector is.
fn is_extended(node: &CssSyntaxNode, class_name: &str) -> bool {
    node.ancestors().last().is_some_and(|root| {
        // `@extend` is a statement, so the search skips selectors and declarations.
        root.pruned_descendents(|descendant| {
            !matches!(
                descendant.kind(),
                CssSyntaxKind::CSS_SELECTOR_LIST
                    | CssSyntaxKind::CSS_RELATIVE_SELECTOR_LIST
                    | CssSyntaxKind::CSS_DECLARATION_WITH_SEMICOLON
                    | CssSyntaxKind::SCSS_VARIABLE_DECLARATION
            )
        })
        .filter_map(ScssExtendAtRule::cast)
        .flat_map(|extend| {
            extend
                .syntax()
                .descendants()
                .filter_map(CssClassSelector::cast)
        })
        .any(|selector| {
            class_selector_name(&selector).is_some_and(|name| name.text() == class_name)
        })
    })
}

/// Returns `true` if `node` is a descendant of a `:global(...)` pseudo-class function selector.
fn is_inside_global_pseudo(node: &CssSyntaxNode) -> bool {
    node.ancestors().any(|ancestor| {
        AnyCssPseudoClassFunctionSelector::cast(ancestor)
            .is_some_and(|selector| selector.is_global_pseudo())
    })
}
