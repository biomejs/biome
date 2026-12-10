foo<
  /* Comment */ Type
>(value);
foo</* Comment */
  Type>(value);
foo<Type /* Comment */>(value);
foo<
  Type /* Comment */
>(value);
createObject<
  {
    [key in keyof Function]: TypeInfo | null
  }
  // comment
>();
createObject<
  {
    [key in keyof Function]: TypeInfo | null
  } // first
  // second
>();
const x: Foo<{ a: string } // comment
> = y;
