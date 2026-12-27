/* should generate diagnostics */
function staticAccess(x: any) {
	x.a;
}

function longChain(x: any) {
	x.a.b.c.d.e.f.g;
}

function nestedAny(x: { a: any }) {
	x.a.b.c.d.e.f.g;
}

function computedLiteral(x: any) {
	x["a"];
}

function computedChain(x: any) {
	x["a"]["b"]["c"];
}

function optionalAccess(x: any) {
	x?.a;
}

function optionalComputedAccess(x: any) {
	x?.["a"];
}

function parenthesizedChain(x: any) {
	(x.a).b;
}

function inheritedMember(x: any) {
	x.constructor;
}

function anyKey(x: { a: number }, y: any) {
	x[y];
}

function optionalAnyKey(x: { a: number } | undefined, y: any) {
	x?.[y];
}

function anyKeyOnArray(x: string[], y: any) {
	x[y];
}

function anyKeyFromCall(x: { a: number }, y: () => any) {
	x[y()];
}

function anyKeyAssertion(x: { a: number }) {
	x[1 as any];
}

function assignment(x: any) {
	x.a = 1;
}

function computedAssignment(x: any) {
	x["a"] = 1;
}

function anyKeyAssignment(x: { a: number }, y: any) {
	x[y] = 1;
}

function compoundAssignment(x: any) {
	x.count += 1;
}

function deleteAccess(x: any) {
	delete x.a;
}

function callResult(x: { get(): any }) {
	x.get().value;
}

function jsonParse(text: string) {
	JSON.parse(text).value;
}

class C {
	getObs$: any;
	getPopularDepartments(): void {
		this.getObs$.pipe().subscribe((res: unknown) => {
			console.log(res);
		});
	}
}

function callOnAny(x: any) {
	x.a().b.c;
}

function nonNullAssertion(x: any) {
	x.a!.b;
}

function anyKeyFromMember(x: { a: number }, y: any) {
	x[y.z];
}

function anyObjectAndKey(o: any, k: any) {
	o[k];
}
