// should not generate diagnostics
export const matchAllPaths = (url: URL) => url.pathname.match(/a/g);

export function matchCustomPath(url: { pathname: { match(pattern: RegExp): number } }) {
	return url.pathname.match(/a/);
}
