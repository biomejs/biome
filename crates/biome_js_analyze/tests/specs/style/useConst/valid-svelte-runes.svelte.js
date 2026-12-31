/* should not generate diagnostics */
export function counter(initial) {
    let count = $derived(initial * 2);
    return { get count() { return count; } };
}
