// The comment stays in the parentheses when other parentheses enclose them.
x = ((/* biome-ignore format: test */ a  +  b) * c).d;
x = ( /* a */ ( /* biome-ignore format: test */ b  ) +  c ) * d;
((/* biome-ignore format: test */ a  +  b) * c).d;

// The comment stays in the parentheses of a left operand that the chain flattens.
x = (/* biome-ignore format: test */ a  +  b) +   c;
x = (/* biome-ignore format: test */ a  ||  b) ||   c;
x = (/* biome-ignore format: test */ a  &&  b) &&   c;
x = (/* biome-ignore format: test */ a  ??  b) ??   c;
x = (
  // biome-ignore format: test
  a  ||  b
) ||   c;
(/* biome-ignore format: test */ a  +  b) +   c;

// A suppressed unary argument keeps its trailing comment in its parentheses.
!(a   ||
  b // biome-ignore format: test
);
