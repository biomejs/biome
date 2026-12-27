<!-- should not generate diagnostics -->
<a href="#id">ok</a>
<a href="https://example.com">ok</a>
<a href={somewhere}>ok</a>
<Link href={somewhere}>ok</Link>
<Link href="https://example.com">ok</Link>
<Link href="#">ok</Link>
<a {href}>test</a>

<!-- A spread attribute can provide the attribute -->
<a {...rest}>Docs</a>
