// should generate diagnostics

import { useState } from "react";

export function useAssign(values: unknown[]) {
    let value: unknown;
    (<number>value) = values.length;
    return value;
}

export function useCounter(enabled: boolean) {
    if (enabled) {
        useState(0);
    }
}
