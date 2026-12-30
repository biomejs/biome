// Invalid cases - should trigger the rule

<a href="javascript:void(0)">Link</a>;

<a href="javascript:alert('XSS')">Link</a>;

<a href="javascript:void(0);">Link</a>;

<a href=" javascript:void(0)">Link</a>;

<a href="JAVASCRIPT:void(0)">Link</a>;

React.createElement('a', { href: 'javascript:void(0)' });

React.createElement('a', { href: 'javascript:alert("XSS")' });

const variableProps = { href: 'javascript:alert(document.cookie)' };
React.createElement('a', variableProps);

let letProps = { href: 'javascript:void(0)' };
React.createElement('a', letProps);

var varProps = { href: 'javascript:void(0)' };
React.createElement('a', varProps);

const firstProps = { href: 'https://example.com' }, secondProps = { href: 'javascript:void(0)' };
React.createElement('a', secondProps);

const shadowedProps = { href: 'https://example.com' };
{
  const shadowedProps = { href: 'javascript:void(0)' };
  React.createElement('a', shadowedProps);
}

const safeProps = { href: '/safe' };
const spreadBeforeProps = {
  ...safeProps,
  href: 'javascript:void(0)',
};
React.createElement('a', spreadBeforeProps);

const duplicateUnsafeProps = {
  href: '/safe',
  href: 'javascript:void(0)',
};
React.createElement('a', duplicateUnsafeProps);

const spreadThenUnsafeProps = {
  href: '/safe',
  ...safeProps,
  href: 'javascript:void(0)',
};
React.createElement('a', spreadThenUnsafeProps);

const duplicateJavascriptProps = {
  href: 'javascript:void(0)',
  href: 'javascript:alert(1)',
};
React.createElement('a', duplicateJavascriptProps);
