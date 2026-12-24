//! Finds the rules that can't report anything for a file, before any of them
//! runs.
//!
//! Many rules look for syntax that most files don't have, such as a `switch`
//! statement. The parser records the kinds of the nodes in a tree. The
//! [RuleRegistryBuilder](crate::RuleRegistryBuilder) leaves out a rule that
//! queries syntax nodes when none of its kinds occurs, together with the
//! visitors and services that only this rule needs.
//!
//! Leaving out a rule has the effect of disabling it for the file. The recorded
//! kinds err on the side of running a rule: they can contain a kind that the
//! tree lacks, never the opposite.

use crate::{QueryKey, Queryable, Rule};
use biome_rowan::{Language, SyntaxKindSet};

/// The facts about the file that a tree was parsed from.
pub struct SourceFacts<L: Language> {
    node_kinds: SyntaxKindSet<L>,
}

impl<L: Language> SourceFacts<L> {
    /// Creates the facts of a tree. `node_kinds` must contain the kind of every
    /// node of the tree.
    pub fn new(node_kinds: SyntaxKindSet<L>) -> Self {
        Self { node_kinds }
    }

    /// Returns the part of `kinds` that can occur in the tree.
    pub(crate) fn present_kinds(&self, kinds: SyntaxKindSet<L>) -> SyntaxKindSet<L> {
        self.node_kinds.intersection(kinds)
    }

    /// Returns whether the file lacks something that `R` needs.
    pub(crate) fn rules_out<R>(&self) -> bool
    where
        R: Rule<Query: Queryable<Language = L>> + 'static,
    {
        matches!(
            <R::Query as Queryable>::key(),
            QueryKey::Syntax(kinds) if self.present_kinds(kinds).is_empty()
        )
    }
}
