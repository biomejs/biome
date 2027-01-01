export function supported(): boolean {
  return !!(
    // biome-ignore lint/complexity/useOptionalChain: optional chaining creates more complicated ES2019 code
    navigator.credentials &&
    navigator.credentials.create &&
    navigator.credentials.get &&
    window.PublicKeyCredential
  );
}

export async function allDeviceNames(): Promise<(Display | VirtualScreen)[]> {
  return (
    (
      // biome-ignore lint/suspicious/noAssignInExpressions: TODO
      await (allDevicesCachedPromise ??= getAllDevices({
        ignoreDisplayGroups: true,
        quiet: true,
      }))
    ).map((device) => device.info.name)
  );
}

(
  // biome-ignore lint/suspicious/noAssignInExpressions: test
  await (a ??= b)
).map(c);

(
  // not a suppression comment
  await (a ??= b)
).map(c);

( // biome-ignore lint/suspicious/noAssignInExpressions: test
  await (a ??= b)
).map(c);

(
  // biome-ignore format: test
  await   (a ??= b)
).map(c);

const x = (
  // biome-ignore lint/style/noNonNullAssertion: test
  foo!
);

!(
  // biome-ignore lint/complexity/useOptionalChain: test
  a && a.b
);

((
  // biome-ignore lint/suspicious/noAssignInExpressions: test
  await (a ??= b)
)).map(c);

const y = (
  // biome-ignore lint/complexity/useOptionalChain: test
  navigator.credentials && navigator.credentials.create && navigator.credentials.get
);

async function assignment() {
  await (
    // biome-ignore lint/suspicious/noAssignInExpressions: test
    promise ??= load()
  );
}

for (let x = (
  // biome-ignore lint/suspicious/noAssignInExpressions: test
  a in b
);;) {}

(
  /* biome-ignore lint/suspicious/noAssignInExpressions: test */
  await (a ??= b)
).map(c);

(
  /**
   * biome-ignore lint/suspicious/noAssignInExpressions: test
   */
  await (a ??= b)
).map(c);

(
  // biome-ignore format lint/suspicious/noAssignInExpressions: test
  await   (a ??= b)
).map(c);

(
  // biome-ignore-start lint/suspicious/noAssignInExpressions: test
  await (a ??= b)
).map(c);
// biome-ignore-end lint/suspicious/noAssignInExpressions: test

type ParenthesizedType = (
  // biome-ignore lint/suspicious/noExplicitAny: test
  any
);

type ParenthesizedTypeBlock = (
  /* biome-ignore lint/suspicious/noExplicitAny: test */
  any
);

type ParenthesizedUnion = (
  // biome-ignore lint/suspicious/noExplicitAny: test
  | any
  | VeryLongTypeNameNumberOne
  | VeryLongTypeNameNumberTwo
  | VeryLongTypeNameNumberThree
)[];

type ParenthesizedIntersection = (
  // biome-ignore lint/suspicious/noExplicitAny: test
  any & VeryLongTypeNameNumberOne & VeryLongTypeNameNumberTwo & VeryLongTypeNameNumberThree
)[];

(
  // biome-ignore lint/suspicious/noExplicitAny: test
  a as any
) = 1;

(
  /* biome-ignore lint/suspicious/noExplicitAny: test */
  a as any
) = 1;
