const obj = {
  key: /**
   * multi-line
   */ value,
};
class A {
  prop = /**
   * multi-line
   */ value;
}
call(a = /**
 * multi-line
 */ value);
x = /** first */ /**
 * second
 */ value;
x = // line
/**
 * block
 */ value;
let y /**
 * before
 */ = value;
