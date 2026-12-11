// Comments between a head and a block body stay before the `{`
if (a) /* if */ {
	b();
}
if (a) {} else /* else */ {
	b();
}
while (a) // while
{
	b();
}
for (;;) /* for */ {}
for (a in b) // for in
{}
for (a of b) /* for of */ {}
do // do
{} while (a);

// An own-line or multi-line comment puts the body on the next line
if (a)
// if
{
	b();
}
if (a) {} else
// else
{}
while (a) /*
 * while
 */ {}
for (a of b)
// own line
b();

// Several comments in the same gap stay in order
if (a) // a
// b
{}
if (a) /* a */ // b
{}
if (a)
// a
/* b */ {}
if (a) /* a */
// b
{}
for (a of b) // a
/* b */
b();

// Comments after `else`, including before an `else if`
if (a) {} else // else
if (b) {}
if (a) {} else
// else
if (b) {}
if (a) b(); else /* else */ c();

// Comments before `else`
if (a) {}

/* before else */
else {}
if (a) {} // a
// b
else {}
if (a) {}
// a

// b
else {}
if (a) b(); // trails b

// leads else
else c();

// Nested statements
for (;;) if (a) // if
{} else {}
for (;;)
	if (a) b();
	// before else
	else c();
if (a) /* nested */ if (b) c(); else d();
for (x of y) while (a) // while
;

// A comment in a `for` head without clauses leads the body
for /* a */ (;;) {}
for (/* a */;;);
