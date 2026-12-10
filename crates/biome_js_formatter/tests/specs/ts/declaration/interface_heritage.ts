interface Foo<FOOOOOOOOOOOOOOOOOOOOOOOOOO, FOOOOOOOOOOOOOOOOOOOOOOO> extends Foo {}
export interface ThirdVeryLongAndBoringInterfaceName extends ALongAndBoringInterfaceName {
  c: string;
}
export interface ThirdVeryLongAndBoringInterfaceName extends ALongAndBoringInterfaceName, AnotherLongAndBoringInterfaceName {
  c: string;
}
export interface ThirdVeryLongAndBoringInterfaceName extends AVeryLongAndBoringInterfaceName, AnotherVeryLongAndBoringInterfaceName {
  c: string;
}
interface CommentBox extends React.Component<{ url: string; pollInterval: number }, CommentData> {}
interface A_long_long_long_long_long_long_long_long_name2 extends eslint.Rule.RuleModule {}
export interface MarkDef<M extends string | Mark = Mark, ES extends ExprRef | SignalRef = ExprRef | SignalRef> extends A, B, C {}

interface I1 // c1
// c2
extends B {}

interface I2<T> /* c1 */ // c2
extends B, C {}

interface I3 extends // c1
B {}

interface I4 extends /* c1 */ B, // c2
C {}

interface I5<Foo>
/* Comment */
extends MethodDefinitionNonComputedNameBase, Foo {}

interface ReallyReallyLongName<TypeArgumentNumberOne, TypeArgumentNumberTwo, TypeArgumentNumberThree> // 1
// 2
extends BaseInterface {}
