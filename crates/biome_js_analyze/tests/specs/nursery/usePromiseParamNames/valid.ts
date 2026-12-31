/* should not generate diagnostics */
new Promise<void>(function (this: unknown, resolve, reject) {});
new Promise<number>((resolve: (value: number) => void, reject: (reason?: unknown) => void) => {});
