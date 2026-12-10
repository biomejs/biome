// Comments after a member's `| ` align with the member
type A1 =
  | /**
     * comment
     */
    a
  | b;
type A2 =
  | // comment
    a
  | b;

// A block comment before the first member prints after its `| `
type T1 = /* comment */ A | /* A comment long enough to make the union type break into multiple lines */ B;
type T2 =
  /* comment */
  | A
  | /* A comment long enough to make the union type break into multiple lines */ B;
let v: /*1*/ /*2*/ C | D;

// A comment after `:`, `=`, or `as` moves to its own line before a broken union
interface I {
  elements: // dir, exp, arg, modifiers
    | [string]
    | [string, ExpressionNode]
    | [string, ExpressionNode, ExpressionNode]
    | [string, ExpressionNode, ExpressionNode, ObjectExpression];
}
const elements: // dir, exp, arg, modifiers
  | [string]
  | [string, ExpressionNode]
  | [string, ExpressionNode, ExpressionNode]
  | [string, ExpressionNode, ExpressionNode, ObjectExpression] = [];
functionArg = a as
  // comment
  | TSESTree.ArrowFunctionExpression
  | TSESTree.ArrowFunctionExpression
  | TSESTree.FunctionExpression;

// A comment in a conditional branch
type C = any extends B
  ? // Comment
    B | C
  : D;

// A dangling comment of an empty object member prints once
type F = (
  a:
    | {
        // comment
      }
    | {
        // comment
      },
) => void;
