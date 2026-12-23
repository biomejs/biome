// Fits on the line after `=`: stays flat (Prettier 3.9+)
type Short = "aaaaaaaaaaaaaaaaaaaaaaaaaa" | "bbbbbbbbbbbbbbbbbbbbbbbbbbbbb" | "cccccccccc";
export type Exported = SomeLongTypeName | AnotherLongTypeName | YetAnotherTypeName<T>;
type WithParams<Key extends string, Value> = Record<Key, Value> | ReadonlyMap<Key, Value>;

// Too long for one line: every member on its own `|` line
type Long = "aaaaaaaaaaaaaaaaaaaaaaaaaa" | "bbbbbbbbbbbbbbbbbbbbbbbbbbbbb" | "cccccccccc" | "ddddddddddddddddddddddd" | "eeeeeeeeeeee";
type Nested = | (| ("aaaaaaaaaaaaaaaaaaaaaaaaaa" | "bbbbbbbbbbbbbbbbbbbbbbbbbbbbb" | "cccccccccccccccccccc"));

// Hugged unions keep the inline layout
type Hug = { aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa: string; bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb: number } | null;
type Single = | Aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa;

// Leading comments keep the existing layout
type Commented =
  // comment
  | "aaaaaaaaaaaaaaaaaaaaaaaaaa"
  | "bbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
type Fits = A | B;
type LeadingSeparator = | "aaaaaaaaaaaaaaaaaaaaaaaaaa" | "bbbbbbbbbbbbbbbbbbbbbbbbbbbbb" | "cccccccccc";
type Short = | A | B;
