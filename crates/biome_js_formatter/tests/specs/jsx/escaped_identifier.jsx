// Prettier rejects escapes in JSX names, so they keep their source text.
const element = <Foo.B\u0061r attribute={\u0061}>{\u0062}</Foo.B\u0061r>;
