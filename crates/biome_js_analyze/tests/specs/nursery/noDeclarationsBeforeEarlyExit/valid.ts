/* should not generate diagnostics */
function typeQueryOnly(bar: boolean) {
	const result = getResult();
	if (!bar) {
		return;
	}
	let value: typeof result;
}

function qualifiedTypeQueryOnly(bar: boolean) {
	const result = getResult();
	if (!bar) {
		return;
	}
	let value: typeof result.data.value;
}

function nullishFallback(parts: string[]) {
	const name = parts.pop() ?? "default";
	if (parts.length > 0) {
		throw new Error();
	}
	return name;
}

function HookWithTypeArguments(bar: boolean) {
	const value = useMemo<number>(() => compute(), []);
	if (!bar) {
		return null;
	}
	return value;
}

async function awaitWithTypeAssertion(bar: boolean) {
	const result = (await getResult()) as Result;
	if (!bar) {
		return;
	}
	console.log(result);
}

async function run(signal: AbortSignal) {
	const result = await doSomethingAsynchronous();
	if (signal.aborted) {
		return;
	}
	await doSomethingElse(result);
}

declare const declared: string;
if (!bar) {
	throw new Error();
}
console.log(declared);

function HookWithAssertion(bar: boolean) {
	const value = useMemo(() => 1, []) as number;
	if (!bar) {
		return null;
	}
	return value;
}

function HookWithNonNullAssertion(bar: boolean) {
	const value = useContext(Context)!;
	if (!bar) {
		return null;
	}
	return value;
}

function HookWithSatisfies(bar: boolean) {
	const value = useRef(null) satisfies object;
	if (!bar) {
		return null;
	}
	return value;
}
