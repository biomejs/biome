interface Box<T> { inner: { value: T }; optional?: { value: T } }
declare const box: Box<number>;
const saved = box.inner;
box.inner;
saved;
box.optional;
class Keys {
    #x = 1;
    "#x" = "public";
    #y = false;
}
const keys = new Keys();
keys["#x"];
keys["#y"];
