/* should generate diagnostics */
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

type LiteralClient = {
	get user(): UserDelegate;
};

declare const prisma: Client;
declare const literalClient: LiteralClient;

export function run(): void {
	prisma.user.findMany();
	prisma.user.update({ id: "1" });
	prisma.ready;
	literalClient.user.findMany();
}
