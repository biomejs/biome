import { first } from "first";

export function matches(value) {
	return /example/.test(value);
}

export const result = matches(first);

import { later } from "later";

export const second = matches(later);
