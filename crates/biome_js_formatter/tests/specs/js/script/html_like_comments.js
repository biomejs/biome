<!-- opening comment on the first line
a = 1 <!-- opening comment after code
b = a
--> closing comment at the start of a line
  --> closing comment after whitespace
/* a */ /* b */ --> closing comment after block comments
c = b-->a
d = b /* c */ --> a

call(a,
--> closing comment between arguments
b)

const array = [
--> closing comment in an empty array
]

x = condition ?
--> closing comment before the consequent
consequent : alternate

function f() {
  return (
--> closing comment in parentheses
    value
  )
}

x = /** @type {T} */ <!-- closing comment before a type cast
(y)

class C {
  p <!-- closing comment before an initializer
  = /* d */ { a: 1, b: 2 };
}
