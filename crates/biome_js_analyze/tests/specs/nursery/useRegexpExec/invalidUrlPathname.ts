// should generate diagnostics
const pathPattern = /path/;

export const matchPath = (url: URL) => url.pathname.match(pathPattern);
export const matchNewUrl = () =>
	new URL("https://example.com/path").pathname.match(pathPattern);
