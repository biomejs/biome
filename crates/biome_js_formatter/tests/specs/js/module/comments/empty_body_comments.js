// A comment before an empty body prints between the head and the `;`
for (;;) /* for */;
for (a in b) /* for in */;
for (a of b) /* for of */;
while (a) /* while */;
do /* do */; while (a);
if (a) /* consequent */; else /* alternate */;
label: /* label */;
for (;;) // line
;

// An own-line comment moves to the head's line
while (a)
/* own line */
;
if (a)
/* a */ /* b */
;

// A line comment at the end of the head stays before the body's comments
for (x in // head
y) // after
;
for (x of // head
y) /* after */ ;
while (// head
a) // after
;

// A suppressed empty body keeps its comments on their lines
while (a) // biome-ignore format: test
;
for (;;) /* biome-ignore format: test */ ;
for (;;)
/* biome-ignore format: test */
;
while (a)
// biome-ignore format: test
;
if (a) b; else
/* biome-ignore format: test */
;
