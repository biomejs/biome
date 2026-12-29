// A member expression super class breaks before `extends`.
class A_long_long_long_long_long_long_long_long_name1 extends eslint.Rule.RuleModule {}
class A_long_long_long_long_long_long_long_long_name12 extends eslint.Rule.RuleModule! {}
class Short extends eslint.Rule.RuleModule! {}
foo(class extends aaaaaaaaaaaaaaaaaaaaaa.bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb.cccccccccccccccccc {});

// A sole heritage type hugs its type arguments.
class CommentBox extends React.Component<{ url: string; pollInterval: number }, CommentData> {}
class JiraCreatePixFraudDetectionGateway implements Pick<IssuePixFraudDetectionGateway, "createPixFraudDetectionIssue"> {
  x = 1;
}

// The type parameters break before a sole heritage clause.
class Foo<FOOOOOOOOOOOOOOOOOOOOOOOOOOO, FOOOOOOOOOOOOOOOOOOOOOOOOOOO> implements Foo {}
class Foo2<TypeArgumentNumberOne, TypeArgumentNumberTwo, TypeArgumentNumberThree> extends FOOOOOOOOOOOOOOOOOO implements BaseInterface {}
declare class MarkDef<M extends string | Mark = Mark, ES extends ExprRef | SignalRef = ExprRef | SignalRef> implements A, B, C {}

// Several heritage types fit after the keyword or each go on their own line.
class Bar extends Baaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaar implements Iaaaaaaaaaaaaaaaa, Ibbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb {
  x = 1;
}

// Non-null assertions keep the parentheses that their expression needs.
class B1 extends ({}!) {}
class B2 extends (a + b)! {}
class B3 extends a! {}
