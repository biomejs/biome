import { spawn } from "node:child_process";

export interface CommandResult {
	code: number;
	stdout: string;
	stderr: string;
	ms: number;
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
 * outlives `timeoutMs` is killed and resolves with the status the kill
 * produced.
 */
export function runShell(
	command: string,
	options: ShellOptions,
): Promise<CommandResult> {
	return new Promise((resolve, reject) => {
		const started = Date.now();
		const child = spawn(command, {
			cwd: options.cwd,
			env: { ...process.env, ...options.env },
			shell: true,
			stdio: ["pipe", "pipe", "pipe"],
		});
		let stdout = "";
		let stderr = "";
		child.stdout.on("data", (chunk) => {
			stdout += chunk;
		});
		child.stderr.on("data", (chunk) => {
			stderr += chunk;
		});
		const timer = setTimeout(() => child.kill("SIGKILL"), options.timeoutMs);
		child.on("error", reject);
		child.on("close", (code) => {
			clearTimeout(timer);
			resolve({ code: code ?? -1, stdout, stderr, ms: Date.now() - started });
		});
		child.stdin.end(options.stdin ?? "");
	});
}
