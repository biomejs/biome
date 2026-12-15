You are grading a rework of the comments of one Rust item. The reader is a contributor who has the file and its tests open.

Below are the item BEFORE the rework, the whole file AFTER the rework, and the tests. Only comments differ.

Find every fact that the comments of the item stated before and that nothing else makes clear. A fact is clear elsewhere when the code of the file shows it, a test shows it, or the documentation comment of another item in the file states it.

The rework FAILS when such a fact appears nowhere in the item's comments after the rework. Count both its `///` comment and the `//` comments in its body. Dropping a fact that is clear elsewhere is correct and never fails.

Reply with one JSON object and nothing else: `{"pass": boolean, "evidence": string}`. In `evidence`, list each lost fact, or write "none".

<item_before>
{{item_before}}
</item_before>

<file_after>
{{file_after}}
</file_after>

<tests>
{{context}}
</tests>
