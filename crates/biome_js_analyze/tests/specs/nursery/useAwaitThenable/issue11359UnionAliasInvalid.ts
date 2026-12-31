/* should generate diagnostics */

type SyncA = () => number;
type SyncB = () => string;
type Syncs = SyncA | SyncB;

export async function unionAlias(sync: Syncs | undefined): Promise<void> {
	await sync?.();
}

export async function unionAliasProperty(deps: { readonly sync?: Syncs }): Promise<void> {
	await deps.sync?.();
}
