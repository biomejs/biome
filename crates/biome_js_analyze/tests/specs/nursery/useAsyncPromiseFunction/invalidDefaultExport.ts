/* should generate diagnostics */

export default function load() {
	return Promise.resolve(1);
}

export class Named {
	load() {
		return Promise.resolve(1);
	}
}
