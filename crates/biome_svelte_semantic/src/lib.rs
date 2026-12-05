//! A semantic model for Svelte components.
//!
//! A Svelte component spreads one set of names over a module script, an
//! instance script, and a template whose blocks introduce their own names.
//! This crate records the scopes of a component, the declarations in them, and
//! how each name in the component resolves, so analyzers can answer questions
//! that cross snippet boundaries without reproducing Svelte's scoping rules.
//!
//! The model resolves names only. It does not infer types, track reactive
//! dependencies, or reproduce compiler diagnostics.

#![deny(clippy::use_self)]

mod format_semantic_model;
mod semantic_model;
#[cfg(test)]
mod tests;

pub use semantic_model::*;
