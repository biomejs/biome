use crate::run_migration;
use biome_analyze::context::RuleContext;
use biome_analyze::{
    AnalysisFilter, AnalyzerOptions, Ast, ControlFlow, GroupCategory, MetadataRegistry, Never,
    Queryable, RegistryVisitor, Rule, RuleCategoriesBuilder, RuleCategory, RuleGroup, RuleKey,
    RuleMeta, RuleMetadata, RuleRegistry,
};
use biome_js_syntax::{AnyJsRoot, JsLanguage, JsSyntaxToken};
use biome_rowan::{
    AstNode, BatchMutation, BatchMutationExt, Direction, Language, SyntaxToken, TriviaPieceKind,
};
use biome_suppression::parse_suppression_comment;
use rustc_hash::FxHashMap;
use std::sync::LazyLock;

struct SourceMigrationGroup;
struct SourceMigrationCategory;

impl GroupCategory for SourceMigrationCategory {
    type Language = JsLanguage;
    const CATEGORY: RuleCategory = RuleCategory::Transformation;

    fn record_groups<V: RegistryVisitor<JsLanguage> + ?Sized>(registry: &mut V) {
        registry.record_group::<SourceMigrationGroup>();
    }
}

impl RuleGroup for SourceMigrationGroup {
    type Language = JsLanguage;
    type Category = SourceMigrationCategory;
    const NAME: &'static str = "migrations";

    fn record_rules<V: RegistryVisitor<JsLanguage> + ?Sized>(registry: &mut V) {
        registry.record_rule::<EslintSuppressions>();
    }
}

struct EslintSuppressions;

impl RuleMeta for EslintSuppressions {
    type Group = SourceMigrationGroup;
    const METADATA: RuleMetadata = RuleMetadata::new(
        "2.0.0",
        "eslintSuppressions",
        "Migrate ESLint suppression comments.",
        "js",
    );
}

static METADATA: LazyLock<MetadataRegistry> = LazyLock::new(|| {
    let mut metadata = MetadataRegistry::default();
    metadata.record_category::<SourceMigrationCategory>();
    metadata
});

pub fn migrate_js_suppressions(root: &AnyJsRoot, include_nursery: bool) -> Option<String> {
    let filter = AnalysisFilter {
        categories: RuleCategoriesBuilder::default()
            .with_transformation()
            .build(),
        ..AnalysisFilter::default()
    };
    let mut registry = RuleRegistry::builder(&filter, root);
    registry.record_category::<SourceMigrationCategory>();
    let mut migrated = None;
    let (_, diagnostics) = run_migration(
        root,
        filter.range,
        &AnalyzerOptions::default(),
        &METADATA,
        registry,
        |services| services.insert_service(include_nursery),
        |_| {},
        |signal| {
            for transformation in signal.transformations() {
                migrated = Some(transformation.mutation.commit().to_string());
            }
            ControlFlow::<Never>::Continue(())
        },
    );
    if diagnostics.is_empty() {
        migrated
    } else {
        None
    }
}

impl Rule for EslintSuppressions {
    type Query = Ast<AnyJsRoot>;
    type State = Vec<(JsSyntaxToken, JsSyntaxToken)>;
    type Signals = Option<Self::State>;
    type Options = ();

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let include_nursery = ctx.get_service::<bool>().copied().unwrap_or_default();
        let mut edits = Vec::new();
        for token in ctx.query().syntax().descendants_tokens(Direction::Next) {
            if let Some(replacement) = migrate_token(&token, &MAPPINGS, include_nursery) {
                edits.push((token, replacement));
            }
        }
        (!edits.is_empty()).then_some(edits)
    }

    fn transform(
        ctx: &RuleContext<Self>,
        edits: &Self::State,
    ) -> Option<BatchMutation<JsLanguage>> {
        let mut mutation = ctx.root().begin();
        for (old, new) in edits {
            mutation.replace_token_discard_trivia(old.clone(), new.clone());
        }
        Some(mutation)
    }
}

fn migrate_token<L: Language>(
    token: &SyntaxToken<L>,
    mappings: &RuleMappings,
    include_nursery: bool,
) -> Option<SyntaxToken<L>> {
    if token.text_trimmed().is_empty() {
        return None;
    }
    let leading = token.leading_trivia();
    let pieces: Vec<_> = leading.pieces().collect();
    let index = pieces.iter().rposition(|piece| piece.kind().is_comment())?;
    let comment = &pieces[index];
    if !comment.kind().is_single_line_comment() {
        return None;
    }

    let preceding = pieces[..index]
        .iter()
        .rev()
        .find(|piece| !piece.kind().is_whitespace());
    if !preceding.map_or_else(
        || token.prev_token().is_none(),
        |piece| piece.kind().is_newline(),
    ) {
        return None;
    }
    let following = &pieces[index + 1..];
    if following
        .iter()
        .filter(|piece| piece.kind().is_newline())
        .count()
        != 1
        || following.iter().any(|piece| {
            !matches!(
                piece.kind(),
                TriviaPieceKind::Whitespace | TriviaPieceKind::Newline
            )
        })
    {
        return None;
    }

    if leading
        .pieces()
        .chain(token.trailing_trivia().pieces())
        .any(|piece| {
            piece.kind().is_comment()
                && parse_suppression_comment(piece.text()).any(|suppression| {
                    suppression.is_ok_and(|suppression| suppression.kind.is_classic())
                })
        })
    {
        return None;
    }

    let replacement = migrate_comment(comment.text(), mappings, include_nursery)?;
    Some(
        token.with_leading_trivia(pieces.iter().enumerate().map(|(i, piece)| {
            (
                piece.kind(),
                if i == index {
                    replacement.as_str()
                } else {
                    piece.text()
                },
            )
        })),
    )
}

fn is_js_comment_whitespace(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}'
}

fn migrate_comment(
    comment: &str,
    mappings: &RuleMappings,
    include_nursery: bool,
) -> Option<String> {
    let body = comment
        .strip_prefix("//")
        .or_else(|| comment.strip_prefix("/*")?.strip_suffix("*/"))?
        .trim_start_matches(is_js_comment_whitespace);
    let rest = body.strip_prefix("eslint-disable-next-line")?;
    if !rest.starts_with(is_js_comment_whitespace) {
        return None;
    }
    let rest = rest.trim_start_matches(is_js_comment_whitespace);
    let (rules, reason) = rest
        .match_indices("--")
        .find_map(|(index, _)| {
            let before = &rest[..index];
            let after = rest[index..].trim_start_matches('-');
            (before.ends_with(is_js_comment_whitespace)
                && after.starts_with(is_js_comment_whitespace))
            .then_some((before, after))
        })
        .unwrap_or((rest, ""));
    let mut mapped = Vec::new();
    for rule in rules.split(',') {
        let name = rule.trim_matches(is_js_comment_whitespace);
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
        let key = mappings.0.get(name).copied().flatten()?;
        if key.group() == "nursery" && !include_nursery {
            return None;
        }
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
    let reason = if reason.trim_matches(is_js_comment_whitespace).is_empty() {
        "migrated from ESLint"
    } else {
        reason.trim_matches(is_js_comment_whitespace)
    };
    Some(if comment.starts_with("//") {
        format!("// biome-ignore {categories}: {reason}")
    } else {
        format!("/* biome-ignore {categories}: {reason} */")
    })
}

#[derive(Default)]
struct RuleMappings(FxHashMap<String, Option<RuleKey>>);

static MAPPINGS: LazyLock<RuleMappings> = LazyLock::new(|| {
    let mut mappings = RuleMappings::default();
    biome_js_analyze::visit_registry(&mut mappings);
    mappings
});

impl<L: Language> RegistryVisitor<L> for RuleMappings {
    fn record_category<C: GroupCategory<Language = L>>(&mut self) {
        if matches!(C::CATEGORY, RuleCategory::Lint) {
            C::record_groups(self);
        }
    }

    fn record_rule<R>(&mut self)
    where
        R: Rule<Query: Queryable<Language = L, Output: Clone>> + 'static,
    {
        let key = RuleKey::rule::<R>();
        for mapping in R::METADATA.sources {
            let source = &mapping.source;
            if mapping.kind.is_inspired() || !(source.is_eslint() || source.is_eslint_plugin()) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use biome_js_parser::{JsParserOptions, parse};

    #[test]
    fn migrate_comment_explanations() {
        for delimiter in [" -- ", "\t--\t", " --- "] {
            let comment = format!("// eslint-disable-next-line no-debugger{delimiter}why");
            assert_eq!(
                migrate_comment(&comment, &MAPPINGS, false).as_deref(),
                Some("// biome-ignore lint/suspicious/noDebugger: why")
            );
        }
    }

    #[test]
    fn migrate_comment_whitespace() {
        assert_eq!(
            migrate_comment(
                "// eslint-disable-next-line\u{feff}no-debugger\u{feff}--\u{feff}why",
                &MAPPINGS,
                false
            )
            .as_deref(),
            Some("// biome-ignore lint/suspicious/noDebugger: why")
        );
        assert!(
            migrate_comment(
                "// eslint-disable-next-line\u{85}no-debugger",
                &MAPPINGS,
                false
            )
            .is_none()
        );
    }

    #[test]
    fn migrate_single_line_block_comment() {
        let source = "/* eslint-disable-next-line no-debugger */\ndebugger;";
        let parsed = parse(source, Default::default(), JsParserOptions::default());
        assert_eq!(
            migrate_js_suppressions(&parsed.tree(), false).as_deref(),
            Some("/* biome-ignore lint/suspicious/noDebugger: migrated from ESLint */\ndebugger;")
        );
    }

    #[test]
    fn migrate_comment_trivia() {
        for newline in ["\n", "\r\n", "\r"] {
            let source =
                format!("// eslint-disable-next-line no-debugger{newline}debugger;{newline}");
            let parsed = parse(&source, Default::default(), JsParserOptions::default());
            let expected = format!(
                "// biome-ignore lint/suspicious/noDebugger: migrated from ESLint{newline}debugger;{newline}"
            );
            assert_eq!(
                migrate_js_suppressions(&parsed.tree(), false),
                Some(expected)
            );
        }
        for source in [
            "debugger; // eslint-disable-next-line no-debugger\ndebugger;",
            "// eslint-disable-next-line no-debugger\n\ndebugger;",
            "// biome-ignore lint/suspicious/noDebugger: existing\n// eslint-disable-next-line no-debugger\ndebugger;",
            "// eslint-disable-next-line no-debugger",
        ] {
            let parsed = parse(source, Default::default(), JsParserOptions::default());
            assert_eq!(migrate_js_suppressions(&parsed.tree(), false), None);
        }
    }
}
