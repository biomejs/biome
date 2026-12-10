interface Methods {
  m /* a */ (x): string;
  m /* a */ (): string;
  m /* a */ ? /* b */ (): string;
  m /* a */ ? /* b */ (x: string): string;
  m(x) /* c */ : string;
  m(x) /* c */
  : string;
}

interface Constructs {
  new /* a */ (x: string): string;
  new /* a */ (/* b */): string;
  new /* a */ ();
  new (x) /* c */ : string;
}

type Constructor = new /* a */ (/* b */) /* c */ => string;
type ConstructorWithParameter = new /* a */ (x: string) => string;

function f(x) /* c */ : string {}
const g = (x) /* c */ : string => x;
class C {
  get g() /* c */ : string {}
}
call(function (x) /* c */ : string {}, (x) /* c */ : string => x);
let v: { new /* a */ (x: string): string } = value;

function g(x) /* end of line */
: string {}
function h() /* end of line */
: string {}
const i = () /* end of line */
: string => x;
interface EndOfLine {
  m2() /* end of line */
  : string;
}
abstract class AbstractEndOfLine {
  abstract m() /* end of line */
  : string;
}
