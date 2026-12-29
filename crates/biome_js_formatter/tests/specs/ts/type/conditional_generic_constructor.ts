export type ConstructorEquals<X, Y> = (new <T>() => T) extends new <T>() => T ? true : false;
export type AbstractConstructorEquals<X, Y> = (abstract new <T>() => T) extends X ? true : false;
export type ConstructorWithoutTypeParameters<X, Y> = (new () => LongTypeName) extends Y ? true : false;
