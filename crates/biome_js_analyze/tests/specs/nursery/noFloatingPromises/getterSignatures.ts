// should generate diagnostics

interface Task extends Promise<void> {}

interface Jobs {
	run(): Task;
}

interface Client {
	get jobs(): Jobs;
}

type WorkerState = { get ready(): Promise<void> };

declare class Job extends Promise<void> {}
declare const Base: typeof Job;
declare class Derived extends Base {}
declare function run(): Derived;

type JobConstructor = typeof Job;
type ConstructorAlias = JobConstructor;

declare class Queue {
	static get ready(): Task;
	get jobs(): Jobs;
	get jobClass(): ConstructorAlias;
}

declare class PromiseLike {
	get then(): number;
}

declare function read(): PromiseLike;
declare function getQueue(): Queue;
declare const client: Client;
declare const worker: WorkerState;
declare const queue: Queue;

export async function start() {
	client.jobs.run();
	worker.ready;
	queue.jobs.run();
	Queue.ready;
	run();

	queue.jobClass;
	getQueue().jobClass;
	read();
	await client.jobs.run();
	await worker.ready;
	await queue.jobs.run();
	await Queue.ready;
	await run();
}
