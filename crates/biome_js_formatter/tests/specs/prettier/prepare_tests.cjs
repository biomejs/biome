const {extractPrettierTests} = require("../../../../biome_formatter_test/src/prettier/prepare_tests");
const fs = require("fs/promises");

async function main() {
	await extractPrettierTests("js", {
		parser: "babel",
	});
	// These tests check where Prettier moves the cursor, which Biome doesn't track
	await fs.rm("js/cursor", { recursive: true, force: true });

	await extractPrettierTests("jsx", {
		parser: "babel",
	});
	await fs.rm("jsx/cursor", { recursive: true, force: true });

	await extractPrettierTests("typescript", {
		parser: "typescript",
	});
	await fs.rm("typescript/cursor", { recursive: true, force: true });
}

main().catch((err) => {
	console.error(err);
	process.exit(1);
});
