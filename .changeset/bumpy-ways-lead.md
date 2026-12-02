---
"@biomejs/biome": patch
---

Fixed [#13574](https://github.com/biomejs/biome/issues/13574): the Tailwind CSS rules no longer make Biome scan the whole project. When [`tailwind.stylesheet`](https://biomejs.dev/reference/configuration/#tailwindstylesheet) is set, Biome reads only that stylesheet and the files it imports. Native builds report an error if the stylesheet is missing, outside the project folder, or force-ignored by `files.includes`. WebAssembly builds of Biome don't read the stylesheet, so the rules use the default Tailwind CSS configuration there.

[`useTailwindSortedClasses`](https://biomejs.dev/linter/rules/use-tailwind-sorted-classes/), [`noTailwindRawColors`](https://biomejs.dev/linter/rules/no-tailwind-raw-colors/), [`noTailwindRestrictedClasses`](https://biomejs.dev/linter/rules/no-tailwind-restricted-classes/), and [`noTailwindConflictingClasses`](https://biomejs.dev/linter/rules/no-tailwind-conflicting-classes/) no longer belong to the `project` domain.
