interface Box<T> { value: T; inner: { value: T } }
declare const box: Box<number>;
box;
box.inner;
interface Factory<U> { (): Box<U> }
declare const factory: Factory<number>;
factory;
interface Anonymous { (): { value: number } }
declare const anonymous: Anonymous;
anonymous;
declare class A { readonly size: number }
declare class B extends A { get size(): number; }
declare const b: B;
b.size;
class Both {
    static m() {}
    m() {}
    static use() { const Both = { m: 1 }; this.m; }
}
Both.m;
