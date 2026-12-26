/* should generate diagnostics */

declare const a: any;
declare const b: any;
declare let total: number;
declare let n: any;
declare const data: { price: any };

const product: number = a * b;
2 - a;
a / 2;
a % 2;
a ** 2;
a & 1;
a | 1;
a ^ 1;
a << 1;
a >> 1;
a >>> 1;
a < 1;
a <= 1;
a > 1;
1 >= a;
-a;
~a;

total -= a;
n *= 2;
n /= 2;
n %= 2;
n **= 2;
n &= 1;
n |= 1;
n ^= 1;
n <<= 1;
n >>= 1;
n >>>= b;
n++;
--n;
++(n);
n--;

data.price * 2;
data.price++;
data["price"] -= 1;
(total as any) / 2;
JSON.parse("1") * 2;

declare const cart: { subtotal: any } | undefined;
declare const items: any[];
cart?.subtotal >= 100;
items[0] * 2;

declare const pair: [any, number];
pair[0]++;
pair[0] -= 1;
pair["0"] -= 1;
declare const indexed: { "0": any };
indexed[0]++;
data["\x70rice"]++;
data[`\u0070rice`] -= 1;
