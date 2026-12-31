/* should not generate diagnostics */

// Valid cases - should not trigger the rule

<a href="https://example.com">Link</a>;

<a href="/path/to/page">Link</a>;

<a href="#section">Link</a>;

<a href="">Link</a>;

<a href={someVar}>Link</a>;

<a href={`https://example.com/${id}`}>Link</a>;

<button onClick={() => {}}>Button</button>;

React.createElement('a', { href: 'https://example.com' });

React.createElement('a', { href: '/path' });

React.createElement('a', { href: '#section' });

const safeVariableProps = { href: 'https://example.com' };
React.createElement('a', safeVariableProps);

let reassignedProps = { href: 'javascript:void(0)' };
reassignedProps = { href: 'https://example.com' };
React.createElement('a', reassignedProps);

const unsafeProps = { href: 'javascript:void(0)' };
const spreadProps = { ...unsafeProps };
React.createElement('a', spreadProps);

const { href: destructuredHref } = { href: 'javascript:void(0)' };
React.createElement('a', destructuredHref);

React.createElement('a', importedProps);

const templateProps = { href: `javascript:void(0)` };
React.createElement('a', templateProps);

const nonStringProps = { href: 42 };
React.createElement('a', nonStringProps);

const outerProps = { href: 'javascript:void(0)' };
{
  const outerProps = { href: 'https://example.com' };
  React.createElement('a', outerProps);
}

function renderWithProps(parameterProps) {
  return React.createElement('a', parameterProps);
}
