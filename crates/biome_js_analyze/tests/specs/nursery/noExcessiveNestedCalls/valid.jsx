/* should not generate diagnostics */
nativeDiffButtons.parentElement.after(
	tooltipped(
		{},
		<a className={cx('btn', isHidingWhitespace() && 'color-fg-subtle')} />,
	),
);
nativeDiffButtons.parentElement.after(
	tooltipped(
		{},
		<>{cx('btn', isHidingWhitespace() && 'color-fg-subtle')}</>,
	),
);
foo(bar(<div>{baz(qux())}</div>));
