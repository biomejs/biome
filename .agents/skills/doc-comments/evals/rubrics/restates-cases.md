You are grading the `///` documentation comment of one Rust item. The reader is a contributor who has the item's code and its tests open.

Decide whether the `///` comment lists cases that the code or the tests already show.

A sentence FAILS when both of these hold:

1. It names specific input forms that the item accepts or rejects. Examples are a list of syntax variants, a bullet list of accepted declarations, and a sentence about one variant such as "A rest element holds nothing."
2. The item's code or the tests already show that form.

A sentence PASSES when it does one of these:

- It says what the item returns or does.
- It states, in general terms, the rule that decides the result. One sentence that gives the conditions of the rule passes even when tests cover those conditions.
- It gives an example to illustrate a term or the summary.
- It states an effect on shared state.
- It states the intent to match another tool's behavior, without listing differences.

Grade only the `///` comment above the item. Ignore `//` comments inside the body.

Reply with one JSON object and nothing else: `{"pass": boolean, "evidence": string}`. `pass` is true only when no sentence fails. In `evidence`, quote each failing sentence, or write "none".

<item>
{{item_after}}
</item>

<tests>
{{context}}
</tests>
