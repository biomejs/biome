import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { ProjectKey } from "../../backend-jsonrpc/dist";
import { Biome, Distribution } from "../dist";

describe("Biome WebAssembly applyConfiguration", () => {
	let biome: Biome;
	let projectKey: ProjectKey;
	beforeEach(async () => {
		biome = await Biome.create({
			distribution: Distribution.NODE,
		});
		projectKey = biome.openProject("/").projectKey;
	});

	afterEach(() => {
		biome.shutdown();
	});

	function format() {
		return biome.formatContent(projectKey, "a('b')", {
			filePath: "/example.js",
		}).content;
	}

	it("should not throw when an error doesn't prevent the configuration from applying", () => {
		// The project doesn't have an ignore file, which is an error that keeps
		// the configuration.
		biome.applyConfiguration(projectKey, {
			vcs: { enabled: true, clientKind: "git", useIgnoreFile: true },
			javascript: { formatter: { quoteStyle: "single" } },
		});

		expect(format()).toEqual("a('b');\n");
	});

	it("should throw and keep the previous configuration when the new one is rejected", () => {
		biome.applyConfiguration(projectKey, {
			javascript: { formatter: { quoteStyle: "single" } },
		});

		expect(() =>
			biome.applyConfiguration(projectKey, {
				tailwind: { stylesheet: "./missing.css" },
				javascript: { formatter: { quoteStyle: "double" } },
			}),
		).toThrow(
			expect.objectContaining({
				stackTrace: expect.stringContaining("missing.css"),
			}),
		);
		expect(format()).toEqual("a('b');\n");
	});
});
