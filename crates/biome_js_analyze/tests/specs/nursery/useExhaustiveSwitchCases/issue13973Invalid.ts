/* should generate diagnostics */

export function label(value: 'a"b' | "c\"d" | "ok") {
	switch (value) {
		case "ok":
			return 1;
	}
}
