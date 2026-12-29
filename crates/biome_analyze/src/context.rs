use crate::options::{AnalyzerOptions, JsxRuntime, PreferredIndentation, PreferredQuote};
use crate::{FromServices, Queryable, Rule, RuleKey, ServiceBag, registry::RuleRoot};
use crate::{GroupCategory, RuleCategory, RuleGroup, RuleMetadata};
use biome_diagnostics::{Error, Result};
use camino::Utf8Path;
use std::borrow::Cow;
use std::ops::Deref;

type RuleQueryResult<R> = <<R as Rule>::Query as Queryable>::Output;
type RuleServiceBag<R> = <<R as Rule>::Query as Queryable>::Services;

pub(crate) struct RuleInputs<R: Rule> {
    services: RuleServiceBag<R>,
    options: R::Options,
}

impl<R> RuleInputs<R>
where
    R: Rule + 'static,
{
    pub(crate) fn new(bag: &ServiceBag, options: &AnalyzerOptions) -> Result<Self, Error> {
        Ok(Self {
            services: FromServices::from_services(&RuleKey::rule::<R>(), &R::METADATA, bag)?,
            options: options.rule_options::<R>().cloned().unwrap_or_default(),
        })
    }
}

enum Services<'a, T> {
    Owned(T),
    Borrowed(&'a T),
}

pub struct RuleContext<'a, R: Rule> {
    query_result: &'a RuleQueryResult<R>,
    root: &'a RuleRoot<R>,
    bag: &'a ServiceBag,
    services: Services<'a, RuleServiceBag<R>>,
    analyzer_options: &'a AnalyzerOptions,
    options: Cow<'a, R::Options>,
}

impl<'a, R> RuleContext<'a, R>
where
    R: Rule + Sized + 'static,
{
    /// Creates the context that `R` runs with, or an error when a service that
    /// its query needs is missing.
    pub(crate) fn new(
        query_result: &'a RuleQueryResult<R>,
        root: &'a RuleRoot<R>,
        services: &'a ServiceBag,
        analyzer_options: &'a AnalyzerOptions,
    ) -> Result<Self, Error> {
        let rule_key = RuleKey::rule::<R>();
        Ok(Self {
            query_result,
            root,
            bag: services,
            services: Services::Owned(FromServices::from_services(
                &rule_key,
                &R::METADATA,
                services,
            )?),
            analyzer_options,
            options: analyzer_options
                .rule_options::<R>()
                .map_or_else(|| Cow::Owned(R::Options::default()), Cow::Borrowed),
        })
    }

    #[inline]
    pub(crate) fn from_inputs(
        query_result: &'a RuleQueryResult<R>,
        root: &'a RuleRoot<R>,
        bag: &'a ServiceBag,
        inputs: &'a RuleInputs<R>,
        analyzer_options: &'a AnalyzerOptions,
    ) -> Self {
        Self {
            query_result,
            root,
            bag,
            services: Services::Borrowed(&inputs.services),
            analyzer_options,
            options: Cow::Borrowed(&inputs.options),
        }
    }

    pub fn query(&self) -> &RuleQueryResult<R> {
        self.query_result
    }

    /// Returns the group that belongs to the current rule
    pub fn group(&self) -> &'static str {
        <R::Group as RuleGroup>::NAME
    }

    /// Returns the category that belongs to the current rule
    pub fn category(&self) -> RuleCategory {
        <<R::Group as RuleGroup>::Category as GroupCategory>::CATEGORY
    }

    /// Returns a clone of the AST root
    pub fn root(&self) -> RuleRoot<R> {
        self.root.clone()
    }

    /// Returns the metadata of the rule
    ///
    /// The metadata contains information about the rule, such as the name, version, language, and whether it is recommended.
    ///
    /// ## Examples
    /// ```rust,ignore
    /// declare_lint_rule! {
    ///     /// Some doc
    ///     pub(crate) Foo {
    ///         version: "0.0.0",
    ///         name: "foo",
    ///         language: "js",
    ///         recommended: true,
    ///     }
    /// }
    ///
    /// impl Rule for Foo {
    ///     const CATEGORY: RuleCategory = RuleCategory::Lint;
    ///     type Query = ();
    ///     type State = ();
    ///     type Signals = ();
    ///     type Options = ();
    ///
    ///     fn run(ctx: &RuleContext<Self>) -> Self::Signals {
    ///         assert_eq!(ctx.metadata().name, "foo");
    ///     }
    /// }
    /// ```
    pub fn metadata(&self) -> &RuleMetadata {
        &R::METADATA
    }

    /// It retrieves the options that belong to a rule, if they exist.
    ///
    /// In order to retrieve a typed data structure, you have to create a deserializable
    /// data structure and define it inside the generic type `type Options` of the [Rule]
    ///
    /// ## Examples
    ///
    /// ```rust,ignore
    /// use biome_analyze::{declare_lint_rule, Rule, RuleCategory, RuleMeta, RuleMetadata};
    /// use biome_analyze::context::RuleContext;
    /// use serde::Deserialize;
    /// declare_lint_rule! {
    ///     /// Some doc
    ///     pub(crate) Name {
    ///         version: "0.0.0",
    ///         name: "name",
    ///         recommended: true,
    ///     }
    /// }
    ///
    /// #[derive(Deserialize)]
    /// struct RuleOptions {}
    ///
    /// impl Rule for Name {
    ///     const CATEGORY: RuleCategory = RuleCategory::Lint;
    ///     type Query = ();
    ///     type State = ();
    ///     type Signals = ();
    ///     type Options = RuleOptions;
    ///
    ///     fn run(ctx: &RuleContext<Self>) -> Self::Signals {
    ///         if let Some(options) = ctx.options() {
    ///             // do something with the options now
    ///         }
    ///     }
    /// }
    /// ```
    pub fn options(&self) -> &R::Options {
        &self.options
    }

    /// Returns the JSX runtime in use.
    pub fn jsx_runtime(&self) -> JsxRuntime {
        self.analyzer_options
            .jsx_runtime()
            .expect("jsx_runtime should be provided")
    }

    /// Returns the JSX factory identifier (e.g., "h" or "React")
    pub fn jsx_factory(&self) -> Option<&str> {
        self.analyzer_options.jsx_factory()
    }

    /// Returns the JSX fragment factory identifier (e.g., "Fragment")
    pub fn jsx_fragment_factory(&self) -> Option<&str> {
        self.analyzer_options.jsx_fragment_factory()
    }

    /// Checks whether the provided text belongs to globals
    pub fn is_global(&self, text: &str) -> bool {
        self.analyzer_options
            .globals()
            .iter()
            .any(|global| global.as_ref() == text)
    }

    /// Returns the source type of the current file
    pub fn source_type<T: 'static>(&self) -> &T {
        self.bag
            .get_service::<T>()
            .expect("Source type is not registered")
    }

    /// The file path of the current file
    pub fn file_path(&self) -> &Utf8Path {
        &self.analyzer_options.file_path
    }

    pub fn working_directory(&self) -> Option<&Utf8Path> {
        self.analyzer_options.working_directory.as_deref()
    }

    /// Returns the preferred quote that should be used when providing code actions
    pub fn preferred_quote(&self) -> PreferredQuote {
        self.analyzer_options.preferred_quote()
    }

    /// Returns the preferred JSX quote that should be used when providing code actions
    pub fn preferred_jsx_quote(&self) -> PreferredQuote {
        self.analyzer_options.preferred_jsx_quote()
    }

    /// Returns the preferred indentation style that should be when providing code actions.
    pub fn preferred_indentation(&self) -> PreferredIndentation {
        self.analyzer_options.preferred_indentation()
    }

    /// Attempts to retrieve a service from the current context
    ///
    /// ```no_test
    /// let aria_services = ctx.get_service::<AriaServices>().expect("To have the service available");
    /// ```
    pub fn get_service<T: 'static>(&self) -> Option<&T> {
        self.bag.get_service::<T>()
    }
}

impl<R> Deref for RuleContext<'_, R>
where
    R: Rule,
{
    type Target = RuleServiceBag<R>;

    fn deref(&self) -> &Self::Target {
        match &self.services {
            Services::Owned(services) => services,
            Services::Borrowed(services) => services,
        }
    }
}
