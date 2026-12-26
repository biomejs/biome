a,b

const f = () => (
    ____________first, ____________second, ____________third, ____________third, ____________third, ____________third, ____________third

);

(
    ____________first, ____________second, ____________third, ____________third, ____________third, ____________third, ____________third

)

function a() {
    return     ____________first, ____________second, ____________third, ____________third, ____________third, ____________third, ____________third
}

const object ={
    something: (
        ____________first, ____________second, ____________third, ____________third, ____________third, ____________third, ____________third
    )

}

a,
	// biome-ignore format: Test suppression comments
	[
		0,    1, 2
	], d;

aLongIdentifierName,
    aLongIdentifierName,
    aLongIdentifierName,
    aLongIdentifierName;

({} = a), b;
(function () {}), b;
(class {}), b;
"use strict", b;
if (x) a, b;
a, b; // trailing
// leading
a, b;
(a, b);
a, (b, c);
(a, b), c;
((a, b)), c;
((a, b), c), d;
((a), b), c;
(a), b, c;
(a, b /* c */), d;
x = (a, (b, c));
x = (aaaaaaaaaaaaaaaaaaaaaaaa, (bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb, cccccccccccccccccccccccccccc), ddddddddddddddd);
(aaaaaaaaaaaaaaaaaaaaaaaa, bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb, ccccccccccccccccc), dddddddddddddddddd, eeeeeeeeeeeeeeeeeeeee;
for ((a = 1, b), c;;) {}
for (a, (b = 1, c);;) {}
for (a = 1, b, c;;) {}
x => ((a, b), c);
x = /** @type {Foo} */ (a, b);
a = 1, b = 2, c = 3;
(a = 1, b = 2), c = 3;
a = 1, (b = 2, c = 3);
for (a = 1, b = 2, c = 3;;) {}
for ((a = 1, b = 2), c = 3;;) {}
for (a = 1, (b = 2, c = 3);;) {}
for (;; a = 1, b = 2) {}
for (; a = 1, b = 2;) {}
x => ((a = 1, b), c = 2);
for (/** @type {X} */ (a = 1, b);;) {}
for (;; /** @type {X} */ (a = 1, b)) {}
