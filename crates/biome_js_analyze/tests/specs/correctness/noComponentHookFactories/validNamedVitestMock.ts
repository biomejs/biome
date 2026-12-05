/* should not generate diagnostics */
import { vi } from "vitest";

export const mocks = vi.hoisted(() => ({
    client: vi.fn(function S3Client(config: unknown) {
        return { config };
    }),
}));
