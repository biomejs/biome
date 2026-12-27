/* should not generate diagnostics */
import process from "node:process";

function importedProcess(bar) {
	const result = 1;
	if (!bar) {
		process.exit(1);
	}
	console.log(result);
}
