// Comments after `=>`
a = num => // comment
  c;
a = (num1, num2) => // comment
  c;
a = (id) => // empty body
{};
a = (id) => // first statement
{ call(); };
a = (id) => /** @param {string} id */
  (id) => id;
foo((num) => // jsx
  <div />);
foo((num) => // call
  call());
const fn = (a) => /*
Multiple line
*/
null;

// Comments before `=>`
const f1 = (a) /* b */ /* c */ => a;
const f2 = (a) /* b *//* c */ => a;
const f3 = a /* b */ /* c */ => a;
foo((a) /* b */ /* c */ => a);
