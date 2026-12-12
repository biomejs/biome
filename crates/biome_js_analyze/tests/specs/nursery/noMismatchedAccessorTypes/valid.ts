/* should not generate diagnostics */
interface SameType {
	get value(): string;
	set value(newValue: string);
}

interface WiderSetter {
	get value(): string;
	set value(newValue: string | undefined);
}

interface OnlyGetter {
	get value(): number;
}

interface OnlySetter {
	set value(newValue: string);
}

type TypeLiteral = {
	get value(): number;
	set value(newValue: number);
};

class GetterWithoutReturnType {
	get value() {
		return "";
	}
	set value(newValue: number) {}
}

class SetterWithoutParameterType {
	get value(): string {
		return "";
	}
	set value(newValue) {}
}

class DifferentStaticModifier {
	static get value(): number {
		return 1;
	}
	set value(newValue: string) {}
}

class DifferentNames {
	get first(): number {
		return 1;
	}
	set second(newValue: string) {}
}

class PrivateAndPublic {
	get #value(): number {
		return 1;
	}
	set value(newValue: string) {}
}

class DynamicName {
	get [key](): number {
		return 1;
	}
	set [key](newValue: string) {}
}

type Alias = string;

interface TypeAlias {
	get value(): Alias;
	set value(newValue: number);
}

interface ObjectTypes {
	get value(): { a: string };
	set value(newValue: { b: string });
}

interface LiteralsToPrimitives {
	get value(): "a" | 1 | 1n | true | false;
	set value(newValue: string | number | bigint | boolean);
}

interface BooleanToLiterals {
	get value(): boolean;
	set value(newValue: true | false);
}

interface SameLiteralsWrittenDifferently {
	get value(): 0x10 | 1_000n | 'a';
	set value(newValue: 16 | 1000n | "a");
}

interface StringEscapes {
	get value(): "\x61";
	set value(newValue: "a");
}

interface UndefinedToVoid {
	get value(): undefined;
	set value(newValue: void);
}

interface NeverToString {
	get value(): never;
	set value(newValue: string);
}

interface AnyToString {
	get value(): any;
	set value(newValue: string);
}

interface StringToUnknown {
	get value(): string | null;
	set value(newValue: unknown);
}

interface ObjectToObject {
	get value(): object;
	set value(newValue: object);
}

interface StringToTemplateLiteral {
	get value(): string;
	set value(newValue: `${string}`);
}

const objectLiteral = {
	get value(): number {
		return 1;
	},
	set value(newValue: string) {},
};

interface AliasInGetterUnion {
	get value(): number | Alias;
	set value(newValue: string);
}

interface AliasInSetterUnion {
	get value(): number;
	set value(newValue: string | Alias);
}

interface AliasInNestedUnion {
	get value(): number | (string | Alias);
	set value(newValue: string);
}

interface NumberAndStringNames {
	get 1.0(): number;
	set "1.0"(newValue: string);
}

interface ComputedBigintAndStringNames {
	get [1n](): number;
	set "1n"(newValue: string);
}

interface NegativeZeroBigint {
	get value(): -0n;
	set value(newValue: 0n);
}

interface LargeHexNumber {
	get value(): 0x1000000000000081;
	set value(newValue: 1152921504606847232);
}
