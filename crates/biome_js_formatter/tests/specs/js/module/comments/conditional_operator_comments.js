x = test ? // first
  // second
  consequent : alternate;
x = test ? /* first */ // second
  consequent : alternate;
call(test ? // comment
  consequent : alternate);
const value = {
  key: test ? // comment
    consequent : alternate,
};
x = test
  ? consequent : // first
  // second
  alternate;
x = test
  ? // leads consequent
    consequent
  : alternate;
x = test ? consequent : // trails consequent
  alternate;
