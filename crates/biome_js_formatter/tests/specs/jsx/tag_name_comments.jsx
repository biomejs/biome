const line = <
  // line
  div />;

const lineWithAttributes = <
  // line
  div a="1">text</div>;

const block = < /* block */ div />;

const closingLine = <a></a // line
>;

const closingLineInChild = <div>
  <a></a // line
  > text
</div>;

const closingOwnLine = <a></a
  // own line
>;

const inLogical = <a></a // line
> || fallback;

const inBinary = <a></a // line
> + 1;

const inConditional = <a></a // line
> ? consequent : alternate;

const inTemplate = `${<a></a // line
>} tail`;

const inMember = <a></a // line
>.property;
