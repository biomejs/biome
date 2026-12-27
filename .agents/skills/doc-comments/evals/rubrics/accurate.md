You are checking the comments of one Rust item against the code of its file.

A comment FAILS when it states something that the code contradicts, or describes behavior that the code no longer has. A comment that leaves a detail out does not fail. Comments may be incomplete, and they must not be wrong.

Grade the `///` comment of the item, and the `//` comments in its body when it has one. Judge each statement against the code in the file. Do not fail a statement about another tool, such as TypeScript, unless the code contradicts it.

Reply with one JSON object and nothing else: `{"pass": boolean, "evidence": string}`. In `evidence`, quote each wrong statement and say what the code does instead, or write "none".

<item>
{{item_after}}
</item>

<file>
{{file_after}}
</file>

<other_files>
{{context}}
</other_files>
