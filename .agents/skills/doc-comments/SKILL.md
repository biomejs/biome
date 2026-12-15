---
name: doc-comments
description: Use this skill whenever writing or editing Rust `//`, `///`, or `//!` comments in Biome, including contributor documentation and rustdoc exposed to users through configuration schemas, CLI help, workspace or daemon APIs, and lint or assist declarations. For lint or assist rustdoc, also load lint-rule-development. Do not use for formatter handling of comments in user code.
compatibility: Designed for coding agents working on the Biome codebase (github.com/biomejs/biome).
---

## Purpose

Rust syntax does not determine a comment's audience. Some comments explain the
implementation to Biome contributors. Others are published for Biome users or
client authors. Before editing a comment, trace where it is consumed by checking
nearby derives, attributes, macros, generators, generated artifacts, and help
snapshots.

A comment is better when its reader reaches the fact sooner, not when it says
more. Every sentence carries something that this reader needs and cannot get
from what is already in front of them. A contributor has the code and its tests.
A user has only the rendered page.

## Identify the Audience

| Source context | Reader and destination |
| --- | --- |
| Ordinary implementation `//`, internal item rustdoc, and most module docs | Biome contributors reading the Rust source or rustdoc |
| Rustdoc on configuration types that derive `JsonSchema`, including their fields | Biome users reading configuration descriptions from the JSON Schema |
| Rustdoc consumed by `Bpaf`, including command variants, arguments, and configuration fields | Biome users reading CLI help |
| Daemon-facing `Workspace` methods and their serialized request and response types | Authors of daemon clients and users of generated backend bindings |
| Rustdoc inside `declare_lint_rule!` or the assist macro `declare_source_rule!` | Biome users reading rule or assist documentation on the website |

A file can mix audiences, and neither `///` nor `pub` proves who the reader is.
Follow the text to its destination:

```rust
#[derive(JsonSchema)]
pub struct ExampleConfiguration {
    // Reader: a Biome user, through the JSON Schema.
    /// Enables the feature. Defaults to `true`.
    pub enabled: Option<bool>,
}

impl ExampleConfiguration {
    // Reader: a contributor, in the Rust source.
    /// Returns whether the feature runs when `enabled` is unset.
    pub fn is_enabled(&self) -> bool { ... }
}
```

A comment can also feed multiple destinations. Write for the least specialized
reader, use only formatting supported by every destination, and inspect the
rendered output.

When the reader is a user or a client author, read
[references/end-user.md](./references/end-user.md) before writing. It replaces
the contributor sections below. Direct Prose and Editing Existing Code apply to
every reader.

## Contributor Comments

Write for a contributor who knows Rust and reads the comment in one of two
places:

- At a call site, in an editor hover. This reader needs what the item is for,
  and whatever the signature leaves open.
- In the body, with the code and its tests open. This reader needs what the
  code cannot say, such as why a branch exists.

The code and its tests are the authority on individual cases. A comment may
leave cases out, and it must never be wrong. Private and public items follow the
same standard.

The contributor has no access to this conversation, the pull request, the
issue, or the diff. Describe the code at HEAD, as present-tense rationale:

```rust
// BAD: We now intern types instead of cloning them.
// GOOD: Interning avoids cloning these types on every lookup.
```

| Kind | Job |
| --- | --- |
| `//!` module docs | Explain why a module exists, its core concepts, how its pieces relate, and durable design rationale. Without a durable concept, write one line. |
| `///` item docs | Tell a reader at a call site what the item is for. For a type, describe the abstraction it represents; put non-obvious field or variant behavior on those items. |
| `//` inline comments | Explain constraints, workarounds, non-obvious coupling, or why the obvious implementation is wrong. |

### Where each fact belongs

A `///` attracts facts that belong somewhere else. Put each fact where a
contributor looks for it and where it stays correct when the code changes:

| Fact | Where it belongs |
| --- | --- |
| What a caller needs in order to use the item | The item's `///`. |
| The inputs that the item accepts or rejects, case by case | The branches that implement them and the tests that record them. Delete the list from the `///`. |
| Why one branch exists, or how it differs from another tool's behavior | A `//` beside that branch, in a sentence or two. |
| A case that neither the code nor a test makes clear | A `//` beside the branch that handles it. Move the fact there; never drop it. |

```rust
// BAD: the doc lists the cases that the `match` below it implements.
/// Returns the quote style that `literal` uses.
///
/// - A string that starts with `"` uses double quotes.
/// - A string that starts with `'` uses single quotes.
/// - A template literal with substitutions returns `None`.
/// - A JSX string returns `None`, although Prettier requotes it.
fn quote_style(...)

// GOOD: the doc states the rule. The surprising case sits beside its branch.
/// Returns the quote style that `literal` uses, or `None` when the literal
/// cannot be requoted.
fn quote_style(...) {
    match literal {
        // Prettier requotes JSX strings. Biome keeps them as written.
        AnyLiteral::JsxString(_) => None,
        ...
    }
}
```

### Writing the comment

- Start with a plain-language description of what the item returns or
  accomplishes.
- Avoid internal jargon. Explain a necessary technical term in the same
  paragraph when only this item uses it. Link to the term when several items
  share it.
- A signature shows that an item can return `None` or a fallback, and not when.
  If the summary does not already say when, add one condition: "Returns `None`
  unless the path is inside the project." One condition covers every rejected
  path.
- Describe an implementation detail only when callers need it to understand the
  behavior.
- Add an example when the signature cannot show a relationship such as overload
  selection, argument mapping, or fallback behavior. Say what the example
  demonstrates and its expected result. Keep it minimal.

### Other projects

Document the contract, not upstream coordinates. Explain the local invariant or
observable behavior before naming another project, so that the comment stays
useful without opening external source code. Mention another project when Biome
intentionally matches or diverges from its observable behavior, depends on its
public API, or preserves provenance.

State the intent to match another project once, on the item or module that owns
it. Each divergence sits beside the branch that implements it, and a local test
records the exact behavior.

Apply the rename test: if upstream could rename or move a symbol without
changing its behavior, the comment stays correct. Name the public APIs,
standards, and protocols that Biome is coupled to, and describe the behavior of
anything private. When provenance helps, place a commit-pinned permalink after
the explanation.

```rust
// BAD: Keep this broken because Prettier's `someInternalHelper` returns true.

// GOOD: Keep this group broken because flattening it would move the trailing
//       comment. Matching Prettier here is intentional.
```

## Direct Prose

Write in the present tense and active voice. Put the main clause before
supporting qualifications so readers get the point immediately. Conventional
rustdoc summaries such as `Returns...` or `Represents...` do this directly.
Rewrite openings such as `A value whose...` so the sentence first says what the
value is or does.

Relative clauses introduced by `whose`, `which`, or `that` remain useful for a
brief qualification after the main claim. Give a separate fact its own sentence,
and repeat a short noun when that is clearer than making the reader trace an
antecedent.

Use a colon to introduce a list, quotation, example, mapping, or short
definition. Write a reason, consequence, or separate explanation as its own
sentence or connect it explicitly with `because`, `when`, or `so`. Rewrite prose
labels such as "Note:" and "Reason:" as ordinary sentences; keep labels with
established semantics, such as `SAFETY:`.

State the fact that this reader needs in one clause before adding a
cross-reference. Links provide further detail or navigation, and the linked item
keeps its own contract. Replace phrases such as "as `foo` describes", "as `foo`
decides", or "as `foo` finds" with the behavior they stand for.

Replace a vague phrase such as "some cases", "various reasons", "handles edge
cases", or "etc." with the specific fact, or remove the sentence.

```rust
// BAD:
/// A cache whose entries are declaration ranges, which later lookups reuse.

// GOOD:
/// Caches results by declaration range. Later lookups reuse those results.

// BAD:
/// Does not resolve aliases: the value comes directly from syntax.

// GOOD:
/// Reads the value directly from syntax without resolving aliases.
```

## Editing Existing Code

- Edit the source comment, not a generated schema, binding, or help snapshot.
- Preserve accurate details by keeping each one where it belongs. If behavior
  changes, correct the specific prose instead of replacing it with generic text.
- When code changes, correct the comments that the change makes wrong, and
  delete the comments of removed code. A new case adds a sentence to the `///`
  only when it changes the rule that the `///` states.
- Match nearby terminology only for the same audience and destination. A long
  comment nearby is not a precedent for another one.
- Keep the change focused; do not rewrite unrelated comments to impose a voice.
- Before adding a section banner or a `// #region` marker, read
  [references/region-comments.md](./references/region-comments.md).

## Self-Check Before Finishing

Read the comments in the diff:

1. Identify the reader and every destination of each comment.
2. Make each comment understandable without the conversation, change history,
   reviewer, issue, or diff. Keep issue links only as supplemental context for
   constraints or tracked workarounds.
3. Read each contributor comment again beside its code. For every sentence,
   decide where its fact belongs. Delete a sentence that the code or a test
   already states. Move a sentence that belongs beside a branch, on another
   item, or in the module docs.
4. For a user-facing comment, run the check at the end of
   [references/end-user.md](./references/end-user.md).
