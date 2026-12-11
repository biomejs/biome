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

// After a line comment in the head, the comments stay in order
for (x in // head
y) // after
;
