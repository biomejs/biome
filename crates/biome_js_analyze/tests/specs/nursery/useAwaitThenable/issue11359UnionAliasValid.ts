/* should not generate diagnostics */

type HookA = () => Promise<void>;
type HookB = () => Promise<string>;
type Hooks = HookA | HookB;

export async function unionAlias(hook: Hooks | undefined): Promise<void> {
	await hook?.();
}

export async function unionAliasProperty(deps: { readonly hook?: Hooks }): Promise<void> {
	await deps.hook?.();
}

export async function unionAliasDirect(hook: Hooks): Promise<void> {
	await hook();
}
