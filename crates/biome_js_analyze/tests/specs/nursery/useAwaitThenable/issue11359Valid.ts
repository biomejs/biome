/* should not generate diagnostics */

type Hook = (input: { readonly id: string }) => Promise<void>;
type Base = { readonly name: string };
type Deps = Base & { readonly hook?: Hook };

export async function optionalCall(deps: Deps): Promise<void> {
	await deps.hook?.({ id: "x" });
}

export async function guardedCall(deps: Deps): Promise<void> {
	if (deps.hook === undefined) return;
	await deps.hook({ id: "x" });
}

export async function plainCall(hook: Hook): Promise<void> {
	await hook({ id: "x" });
}

export async function optionalCallee(hook: Hook | undefined): Promise<void> {
	await hook?.({ id: "x" });
}
