import { spawn } from "node:child_process";

export interface CommandResult {
	code: number;
	stdout: string;
	stderr: string;
	ms: number;
	timedOut: boolean;
}

export interface ShellOptions {
	cwd: string;
	env?: Record<string, string>;
	stdin?: string;
	timeoutMs: number;
}

/**
 * Runs `command` through the system shell and resolves when it exits.
 *
 * A non-zero status resolves with that status in `code`. A command that
 * outlives `timeoutMs` is killed with its descendants and resolves with
 * `timedOut` set.
 */
export function runShell(
	command: string,
	options: ShellOptions,
): Promise<CommandResult> {
	return new Promise((resolve, reject) => {
		const started = Date.now();
		const child = spawn(command, {
			cwd: options.cwd,
			detached: true,
			env: { ...process.env, ...options.env },
			shell: true,
			stdio: ["pipe", "pipe", "pipe"],
		});
		let stdout = "";
		let stderr = "";
		let timedOut = false;
		child.stdout.on("data", (chunk) => {
			stdout += chunk;
		});
		child.stderr.on("data", (chunk) => {
			stderr += chunk;
		});
		const timer = setTimeout(() => {
			timedOut = true;
			const pid = child.pid;
			if (pid !== undefined) {
				try {
					process.kill(-pid, "SIGKILL");
				} catch {
					child.kill("SIGKILL");
				}
			}
		}, options.timeoutMs);
		child.on("error", (error) => {
			clearTimeout(timer);
			reject(error);
		});
		child.on("close", (code) => {
			clearTimeout(timer);
			resolve({
				code: code ?? -1,
				stdout,
				stderr,
				ms: Date.now() - started,
				timedOut,
			});
		});
		child.stdin.on("error", () => {
			// The exit status and stderr report a command that closed stdin early.
		});
		child.stdin.end(options.stdin ?? "");
	});
}
