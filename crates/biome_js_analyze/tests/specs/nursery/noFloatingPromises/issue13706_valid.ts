/* should not generate diagnostics */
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
	get ready(): Promise<void>;
}

declare const prisma: Client;

export async function run(): Promise<{ id: string }[]> {
	await prisma.user.update({ id: "1" });
	await prisma.ready;
	void prisma.user.findMany();
	return prisma.user.findMany();
}
