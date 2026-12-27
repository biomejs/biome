delete (obj.key, ident);
delete (0, ident);
delete (a, b, c);
delete ((a, b));
class TestClass { #member = true; method() { delete (0, this.#member) } }
class TestClass { #member = true; method() { delete (obj.key, obj.#member) } }
