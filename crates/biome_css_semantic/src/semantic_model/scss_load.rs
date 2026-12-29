use std::cmp::Ordering;

use biome_css_syntax::{
    AnyScssForwardVisibilityClause, AnyScssImportItem, AnyScssUseNamespace, ScssForwardAtRule,
    ScssImportAtRule, ScssModuleMemberList, ScssUseAtRule,
};
use biome_rowan::{AstSeparatedList, TokenText};

use super::model::compare_scss_function_names;

/// A stylesheet whose members an SCSS rule makes available without a namespace.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScssLoad {
    url: TokenText,
    kind: ScssLoadKind,
}

/// How an [ScssLoad] makes the members of a stylesheet available.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ScssLoadKind {
    /// `@use "theme" as *`: the file can use the public members, but doesn't export them.
    Use,
    /// `@forward "theme"`: the file exports the public members, but can't use them.
    Forward(ScssForward),
    /// `@import "theme"`: the file can use every member, and exports the public ones.
    Import,
}

/// The clauses of a `@forward` rule that rename or select functions and mixins.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScssForward {
    prefix: Option<TokenText>,
    visibility: ScssForwardVisibility,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum ScssForwardVisibility {
    All,
    Show(Box<[TokenText]>),
    Hide(Box<[TokenText]>),
}

impl ScssLoad {
    /// Returns `None` for a `@use` that adds a namespace.
    pub(crate) fn from_use(rule: &ScssUseAtRule) -> Option<Self> {
        let AnyScssUseNamespace::ScssUseAllNamespace(_) = rule.as_clause()?.namespace().ok()?
        else {
            return None;
        };
        Some(Self {
            url: rule.url().ok()?.inner_string_text().ok()?,
            kind: ScssLoadKind::Use,
        })
    }

    pub(crate) fn from_forward(rule: &ScssForwardAtRule) -> Option<Self> {
        let prefix = match rule.as_clause() {
            Some(clause) => Some(
                clause
                    .prefix()
                    .ok()?
                    .value_token()
                    .ok()?
                    .token_text_trimmed(),
            ),
            None => None,
        };
        let visibility = match rule.visibility_clause() {
            None => ScssForwardVisibility::All,
            Some(AnyScssForwardVisibilityClause::ScssShowClause(clause)) => {
                ScssForwardVisibility::Show(function_and_mixin_names(&clause.members()))
            }
            Some(AnyScssForwardVisibilityClause::ScssHideClause(clause)) => {
                ScssForwardVisibility::Hide(function_and_mixin_names(&clause.members()))
            }
        };
        Some(Self {
            url: rule.url().ok()?.inner_string_text().ok()?,
            kind: ScssLoadKind::Forward(ScssForward { prefix, visibility }),
        })
    }

    /// Plain CSS imports are left out, because they don't load Sass members.
    pub(crate) fn from_import(rule: &ScssImportAtRule) -> Vec<Self> {
        rule.imports()
            .iter()
            .filter_map(|item| match item.ok()? {
                AnyScssImportItem::CssString(url) => Some(Self {
                    url: url.inner_string_text().ok()?,
                    kind: ScssLoadKind::Import,
                }),
                _ => None,
            })
            .collect()
    }

    pub fn url(&self) -> &str {
        self.url.text()
    }

    pub fn kind(&self) -> &ScssLoadKind {
        &self.kind
    }
}

impl ScssForward {
    /// Returns the name that the function or mixin forwarded as `name` has in the loaded
    /// stylesheet, or `None` if this rule can't forward anything as `name`.
    pub fn original_name<'a>(&self, name: &'a str) -> Option<&'a str> {
        let is_listed = |names: &[TokenText]| {
            names
                .iter()
                .any(|listed| compare_scss_function_names(listed.text(), name) == Ordering::Equal)
        };
        // `show` and `hide` list the names with the prefix.
        let is_visible = match &self.visibility {
            ScssForwardVisibility::All => true,
            ScssForwardVisibility::Show(names) => is_listed(names),
            ScssForwardVisibility::Hide(names) => !is_listed(names),
        };
        if !is_visible {
            return None;
        }
        let Some(prefix) = &self.prefix else {
            return Some(name);
        };
        let (start, original) = name.split_at_checked(prefix.text().len())?;
        (compare_scss_function_names(start, prefix.text()) == Ordering::Equal).then_some(original)
    }
}

fn function_and_mixin_names(members: &ScssModuleMemberList) -> Box<[TokenText]> {
    members
        .iter()
        .filter_map(|member| {
            let name = member.ok()?.as_css_identifier()?.value_token().ok()?;
            Some(name.token_text_trimmed())
        })
        .collect()
}
