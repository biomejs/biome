// Dangling comments keep one empty line between them
function a() {
  // a

  // b


  /* c */
}
{
  /* a */

  /* b */
}
class A {
  // a

  /* b */
}
const object = {
  /* a */

  // b
};
const array = [
  // a

  // b
];
call(
  // a

  // b
);
switch (a) {
  // a

  // b
}
try {
  // a

  // b
} finally {
  /* a */
  /* b */
}
const arrow = () => {

  // a

  // b

};
