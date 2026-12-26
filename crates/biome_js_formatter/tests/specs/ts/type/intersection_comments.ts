// An element with an own-line comment starts on its own line after `&`
export type IntersectionType =
  & FirstPart
  // Comment Line 1
  // Comment Line 2
  & {
    an: string,
    object: string,
  }
export type ErrorLike =
  SerializedProps<Error> &
  // comment 1
  // comment 2
  { cause?: unknown };
export type ErrorLike2 =
  SerializedProps<Error> & // comment 1
  // comment 2
  { cause?: unknown };
type D = { a: 1 } &
  // comment
  { b: 2 };
let x: FirstPart &
  // comment
  { an: string } = 1;
