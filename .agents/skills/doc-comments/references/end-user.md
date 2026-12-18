# End-User Documentation

Read this before writing a comment that Biome publishes: rustdoc on
configuration types, CLI help, daemon-facing `Workspace` contracts, and rule or
assist documentation.

## The Reader

Write for an intelligent adult who may be using Biome or the documented feature
for the first time, and who cannot see the implementation. Do not require
knowledge of Rust, Biome internals, advanced knowledge of the target language's
idioms or terminology, or unstated ecosystem concepts.

Use an ELI18 register: beginner-friendly, accurate, and never childish. Use the
familiar word. In JavaScript documentation, write `variable`, not `binding`. Use
a term as it is when it belongs to the subject of the documented feature: a rule
about Svelte directives says "directive". Link to the documentation of a
language or platform feature instead of explaining how it works. Do not assume
client authors know Biome's Rust implementation.

Follow the [Biome philosophy](https://biomejs.dev/internals/philosophy/):

- reduce jargon, including target-language idioms;
- set clear expectations by stating the default, the effect, and any limitation
  or failure that the user has to act on;
- be specific, inclusive, and neutral; avoid vague phrases, idioms, and
  assumptions about the reader;
- keep CLI text understandable without color or other visual styling.

Use public names, such as `files.includes`, `--write`, or `openFile`, with the
spelling shown in the destination. Describe public behavior, not its Rust
representation:

```rust
// BAD:
/// Stores an `Option<IndentStyle>` consumed by the formatter.

// GOOD:
/// Uses tabs or spaces for indentation. Defaults to tabs.
```

## The Facts Are the Content

Start with a short, plain-language sentence that says what the item does. Keep
it even when the Rust name looks descriptive, because the user may see only a
help entry, an editor hover, or a rule page.

Then state the facts: what a rule checks, what it covers and skips, what a fix
changes, the accepted values and units, and each option with its default. State
them plainly, as a list when there are several. Use an example when prose leaves
the result ambiguous.

Remove a sentence that explains why an item is on a list, how Biome decides, or
how a language or platform feature works.

```text
BAD: each list item carries commentary.

The rule reports these imports:

- Default imports, because the importing file chooses the name, which makes a
  symbol harder to find across a codebase.
- Namespace imports. A namespace import whose members Biome cannot resolve is
  treated as a default import.

GOOD: the list is the content.

The rule reports these imports:

- default imports
- namespace imports
```

Use familiar, concrete words. Avoid vague pronouns, unexplained acronyms,
idioms, and dismissive words such as "obviously", "simply", or "just".

Use the reader's interface in examples: configuration snippets, shell commands,
or the public binding or wire format, not Rust for a non-Rust surface. Say what
each example demonstrates and its expected result.

## Surfaces

| Surface | Include |
| --- | --- |
| Configuration | The setting's effect, public key, default or omission behavior, accepted range or units, and relevant interactions. |
| CLI help | The action and scope, prerequisites, implications or conflicts, output, and exit behavior. Keep the first sentence useful on its own. |
| Shared configuration and CLI rustdoc | A first paragraph complete in both contexts, using only links or formatting verified in every renderer. |
| Workspace and daemon APIs | The public client contract: required prior state, state changes and persistence, interpretation of fields such as versions and positions, result meaning, and recoverable failures. Use public API concepts rather than Rust concepts such as borrowing, `Option`, or implementation structs. |
| Lint rules and assist actions | End-user website content. Also load [lint-rule-development](../../lint-rule-development/SKILL.md) for required structure, examples, and option documentation; its content requirements take precedence. |

## Check Before Finishing

1. The comment stands alone without Rust, Biome-internal, or advanced
   target-language knowledge.
2. The facts are stated plainly, with no commentary around them.
3. Public names, examples, terminology, and grammar match the destination.
4. The generated or rendered output reads correctly.
