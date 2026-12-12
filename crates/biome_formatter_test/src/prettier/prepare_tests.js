const { promises: fs } = require('fs');
const path = require('path');
const prettier = require("prettier");

if (process.argv.length < 3) {
	console.error('Usage: node %s <prettier root>', path.basename(process.argv[1]));
	process.exit(2);
}

const defaultConfig = {
	trailingComma: 'all',
	tabWidth: 2,
	printWidth: 80,
	singleQuote: false,
	jsxSingleQuote: false,
	useTabs: false,
	embeddedLanguageFormatting: 'off'
};

const CURSOR_PLACEHOLDER = '<|>';

const PRETTIER_ROOT = path.resolve(process.argv[2], 'tests/format');

async function extractPrettierTests(type, config) {
	const root = path.resolve(PRETTIER_ROOT, type);
	console.log('Extracting tests from %s ...', root);
	await traverseDir(root, config);
}

// Prettier writes snapshots of tests with range options with a fixed-width
// gutter before every line (`    : ` before options and output lines). The
// gutter is stripped so the sections parse like unprefixed snapshots.
function stripSnapshotGutter(content) {
	const header = content.match(/^( *): =+options=+$/m);
	if (!header) {
		return content;
	}
	const width = header[1].length + 2;
	return content
		.split('\n')
		.map((line) => line.slice(width))
		.join('\n');
}

// Prettier's test inputs mark the cursor and the range to format with
// placeholders, which its test runner removes before formatting. The offsets
// they mark are read from the snapshot's options instead.
function stripPlaceholders(text) {
	return text
		.replace(CURSOR_PLACEHOLDER, '')
		.replace('<<<PRETTIER_RANGE_START>>>', '')
		.replace('<<<PRETTIER_RANGE_END>>>', '');
}

// Marks the cursor in the output the way Prettier's snapshots do.
function insertCursor(text, cursorOffset) {
	return cursorOffset >= 0
		? text.slice(0, cursorOffset) + CURSOR_PLACEHOLDER + text.slice(cursorOffset)
		: text;
}

// Recursively traverse the test directory to search for snapshots files
async function traverseDir(dir, input_config) {
	const config = {
		...input_config,
		...defaultConfig
	};

	for (const entry of await fs.readdir(dir, { withFileTypes: true })) {
		if (entry.isDirectory()) {
			await traverseDir(path.resolve(dir, entry.name), config);
			continue;
		}

		if (entry.isFile()) {
			const file = entry.name;

			// Ignore spec files
			if (file.startsWith('format.test')) {
				continue;
			}

			// Compute a relative path from the Prettier root directory
			// to this file, then an absolute path using the biome_js_formatter
			// specs directory as a root instead
			const filePath = path.resolve(dir, file);
			const relPath = path.relative(PRETTIER_ROOT, filePath);
			const outPath = path.resolve(process.cwd(), relPath);
			const snapshotPath = path.resolve(
				dir,
				'__snapshots__',
				'format.test.js.snap'
			);
			const snapFile = path.basename(file) + '.prettier-snap';
			const snapOriginalFile = path.basename(file) + '.prettier-snap-original';

			const snapshot = require(snapshotPath);

			const key = `${file} format 1`;

			if (key in snapshot) {
				let snapshotContent = stripSnapshotGutter(String(snapshot[key]));
				// Extract the expected output from the snapshot text
				const INPUT =
					"=====================================input======================================";
				const OUTPUT =
					'=====================================output=====================================';
				const OPTIONS =
					"====================================options=====================================";
				const FOOTER =
					'================================================================================';

				const optionsStart = snapshotContent.match(new RegExp(OPTIONS + '\\n'));
				const optionsEnd = snapshotContent.match(new RegExp('\\n' + INPUT));
				const outputStart = snapshotContent.match(new RegExp(OUTPUT + '\\n'));
				const outputEnd = snapshotContent.match(new RegExp('\\n' + FOOTER));

				if (!optionsStart || !optionsEnd || !outputStart || !outputEnd) {
					continue;
				}

				// Copy the snapshot input file, ensuring the
				// parent directory exists
				const outDir = path.resolve(outPath, '..');
				await fs.mkdir(outDir, { recursive: true });
				await fs.copyFile(filePath, outPath);

				const optionsStartOffset = optionsStart.index + optionsStart[0].length;
				const optionsEndOffset = optionsEnd.index;
				const optionsContent = snapshotContent.substring(optionsStartOffset, optionsEndOffset);

				// if range options are not defined, use default value
				// https://prettier.io/docs/en/options#range
				const rangeOptions = {
					rangeStart: Number(optionsContent.match(new RegExp(/rangeStart: (\d+)/))?.[1] ?? 0),
					rangeEnd: Number(optionsContent.match(new RegExp(/rangeEnd: (\d+)/))?.[1] ?? Infinity)
				};
				const cursorOffset = Number(optionsContent.match(/cursorOffset: (\d+)/)?.[1] ?? -1);

				const outputStartOffset = outputStart.index + outputStart[0].length;
				const outputEndOffset = outputEnd.index;
				snapshotContent = snapshotContent.substring(outputStartOffset, outputEndOffset);

				let originalSnapshot = snapshotContent;
				try {
					// Prettier's snapshot was printed with Prettier's test
					// options, which differ from Biome's defaults, so the input
					// is formatted again with the harness options. The input is
					// formatted rather than the snapshot output because the range
					// offsets point into the input, and because embedded code
					// that Prettier's tests formatted stays formatted with
					// `embeddedLanguageFormatting: off`.
					const input = stripPlaceholders(await fs.readFile(filePath, 'utf8'));
					const updatedOptions = { ...rangeOptions, cursorOffset, ...config, filepath: filePath };
					const result = await prettier.formatWithCursor(input, updatedOptions);
					snapshotContent = insertCursor(result.formatted, cursorOffset === -1 ? -1 : result.cursorOffset);
				} catch (error) {
					console.error(`Prettier format error in ${filePath}: ${error}`);
				}

				if (originalSnapshot !== snapshotContent) {
					// Prettier's own snapshot differs from the expected output
					await fs.writeFile(path.resolve(outDir, snapOriginalFile), originalSnapshot);
				}

				// Write the expected output to an additional prettier-snap
				// file in the specs directory
				await fs.writeFile(path.resolve(outDir, snapFile), snapshotContent);
			} else {
				// Load content from the current file
				const content = await fs.readFile(filePath, { encoding: 'utf8' });

				try {
					// Try to format input with prettier
					const prettierOutput = await prettier.format(content, { ...config, filepath: filePath });

					const outDir = path.resolve(outPath, '..');
					await fs.mkdir(outDir, { recursive: true });
					await fs.copyFile(filePath, outPath);

					// Write the expected output to an additional prettier-snap
					// file in the specs directory
					await fs.writeFile(path.resolve(outDir, snapFile), prettierOutput);
				} catch (error) {
					console.error(`Prettier format error in ${filePath}: ${error}`);
				}
			}
		}
	}
}

module.exports = { extractPrettierTests };
