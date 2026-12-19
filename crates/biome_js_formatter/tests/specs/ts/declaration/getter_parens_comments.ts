interface A {
  get a(/* comment */): string;
  get b(
    // comment
  ): string;
}

declare class B {
  get a(/* comment */): string;
}

object = { get a(/* comment */): string { return "" } };
