/* should generate diagnostics */
interface InterfaceUndefined {
	get value(): string | undefined;
	set value(newValue: string);
}

interface InterfaceNumber {
	get value(): number;
	set value(newValue: string);
}

type TypeLiteral = {
	get value(): number;
	set value(newValue: string);
};

class ClassBoolean {
	get value(): boolean {
		return true;
	}
	set value(newValue: string) {}
}

declare class DeclaredClass {
	get value(): null;
	set value(newValue: undefined);
}

abstract class AbstractClass {
	abstract get value(): "a" | "b";
	abstract set value(newValue: "a");
}

class StaticPair {
	static get value(): number {
		return 1;
	}
	static set value(newValue: string) {}
}

class SetterBeforeGetter {
	set value(newValue: 1 | 2) {}
	get value(): 3 {
		return 3;
	}
}

class ComputedName {
	get ["value"](): number {
		return 1;
	}
	set value(newValue: string) {}
}

class PrivateName {
	get #value(): number {
		return 1;
	}
	set #value(newValue: string) {}
}

interface QuotedName {
	get "value"(): number;
	set value(newValue: string);
}

interface Parenthesized {
	get value(): (string | number);
	set value(newValue: (string));
}

interface BooleanToLiteral {
	get value(): boolean;
	set value(newValue: true);
}

interface Literals {
	get value(): -1 | 1n | "x";
	set value(newValue: 1 | -1n | "x");
}

interface VoidToUndefined {
	get value(): void;
	set value(newValue: undefined);
}

interface UnknownToString {
	get value(): unknown;
	set value(newValue: string);
}

interface PrimitiveToObject {
	get value(): string;
	set value(newValue: object);
}

interface AnyToNever {
	get value(): any;
	set value(newValue: never);
}

class NumericNames {
	get 1(): number {
		return 1;
	}
	set 1(newValue: string) {}
}

interface ComputedNumericNames {
	get [1](): number;
	set [1](newValue: string);
}
