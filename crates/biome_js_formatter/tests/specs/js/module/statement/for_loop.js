for (;  ;) {
	let  x = 10;
}
for (x;;) {
	let y = 20
}
for (;y;) {
	let z = 8;
}
for (;;z) {
	let a = 3;
}
for(a;b;c) {
	let b = 3;
}
for(let aVeryLongVariableNameToEnforceLineBreaks = 0; aVeryLongVariableNameToEnforceLineBreaks; aVeryLongVariableNameToEnforceLineBreaks) {
}
for (let i = 0; i < 10;) {}
for (let i = 0; i < 10; ) {}
for (let i = 0;;) {}
for (let aVeryLongVariableNameToEnforceLineBreaks = 0; aVeryLongVariableNameToEnforceLineBreaks;) {}
for (a; b; /* after second semicolon */) {}
for (a; b /* before second semicolon */;) {}
