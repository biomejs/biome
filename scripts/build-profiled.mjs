/**
 * Run `node scripts/build-profiled.mjs <new-output-dir>` with llvm-tools-preview installed.
 * The default trainer needs Python 3 and the two sparse checkouts in release.yml.
 * To train on another workload, append a command and its arguments. The script passes
 * the instrumented CLI path as the last argument to that command.
 */
import { execFileSync } from "node:child_process";
import * as fs from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../", import.meta.url));
const [directory, trainer, ...args] = process.argv.slice(2);

if (!directory) {
	throw new Error(
		"Usage: node scripts/build-profiled.mjs <new-output-dir> [trainer ...args]",
	);
}

function run(cmd, params, options = {}) {
	return execFileSync(cmd, params, {
		cwd: root,
		encoding: "utf8",
		stdio: ["ignore", "pipe", "inherit"],
		...options,
	});
}

const host = /^host: (\S+)/m.exec(run("rustc", ["-vV"]))?.[1];

const target = process.env.BIOME_PGO_TARGET ?? host;

// A static musl executable runs on a GNU host of the same architecture
if (
	!host ||
	(target !== host && target !== host.replace(/-linux-gnu$/, "-linux-musl")) ||
	!/^(aarch64|x86_64)-(apple-darwin|pc-windows-(msvc|gnullvm)|unknown-linux-(gnu|musl))$/.test(
		target,
	)
) {
	throw new Error(`Unsupported native toolchain: ${target}`);
}

const suffix = target.includes("-windows-") ? ".exe" : "";
const sysroot = run("rustc", ["--print", "sysroot"]).trim();
const profdata = join(
	sysroot,
	"lib/rustlib",
	host,
	"bin",
	`llvm-profdata${suffix}`,
);

if (!fs.existsSync(profdata)) {
	throw new Error("Install llvm-tools-preview for the repository toolchain");
}

const manifest = join(root, "packages/@biomejs/biome/package.json");
const { version } = JSON.parse(fs.readFileSync(manifest, "utf8"));
const output = resolve(directory);

if (fs.existsSync(output)) {
	throw new Error(`Output directory already exists: ${output}`);
}

// jemalloc's build requires a space-free target directory on Unix
const work = fs.mkdtempSync(join(suffix ? tmpdir() : "/tmp", "biome-pgo-"));
const wrapper = join(work, `rustc-wrapper${suffix}`);
const raw = join(work, "raw");
const profile = join(work, "merged.profdata");
const filename = `biome${suffix}`;

function build(stage, flags) {
	const env = { ...process.env };

	for (const key of Object.keys(env)) {
		if (key.startsWith("CARGO_PROFILE_RELEASE_")) delete env[key];
	}

	delete env.RUSTFLAGS;
	delete env.CARGO_ENCODED_RUSTFLAGS;
	delete env.CARGO_BUILD_RUSTFLAGS;
	delete env[
		`CARGO_TARGET_${target.toUpperCase().replaceAll("-", "_")}_RUSTFLAGS`
	];
	delete env.RUSTC_WORKSPACE_WRAPPER;
	delete env.LLVM_PROFILE_FILE;

	env.BIOME_VERSION = version;
	env.CARGO_PROFILE_RELEASE_OPT_LEVEL = "3";
	env.RUSTC_WRAPPER = wrapper;
	env.PGO_RUSTFLAGS = [
		"-Cstrip=symbols",
		"-Ccodegen-units=1",
		"-Copt-level=3",
		...flags,
	].join("\x1f");

	// Cargo cannot fingerprint the flags appended by the wrapper
	env.CARGO_TARGET_DIR = join(work, stage);
	run(
		"cargo",
		["build", "--locked", "--release", "-p", "biome_cli", "--target", target],
		{
			env,
			stdio: "inherit",
		},
	);

	return join(env.CARGO_TARGET_DIR, target, "release", filename);
}

try {
	run("rustc", ["scripts/pgo_rustc.rs", "-o", wrapper]);
	fs.mkdirSync(raw);
	const common = [];

	if (target.endsWith("-musl")) {
		common.push("-Clink-arg=-Wl,-z,pack-relative-relocs");
	}

	const instrumented = build("instrumented", [
		...common,
		`-Cprofile-generate=${raw}`,
	]);
	const env = { ...process.env, LLVM_PROFILE_FILE: join(raw, "%m-%p.profraw") };
	delete env.BIOME_CONFIG_PATH;

	if (trainer) {
		run(trainer, [...args, instrumented], { env, stdio: "inherit" });
	} else {
		run("python3", ["scripts/train_cli.py", instrumented], {
			env,
			stdio: "inherit",
		});
	}
	run(profdata, ["merge", "--failure-mode=any", "-o", profile, raw]);

	if (
		!/Maximum function count:\s*[1-9]/.test(run(profdata, ["show", profile]))
	) {
		throw new Error("Training produced no execution counts");
	}

	const flags = [...common, `-Cprofile-use=${profile}`];

	if (target.endsWith("-apple-darwin")) {
		flags.push("-Clink-arg=-Wl,-deduplicate");
	}

	if (target.startsWith("aarch64-")) {
		flags.push(
			"-Cllvm-args=-enable-machine-outliner=conservative-pgo",
			"-Cllvm-args=-profile-summary-cutoff-cold=999000",
			"-Cllvm-args=-outliner-benefit-threshold=40",
		);
	}

	const binary = build("optimized", flags);

	if (run(binary, ["--version"]).trim() !== `Version: ${version}`) {
		throw new Error("Unexpected version in the optimized CLI");
	}

	fs.mkdirSync(output);
	fs.copyFileSync(profile, join(output, "merged.profdata"));
	fs.copyFileSync(binary, join(output, filename));
} finally {
	fs.rmSync(work, { recursive: true, force: true });
}
