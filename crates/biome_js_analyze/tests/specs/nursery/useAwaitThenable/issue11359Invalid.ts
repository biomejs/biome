/* should generate diagnostics */

type Sync = (input: { readonly id: string }) => number;
type Base = { readonly name: string };
type Deps = Base & { readonly sync?: Sync };

export async function optionalCall(deps: Deps): Promise<void> {
	await deps.sync?.({ id: "x" });
}

export async function optionalCallee(sync: Sync | undefined): Promise<void> {
	await sync?.({ id: "x" });
}
