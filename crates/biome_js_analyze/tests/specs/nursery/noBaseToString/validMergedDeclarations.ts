// should not generate diagnostics
// A parent class that isn't resolved can declare `toString`, also when an
// interface merged into the class extends a type without one.
declare const Base: any;
interface Empty {}

class Derived extends Base {}
interface Derived extends Empty {}

declare const derived: Derived;
String(derived);
