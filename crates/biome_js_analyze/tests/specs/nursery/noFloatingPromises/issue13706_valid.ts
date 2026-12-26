/* should not generate diagnostics */

interface PrismaPromise<T> extends Promise<T> {
	[Symbol.toStringTag]: "PrismaPromise";
}

interface UserDelegate {
	findMany(): PrismaPromise<{ id: string }[]>;
}

interface Client {
	get user(): UserDelegate;
}

declare const prisma: Client;

export async function run(): Promise<void> {
	await prisma.user.findMany();
	void prisma.user.findMany();
}
