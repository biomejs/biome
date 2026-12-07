// should generate diagnostics
export const attrs = { ['a"b']: 1 };
export const templ = { [`a"b`]: 1 };
export const escaped = { ["a\"b"]: 1 };
export const slashQuote = { ['a\\"b']: 1 };
export const apostrophe = { ["a'b"]: 1 };
export const both = { ['a"b\'c']: 1 };
