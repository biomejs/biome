use crate::JsRuleAction;
use biome_analyze::{
    Ast, FixKind, GroupCategory, Queryable, RegistryVisitor, Rule, RuleCategory, RuleDiagnostic,
    RuleKey, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_syntax::{AnyJsRoot, JsLanguage, JsSyntaxKind, JsSyntaxNode};
use biome_rowan::{AstNode, BatchMutationExt, TextRange, TextSize};
use biome_rule_options::no_eslint_suppressions::NoEslintSuppressionsOptions;
use biome_suppression::parse_suppression_comment;
use rustc_hash::FxHashMap;
use std::sync::LazyLock;

declare_lint_rule! {
    /// Disallow ESLint suppression comments in projects that use Biome.
    ///
    /// ESLint directives do not suppress Biome diagnostics. This rule helps migrate
    /// projects by offering a fix for next-line comments whose rules have unambiguous
    /// Biome equivalents. Other directives require manual migration. Enable this
    /// rule when migrating away from ESLint, as the fix removes the ESLint directive.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// // eslint-disable-next-line no-debugger -- temporary breakpoint
    /// debugger;
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js,ignore
    /// // biome-ignore lint/suspicious/noDebugger: temporary breakpoint
    /// debugger;
    /// ```
    pub NoEslintSuppressions {
        version: "next",
        name: "noEslintSuppressions",
        language: "js",
        recommended: false,
        severity: Severity::Warning,
        fix_kind: FixKind::Unsafe,
    }
}

impl Rule for NoEslintSuppressions {
    type Query = Ast<AnyJsRoot>;
    type State = TextRange;
    type Signals = Vec<Self::State>;
    type Options = NoEslintSuppressionsOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let mut ranges = Vec::new();
        for token in ctx.query().syntax().borrowed_tokens_with_comments() {
            for trivia in token
                .leading_trivia_pieces()
                .chain(token.trailing_trivia_pieces())
            {
                if trivia.kind().is_comment() && eslint_directive(trivia.text()).is_some() {
                    ranges.push(trivia.text_range());
                }
            }
        }
        ranges
    }

    fn diagnostic(_ctx: &RuleContext<Self>, range: &Self::State) -> Option<RuleDiagnostic> {
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                *range,
                markup! { "This ESLint suppression has no effect on Biome diagnostics." },
            )
            .note(markup! { "Use a Biome suppression with the appropriate rule name and an explanation." }),
        )
    }

    fn action(ctx: &RuleContext<Self>, range: &Self::State) -> Option<JsRuleAction> {
        let token = ctx.query().syntax().covering_element(*range).into_token()?;
        if token.kind() == JsSyntaxKind::EOF {
            return None;
        }
        let pieces: Vec<_> = token.leading_trivia().pieces().collect();
        let index = pieces
            .iter()
            .position(|piece| piece.text_range() == *range)?;
        let mut next_line = false;
        for piece in &pieces[index + 1..] {
            if piece.kind().is_newline() {
                if next_line || !matches!(piece.text(), "\n" | "\r\n") {
                    return None;
                }
                next_line = true;
            } else if !piece.kind().is_whitespace() {
                return None;
            }
        }
        if !next_line {
            return None;
        }
        let replacement = migrate_next_line(pieces[index].text())?;
        let root = ctx.query().syntax();
        let start = token.text_trimmed_range().start() - root.text_range_with_trivia().start();
        let rest = root.text_with_trivia().slice(start..);
        let end = rest.find_char('\n').unwrap_or(rest.len());
        let line = rest.slice(..end);
        if line
            .find_char('\r')
            .is_some_and(|offset| offset + TextSize::from(1) != end || end == rest.len())
            || line.contains_char('\u{2028}')
            || line.contains_char('\u{2029}')
        {
            return None;
        }
        if has_neighboring_suppression(root, root.text_range_with_trivia().start() + start + end) {
            return None;
        }
        let updated = token.with_leading_trivia(pieces.iter().enumerate().map(|(i, piece)| {
            let text = if i == index {
                replacement.as_str()
            } else {
                piece.text()
            };
            (piece.kind(), text)
        }));
        let mut mutation = ctx.root().begin();
        mutation.replace_token_discard_trivia(token, updated);
        Some(JsRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            ctx.metadata().applicability(),
            markup! { "Migrate the ESLint suppression to Biome." }.to_owned(),
            mutation,
        ))
    }
}

fn has_neighboring_suppression(root: &JsSyntaxNode, end: TextSize) -> bool {
    let mut line_breaks = 0;
    let mut previous = root.token_at_offset(end).left_biased();
    while let Some(token) = previous {
        let range = token.text_range();
        let limit = range.end().min(end);
        let text = &token.text()[..usize::from(limit - range.start())];
        let mut cutoff = range.start();
        for (offset, _) in text.rmatch_indices('\n') {
            line_breaks += 1;
            if line_breaks == 3 {
                cutoff = range.start() + TextSize::of(&text[..offset]);
                break;
            }
        }
        if token
            .leading_trivia()
            .pieces()
            .chain(token.trailing_trivia().pieces())
            .any(|piece| {
                piece.kind().is_comment()
                    && piece.text_range().end() <= limit
                    && piece.text_range().end() > cutoff
                    && parse_suppression_comment(piece.text()).any(|suppression| {
                        suppression.is_ok_and(|suppression| suppression.kind.is_classic())
                    })
            })
        {
            return true;
        }
        if line_breaks == 3 {
            break;
        }
        previous = token.prev_token();
    }
    false
}

fn eslint_directive(comment: &str) -> Option<(&str, &str)> {
    let body = comment
        .strip_prefix("//")
        .or_else(|| comment.strip_prefix("/*")?.strip_suffix("*/"))?
        .trim_start_matches(is_js_whitespace);
    let end = body.find(is_js_whitespace).unwrap_or(body.len());
    let (directive, rest) = body.split_at(end);
    matches!(
        directive,
        "eslint-disable" | "eslint-enable" | "eslint-disable-line" | "eslint-disable-next-line"
    )
    .then_some((directive, rest.trim_start_matches(is_js_whitespace)))
}

fn is_js_whitespace(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}'
}

fn migrate_next_line(comment: &str) -> Option<String> {
    if comment.contains(['\n', '\r', '\u{2028}', '\u{2029}']) {
        return None;
    }
    let (directive, rest) = eslint_directive(comment)?;
    if directive != "eslint-disable-next-line" {
        return None;
    }
    let delimiter = rest.match_indices("--").find(|(index, _)| {
        (*index == 0
            || rest[..*index]
                .chars()
                .next_back()
                .is_some_and(is_js_whitespace))
            && rest[*index..]
                .trim_start_matches('-')
                .starts_with(is_js_whitespace)
    });
    let (rules, reason) = match delimiter {
        Some((index, _)) => (
            &rest[..index],
            rest[index..]
                .trim_start_matches('-')
                .trim_matches(is_js_whitespace),
        ),
        None => (rest, ""),
    };
    let mut mapped = Vec::new();
    for rule in rules.split(',') {
        let name = rule.trim_matches(is_js_whitespace);
        let name = name
            .strip_prefix('"')
            .and_then(|name| name.strip_suffix('"'))
            .or_else(|| {
                name.strip_prefix('\'')
                    .and_then(|name| name.strip_suffix('\''))
            })
            .unwrap_or(name);
        if name.is_empty() {
            continue;
        }
        let key = ESLINT_RULES.get(name).copied().flatten()?;
        if !mapped.contains(&key) {
            mapped.push(key);
        }
    }
    if mapped.is_empty() {
        return None;
    }
    let categories = mapped
        .iter()
        .map(|key| format!("lint/{key}"))
        .collect::<Vec<_>>()
        .join(" ");
    let reason = if reason.trim().is_empty() {
        "migrated from ESLint"
    } else {
        reason
    };
    if comment.starts_with("//") {
        Some(format!("// biome-ignore {categories}: {reason}"))
    } else {
        Some(format!("/* biome-ignore {categories}: {reason} */"))
    }
}

static ESLINT_RULES: LazyLock<FxHashMap<String, Option<RuleKey>>> = LazyLock::new(|| {
    #[derive(Default)]
    struct EslintRules(FxHashMap<String, Option<RuleKey>>);

    impl RegistryVisitor<JsLanguage> for EslintRules {
        fn record_category<C: GroupCategory<Language = JsLanguage>>(&mut self) {
            if matches!(C::CATEGORY, RuleCategory::Lint) {
                C::record_groups(self);
            }
        }

        fn record_rule<R>(&mut self)
        where
            R: Rule<Query: Queryable<Language = JsLanguage, Output: Clone>> + 'static,
        {
            let key = RuleKey::rule::<R>();
            for mapping in R::METADATA.sources {
                let source = &mapping.source;
                if mapping.kind.is_inspired() || !(source.is_eslint() || source.is_eslint_plugin())
                {
                    continue;
                }
                self.0
                    .entry(source.to_namespaced_rule_name())
                    .and_modify(|existing| {
                        if *existing != Some(key) {
                            *existing = None;
                        }
                    })
                    .or_insert(Some(key));
            }
        }
    }

    let mut visitor = EslintRules::default();
    crate::visit_registry(&mut visitor);
    visitor.0
});
