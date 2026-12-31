<!-- should not generate diagnostics -->

<!-- Heading with content -->
<h1>heading</h1>
<h2>Sub heading</h2>

<!-- Heading with accessible name -->
<h1 aria-label="Screen reader content"></h1>

<!-- Heading with nested visible content -->
<h1><span>visible</span></h1>

<!-- PascalCase: custom components, should NOT trigger the rule -->
<H1></H1>
<MyHeading></MyHeading>

<!-- A slot renders the content that the parent passes -->
<h1><slot /></h1>
<h2><slot name="title"></slot></h2>

<!-- A slot nested in an element still renders the parent's content -->
<h3><span><slot /></span></h3>
