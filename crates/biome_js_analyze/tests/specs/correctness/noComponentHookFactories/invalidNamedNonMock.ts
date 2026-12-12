/* should generate diagnostics */
import { vi } from "vitest";

function componentFactory() {
    register(function EmptyComponent() {
        return null;
    });
    register(function useLocalHook() {
        return useState(0);
    });
    return function ReturnedComponent() {
        return null;
    };
}

vi.hoisted(() => {
    return register(function EmptyComponent() {
        return null;
    });
});
