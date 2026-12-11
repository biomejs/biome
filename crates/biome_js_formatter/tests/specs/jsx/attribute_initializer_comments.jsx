<div attr=/* same line */"foo"></div>;

<div attr= /* end of line */
  "foo"></div>;

<div attr=
  /* own line */
  "foo"></div>;

<div attr=
  /* own line before value */ "foo"></div>;

<div attr= // line
  "foo"></div>;

<div attr=
  // own line
  "foo"></div>;

<div attr= /* a */ /* b */
  "foo"></div>;

<div attr= /* a */ // b
  "foo"></div>;

<div attr= // a
  // b
  "foo"></div>;

<div attr= // a
  /* b */
  "foo"></div>;

<div attr= /* block */
  {value}></div>;

<div attr= // line before an expression
  {value} other="1"></div>;

<div attr= // not the last attribute
  "foo" other="1">text</div>;

<div attr= // line before children
  "foo">text</div>;

<div>
  <span attr= // line in a child
    "foo" /> text
</div>;

x = cond && <div attr= // line in a logical expression
  "foo" />;

call(<div attr= // line in an argument
  "foo" />, second);

<div attr= // line in an attribute value
  "foo" value=<span inner= // inner
    "bar" />>text</div>;

y = <div attr= // line in a logical expression operand
  "foo" /> || fallback;

y = <div attr= // line in a conditional test
  "foo" /> ? consequent : alternate;
