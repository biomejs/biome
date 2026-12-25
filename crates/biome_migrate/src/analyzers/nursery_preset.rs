use crate::{MigrationAction, declare_migration};
use biome_analyze::context::RuleContext;
use biome_analyze::{Ast, FixKind, Rule, RuleDiagnostic};
use biome_console::markup;
use biome_diagnostics::category;
use biome_json_syntax::{JsonMember, JsonMemberList, JsonObjectValue, T};
use biome_rowan::{AstNode, BatchMutationExt, TokenText};

declare_migration! {
    pub(crate) NurseryPreset {
        version: "2.6.0",
        name: "nurseryPreset",
        fix_kind: FixKind::Safe,
    }
}

impl Rule for NurseryPreset {
    type Query = Ast<JsonMember>;
    /// The name of the option, either `preset` or `recommended`.
    type State = TokenText;
    type Signals = Option<Self::State>;
    type Options = ();

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let member = ctx.query();
        let name = member.name().ok()?.inner_string_text()?;
        if !matches!(name.text(), "preset" | "recommended") {
            return None;
        }
        // The path is relative to `linter`, so it also matches the `nursery`
        // group of an override.
        let nursery = parent_member(member, "nursery")?;
        let rules = parent_member(&nursery, "rules")?;
        parent_member(&rules, "linter")?;
        Some(name)
    }

    fn diagnostic(ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        Some(
            RuleDiagnostic::new(
                category!("migrate"),
                ctx.query().name().ok()?.range(),
                markup! {
                    "The option "<Emphasis>{state.text()}</Emphasis>" has no effect in the "<Emphasis>"nursery"</Emphasis>" group."
                }
                .to_owned(),
            )
            .note(markup! {
                "Presets don't apply to nursery rules."
            }),
        )
    }

    fn action(ctx: &RuleContext<Self>, _state: &Self::State) -> Option<MigrationAction> {
        let member = ctx.query();
        let mut mutation = ctx.root().begin();

        // A member list separates its members with commas, so one of the commas
        // around the member is removed with it.
        let next_comma = member
            .syntax()
            .next_token()
            .filter(|token| token.kind() == T![,]);
        let prev_comma = member
            .syntax()
            .prev_token()
            .filter(|token| next_comma.is_none() && token.kind() == T![,]);
        let next_token = match &next_comma {
            Some(comma) => comma.next_token(),
            None => member.syntax().next_token(),
        };

        // A removed token takes its trivia with it. Only the trivia inside the
        // member, and the trivia after it up to the end of its line, belongs to
        // the member. The rest can hold comments about other members, so it
        // moves to the next token.
        if let Some(next_token) = next_token {
            let next_token_starts_line = next_token.has_leading_newline();
            let mut kept_trivia = Vec::new();
            if let Some(comma) = &prev_comma {
                kept_trivia.extend(comma.leading_trivia().pieces());
                kept_trivia.extend(comma.trailing_trivia().pieces());
            }
            if let Some(first_token) = member.syntax().first_token() {
                kept_trivia.extend(first_token.leading_trivia().pieces());
            }
            if let Some(comma) = &next_comma {
                kept_trivia.extend(comma.leading_trivia().pieces());
                if !next_token_starts_line {
                    // A comment between the next comma and a member on the same
                    // line describes that member.
                    kept_trivia.extend(
                        comma
                            .trailing_trivia()
                            .pieces()
                            .skip_while(|piece| !piece.is_comments()),
                    );
                }
            }
            // A next token that starts a line has its own line break and
            // indentation, so the kept trivia ends after its last comment.
            // A next token on the line of the member needs the kept line break,
            // because a line comment before the member would otherwise also
            // comment out that token.
            if next_token_starts_line {
                let comments_end = kept_trivia
                    .iter()
                    .rposition(|piece| piece.is_comments())
                    .map_or(0, |index| index + 1);
                kept_trivia.truncate(comments_end);
            }
            if !kept_trivia.is_empty() {
                mutation.replace_token_discard_trivia(
                    next_token.clone(),
                    next_token.prepend_trivia_pieces(kept_trivia),
                );
            }
        }

        mutation.remove_node(member.clone());
        for comma in prev_comma.into_iter().chain(next_comma) {
            mutation.remove_token(comma);
        }

        Some(MigrationAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            ctx.metadata().applicability(),
            markup! {
                "Remove the option."
            },
            mutation,
        ))
    }
}

/// Returns the member that is named `name` and whose value is the object that
/// directly contains `member`.
fn parent_member(member: &JsonMember, name: &str) -> Option<JsonMember> {
    member
        .parent::<JsonMemberList>()?
        .parent::<JsonObjectValue>()?
        .parent::<JsonMember>()
        .filter(|parent| {
            parent
                .name()
                .ok()
                .and_then(|parent_name| parent_name.inner_string_text())
                .is_some_and(|parent_name| parent_name.text() == name)
        })
}
