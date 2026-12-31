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
