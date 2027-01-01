let valid: Array<foo>;
let invalid1: Array<foo, Array<string>>;
let invalid2: Promise<Array<string>>;
let invalid3: Array<Foo<Bar>>;
let invalid4: Array<[number, number]>;

let readonlyInvalid1: ReadonlyArray<foo>;
let readonlyInvalid2: Promise<ReadonlyArray<string>>;
let readonlyInvalid3: ReadonlyArray<Foo<Bar>>;
let readonlyInvalid4: ReadonlyArray<[number, number]>;
let readonlyInvalid5: ReadonlyArray<ReadonlyArray<number>>;
let readonlyInvalid6: ReadonlyArray<ReadonlyArray<ReadonlyArray<number>>>;

let readonlyInvalid7: ReadonlyArray<string>[];
let readonlyInvalid8: ReadonlyArray<string>[number];
let readonlyInvalid9: Array<ReadonlyArray<string>>;
let readonlyInvalid10: keyof ReadonlyArray<string>;
let readonlyInvalid11: [ReadonlyArray<string>?, ...ReadonlyArray<string>];
let readonlyInvalid12: (ReadonlyArray<string>)[];
let readonlyInvalid13: Foo[ReadonlyArray<string>];
