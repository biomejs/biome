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
}

type TypeLiteralClient = {
	get user(): UserDelegate;
};

declare const prisma: Client;
declare const literalClient: TypeLiteralClient;
declare const plainClient: { user: UserDelegate };

export function run(): void {
	prisma.user.findMany();
	prisma.user.update({ id: "1" });
	literalClient.user.findMany();
	plainClient.user.findMany();
}
