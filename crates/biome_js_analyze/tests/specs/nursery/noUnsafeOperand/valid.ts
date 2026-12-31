/* should not generate diagnostics */

declare let count: number;
declare let big: bigint;
declare const label: string;
declare const choice: 1 | 2;
declare const impossible: never;
declare const input: unknown;
declare let value: any;

count * choice;
count -= 1;
count++;
--big;
big *= 2n;
-big;
~count;
count << 1;
label < "z";
impossible / 2;
function double<T extends number>(n: T) {
    return n * 2;
}

if (typeof input === "number") {
    count -= input;
}
Number(value) * 2;
+value * 2;
(value as number) * 2;
value + 1;
value += 1;
!value;
typeof value;
value === 1;
value != 1;
value && 1;
value ?? 1;
"key" in value;
value instanceof Object;
value = 1;
value ||= 1;
value &&= 1;
value ??= 1;

declare const pair: [any, number];
pair[1]++;
pair[1] -= 1;
declare function key(strings: TemplateStringsArray): "count";
declare const data: { price: any; count: number };
data[key`price`]++;
pair["1"]++;
pair["00"]++;
declare const largeKeys: { "1152921504606847000": any; "1152921504606847200": number };
largeKeys[0x1000000000000081]++;
