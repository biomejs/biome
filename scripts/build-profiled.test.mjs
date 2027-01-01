import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import * as fs from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";

test("builds a profiled CLI with the package version", (t) => {
	const cwd = fs.mkdtempSync(join(tmpdir(), "biome build "));
	t.after(() => fs.rmSync(cwd, { recursive: true, force: true }));

	const scripts = join(cwd, "scripts");
	const manifest = join(cwd, "packages/@biomejs/biome/package.json");
	const source = join(cwd, "src/bin/biome.rs");
	const output = join(cwd, "profiled");
	const binary = process.platform === "win32" ? "biome.exe" : "biome";

	fs.mkdirSync(scripts);
	fs.mkdirSync(dirname(manifest), { recursive: true });
	fs.mkdirSync(dirname(source), { recursive: true });

	for (const file of [
		"build-profiled.mjs",
		"pgo_rustc.rs",
		"../rust-toolchain.toml",
	]) {
		fs.copyFileSync(new URL(file, import.meta.url), join(scripts, file));
	}

	fs.writeFileSync(manifest, JSON.stringify({ version: "1.2.3" }));
	fs.writeFileSync(
		join(cwd, "Cargo.toml"),
		`[package]
name = "biome_cli"
version = "0.0.0"
edition = "2024"
`,
	);
	fs.writeFileSync(
		source,
		`fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("--version") => println!("Version: {}", env!("BIOME_VERSION")),
        Some("check") => (),
        _ => panic!("unexpected command"),
    }
}
`,
	);

	execFileSync("cargo", ["generate-lockfile", "--offline"], { cwd });
	const trainer = join(cwd, "train.cjs");
	fs.writeFileSync(
		trainer,
		'require("node:child_process").execFileSync(process.argv[2], ["check"]);',
	);

	execFileSync(
		process.execPath,
		["scripts/build-profiled.mjs", output, process.execPath, trainer],
		{
			cwd,
			stdio: "inherit",
		},
	);

	const version = execFileSync(join(output, binary), ["--version"], {
		encoding: "utf8",
	});

	assert.equal(version.trim(), "Version: 1.2.3");
	assert.ok(fs.statSync(join(output, "merged.profdata")).size > 0);
});
