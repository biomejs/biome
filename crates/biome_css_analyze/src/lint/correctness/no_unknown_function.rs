use crate::fonts::is_function_keyword;
use crate::services::semantic::SemanticModelBuilderVisitor;
use crate::utils::{is_custom_function, is_scss_built_in_function, scss_function_names_equal};
use biome_analyze::{
    AddVisitor, FromServices, Phase, Phases, QueryKey, Queryable, Rule, RuleDiagnostic, RuleKey,
    RuleMetadata, RuleSource, ServiceBag, ServicesDiagnostic, SyntaxVisitor, Visitor,
    VisitorContext, VisitorStartContext, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_css_parser::{CssParserOptions, parse_css};
use biome_css_syntax::{
    CssFunction, CssLanguage, CssSyntaxNode, ScssForwardAtRule, ScssFunctionAtRule, ScssUseAtRule,
};
use biome_diagnostics::Severity;
use biome_languages::CssFileSource;
use biome_module_graph::{ModuleDb, resolve_sass_module_path};
use biome_rowan::{AstNode, SyntaxKindSet, TextRange, TokenText, WalkEvent};
use biome_rule_options::no_unknown_function::NoUnknownFunctionOptions;
use camino::{Utf8Path, Utf8PathBuf};
use rustc_hash::FxHashSet;
use std::cell::RefCell;
use std::rc::Rc;

declare_lint_rule! {
    /// Disallow unrecognized CSS value functions.
    ///
    /// This rule ignores double-dashed custom functions, e.g. `--custom-function()`.
    /// In SCSS files, it also ignores SCSS built-in functions, functions declared in the same file,
    /// and functions declared in a stylesheet loaded with `@use` or `@forward`.
    ///
    /// ## SCSS limitations
    ///
    /// The rule reads only the stylesheet named by each `@use` or `@forward` in the current file.
    /// Functions that stylesheet loads from somewhere else are not included. A function declared in
    /// the loaded stylesheet is treated as known. Sass namespaces, `show` and `hide` lists, and
    /// `@forward` prefixes are not applied.
    ///
    /// Legacy `@import` is not resolved. Configure the `ignore` option for functions that cannot
    /// be resolved from the current file.
    ///
    /// Data sources of known CSS value functions are:
    /// - MDN reference on [CSS value functions](https://developer.mozilla.org/en-US/docs/Web/CSS/CSS_Functions)
    /// - MDN reference on [CSS reference](https://developer.mozilla.org/en-US/docs/Web/CSS/Reference)
    /// - MDN [browser compatibility data for CSS value functions](https://github.com/mdn/browser-compat-data/tree/main/css/types)
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```css,expect_diagnostic
    /// a { transform: unknown(1); }
    /// ```
    ///
    /// ### Valid
    ///
    /// ```css
    /// a { transform: scale(1); }
    /// ```
    ///
    /// ## Options
    ///
    /// ### `ignore`
    ///
    /// Lists additional function names to allow, without regard to letter case. Defaults to an
    /// empty list.
    ///
    /// ```json,options
    /// {
    ///   "options": {
    ///     "ignore": [
    ///       "custom-function"
    ///     ]
    ///   }
    /// }
    /// ```
    ///
    /// #### Valid
    ///
    /// ```css,use_options
    /// a { transform: custom-function(1); }
    /// ```
    ///
    pub NoUnknownFunction {
        version: "1.8.0",
        name: "noUnknownFunction",
        language: "css",
        recommended: true,
        severity: Severity::Error,
        sources: &[RuleSource::Stylelint("function-no-unknown").same()],
    }
}

pub struct NoUnknownFunctionState {
    function_name: Box<str>,
    span: TextRange,
}

impl Rule for NoUnknownFunction {
    type Query = KnownScssFunction;
    type State = NoUnknownFunctionState;
    type Signals = Option<Self::State>;
    type Options = NoUnknownFunctionOptions;

    fn run(ctx: &RuleContext<Self>) -> Option<Self::State> {
        let node = ctx.query();
        let binding = node.name().ok().and_then(|name| {
            name.as_css_identifier()
                .and_then(|name| name.value_token().ok())
        })?;
        let function_name = binding.text_trimmed();

        // The semantic model doesn't track custom function definitions, which may also come
        // from other files, so we ignore custom functions to prevent false detections.
        if is_custom_function(function_name) {
            return None;
        }

        if is_function_keyword(function_name) {
            return None;
        }

        if ctx.source_type::<CssFileSource>().is_scss()
            && (is_scss_built_in_function(function_name)
                || ctx.model().has_scss_function(function_name)
                || ctx.loaded_functions().contains(function_name))
        {
            return None;
        }

        if should_ignore(function_name, ctx.options()) {
            return None;
        }

        Some(NoUnknownFunctionState {
            function_name: function_name.into(),
            span: node.name().ok()?.range(),
        })
    }

    fn diagnostic(_: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                state.span,
                markup! {
                    "Unexpected unknown function: "<Emphasis>{state.function_name}</Emphasis>
                },
            )
            .note(markup! {
                "Browsers ignore a declaration that contains an unknown function, so the style is not applied."
            })
            .note(markup! {
                "Use a known function instead."
            })
            .note(markup! {
                "See "<Hyperlink href="https://developer.mozilla.org/en-US/docs/Web/CSS/CSS_Functions">"MDN web docs"</Hyperlink>" for more details."
            }),
        )
    }
}

fn should_ignore(name: &str, options: &NoUnknownFunctionOptions) -> bool {
    for ignore_pattern in &options.ignore {
        if name.eq_ignore_ascii_case(ignore_pattern) {
            return true;
        }
    }
    false
}

pub struct KnownScssFunction;

#[derive(Clone)]
pub struct KnownScssFunctionServices {
    model: biome_css_semantic::model::SemanticModel,
    loaded_functions: LoadedScssFunctions,
}

impl KnownScssFunctionServices {
    fn model(&self) -> &biome_css_semantic::model::SemanticModel {
        &self.model
    }

    fn loaded_functions(&self) -> &LoadedScssFunctions {
        &self.loaded_functions
    }
}

impl FromServices for KnownScssFunctionServices {
    fn from_services(
        rule_key: &RuleKey,
        _rule_metadata: &RuleMetadata,
        services: &ServiceBag,
    ) -> Result<Self, ServicesDiagnostic> {
        let model = services
            .get_service::<biome_css_semantic::model::SemanticModel>()
            .ok_or_else(|| ServicesDiagnostic::new(rule_key.rule_name(), &["SemanticModel"]))?;
        let loaded_functions = services
            .get_service::<LoadedScssFunctions>()
            .ok_or_else(|| {
                ServicesDiagnostic::new(rule_key.rule_name(), &["LoadedScssFunctions"])
            })?;
        Ok(Self {
            model: model.clone(),
            loaded_functions: loaded_functions.clone(),
        })
    }
}

impl Phase for KnownScssFunctionServices {
    fn phase() -> Phases {
        Phases::Semantic
    }
}

impl Queryable for KnownScssFunction {
    type Input = CssSyntaxNode;
    type Output = CssFunction;
    type Language = CssLanguage;
    type Services = KnownScssFunctionServices;

    fn build_visitor(
        analyzer: &mut impl AddVisitor<CssLanguage>,
        _root: &biome_css_syntax::AnyCssRoot,
    ) {
        analyzer.add_visitor(Phases::Syntax, || SemanticModelBuilderVisitor);
        analyzer.add_visitor(Phases::Syntax, LoadScssModulesVisitor::default);
        analyzer.add_visitor(Phases::Semantic, SyntaxVisitor::default);
    }

    fn key() -> QueryKey<Self::Language> {
        QueryKey::Syntax(CssFunction::KIND_SET)
    }

    fn unwrap_match(_: &ServiceBag, node: &Self::Input) -> Self::Output {
        CssFunction::unwrap_cast(node.clone())
    }
}

/// Function names declared in stylesheets this file loads with `@use` or `@forward`.
#[derive(Clone)]
pub struct LoadedScssFunctions {
    names: Rc<RefCell<Vec<TokenText>>>,
}

impl LoadedScssFunctions {
    fn contains(&self, name: &str) -> bool {
        self.names
            .borrow()
            .iter()
            .any(|declared| scss_function_names_equal(declared.text(), name))
    }
}

#[derive(Default)]
struct LoadScssModulesVisitor {
    seen: FxHashSet<Utf8PathBuf>,
}

impl Visitor for LoadScssModulesVisitor {
    type Language = CssLanguage;

    fn start(&mut self, ctx: VisitorStartContext<Self::Language>) {
        if ctx.services.get_service::<LoadedScssFunctions>().is_none() {
            ctx.services.insert_service(LoadedScssFunctions {
                names: Rc::new(RefCell::new(Vec::new())),
            });
        }
    }

    fn visit(&mut self, event: &WalkEvent<CssSyntaxNode>, ctx: VisitorContext<Self::Language>) {
        let WalkEvent::Enter(node) = event else {
            return;
        };
        let Some(specifier) = scss_module_specifier(node) else {
            return;
        };
        let specifier = specifier.text();
        // `sass:math` and similar built-ins have no stylesheet to read.
        if specifier.is_empty() || specifier.contains(':') {
            return;
        }
        if ctx
            .services
            .get_service::<CssFileSource>()
            .is_some_and(|source| !source.is_scss())
        {
            return;
        }
        let Some(db) = ctx.services.get_service::<Rc<dyn ModuleDb>>().cloned() else {
            return;
        };
        let Some(base_directory) = ctx.options.file_path.parent() else {
            return;
        };
        let Some(path) = resolve_sass_module_path(db.as_ref(), base_directory, specifier) else {
            return;
        };
        if path.as_path() == ctx.options.file_path.as_path() || !self.seen.insert(path.clone()) {
            return;
        }
        let Some(loaded) = ctx.services.get_service::<LoadedScssFunctions>().cloned() else {
            return;
        };
        let Some(text) = db.stylesheet_source_text(&path) else {
            return;
        };
        loaded
            .names
            .borrow_mut()
            .extend(function_names_in_stylesheet(&text, &path));
    }

    fn visited_kinds(
        &self,
        _: Option<SyntaxKindSet<CssLanguage>>,
    ) -> Option<SyntaxKindSet<CssLanguage>> {
        Some(ScssUseAtRule::KIND_SET.union(ScssForwardAtRule::KIND_SET))
    }
}

fn scss_module_specifier(node: &CssSyntaxNode) -> Option<TokenText> {
    if let Some(rule) = ScssUseAtRule::cast_ref(node) {
        rule.url().ok()?.inner_string_text().ok()
    } else {
        ScssForwardAtRule::cast_ref(node)?
            .url()
            .ok()?
            .inner_string_text()
            .ok()
    }
}

fn function_names_in_stylesheet(text: &str, path: &Utf8Path) -> Vec<TokenText> {
    let Ok(source_type) = CssFileSource::try_from(path) else {
        return Vec::new();
    };
    if !source_type.is_scss() {
        return Vec::new();
    }
    let parsed = parse_css(text, source_type, CssParserOptions::from(&source_type));
    let mut names = Vec::new();
    for event in parsed
        .syntax()
        .preorder_of_kinds(ScssFunctionAtRule::KIND_SET)
    {
        let WalkEvent::Enter(node) = event else {
            continue;
        };
        let Some(function) = ScssFunctionAtRule::cast_ref(&node) else {
            continue;
        };
        let Ok(name) = function.name() else {
            continue;
        };
        let Ok(token) = name.value_token() else {
            continue;
        };
        names.push(token.token_text_trimmed());
    }
    names
}
