type A = {/** X */
  Y: "z",
}
type B = {
/** X */ Y: "z",
}
type C = {/** X */
  Y: "z",
  /** X */ Z: 1,
}
interface D {
  /** A */ /** B */
  a(): void;
  // c
  [k: string]: number;
  /* d */ get x(): number;
  /* e */
  new (): D;
}
type E =
  | null
  | {/** x */
      y: number;
    };
f<{ /** X */
  a: 1 }>();
