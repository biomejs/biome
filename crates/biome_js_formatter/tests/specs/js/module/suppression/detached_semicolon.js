// A suppressed statement prints a `;` on its own line right after its content
// biome-ignore format: test
debugger

;[]

// biome-ignore format: test
for (   a in   b)   foo (   )

;[]

// Comments before the `;` keep the source text
// biome-ignore format: test
foo (   )
// comment
;
