/* should not generate diagnostics */

// https://github.com/biomejs/biome/issues/13644
import { vi } from "vitest";

const mocks = vi.hoisted(() => ({
	client: vi.fn(function S3Client(config: unknown) {
		return { config };
	}),
}));

export function createFactory() {
	return function CustomBuilder() {
		return { built: true };
	};
}

export { mocks };
