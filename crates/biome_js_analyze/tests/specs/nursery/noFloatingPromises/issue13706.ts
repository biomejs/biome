/* should generate diagnostics */

// https://github.com/biomejs/biome/issues/13706
interface PrismaPromise<T> extends Promise<T> {
	[Symbol.toStringTag]: "PrismaPromise";
}

interface UserClient<T> extends PrismaPromise<T> {}

interface UserDelegate {
	findMany(): PrismaPromise<{ id: string }[]>;
	update(args: { id: string }): UserClient<{ id: string }>;
}

interface Client {
	get user(): UserDelegate;
}

declare const prisma: Client;

export function run(): void {
	prisma.user.findMany();
	prisma.user.update({ id: "1" });
}
