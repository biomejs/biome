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
declare class AmbientClient {
  get user(): UserDelegate;
}
type ObjectTypeClient = {
  get user(): UserDelegate;
};

declare const prisma: Client;
declare const ambient: AmbientClient;
declare const objClient: ObjectTypeClient;

export function run(): void {
  prisma.user.findMany();
  prisma.user.update({ id: "1" });
  ambient.user.findMany();
  objClient.user.findMany();
}
