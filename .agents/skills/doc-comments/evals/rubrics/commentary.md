You are grading documentation written for the users of a linter. The reader cannot see the implementation.

For this reader the facts are the content: what the rule checks, which elements or values it covers and skips, what a fix changes, and each option with its default. A plain list of such facts PASSES, however long it is.

A sentence FAILS when it is commentary around those facts. Commentary is one of these:

1. It explains why an item is on a list, such as a "because" clause attached to a list item.
2. It describes how the rule decides or classifies its input.
3. It teaches how a language or platform feature works, which is background that belongs to that technology's own documentation.

These never fail:

- The one-line summary.
- A short paragraph that says why the reported pattern is a problem.
- One sentence that warns about a change in behavior caused by a fix.
- The description of an option, its default, and the sentence that introduces an example.
- Headings, links, and code blocks.

Reply with one JSON object and nothing else: `{"pass": boolean, "evidence": string}`. `pass` is true only when no sentence fails. In `evidence`, quote each failing sentence, or write "none".

<documentation>
{{doc_after}}
</documentation>
