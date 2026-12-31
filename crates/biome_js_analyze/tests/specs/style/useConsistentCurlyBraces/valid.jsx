/* should not generate diagnostics */

<>
<Foo>Hello world</Foo>

<Foo foo="bar" />

<Foo foo="bar">Baz</Foo>

<Foo foo={5} />

let baz = 4;
<Foo foo={baz} />
<Foo>Baz is {baz}</Foo>
<Foo>{baz} is Baz</Foo>

<Foo foo={<Bar />} />

<Foo><Bar /></Foo>

<Foo>{/*comment*/}Hello world{/*comment*/}</Foo>

<Foo>{' '}</Foo>

<Foo>{'  '}</Foo>

<Foo>Invalid closing tag {'}'}</Foo>

<Foo>{'Invalid closing tag }'}</Foo>

<Foo>Invalid opening tag {'{'}</Foo>

<Foo>{'Invalid opening tag {'}</Foo>

<Foo>{'start {{'}</Foo>

<Foo>{'}} end'}</Foo>

<Foo>{'<script>'}</Foo>

<Foo>{'a < b'}</Foo>

<Foo>{'&amp;'}</Foo>

<Foo>{'Tom & Jerry'}</Foo>

<Foo>Jupiter {">"} Venus</Foo>

<Foo>Jupiter {'>'} Venus</Foo>

<Foo>{'Jupiter > Venus'}</Foo>

<Foo>{'Invalid double quotes " '}</Foo>

<Foo>{'Invalid single quote \' '}</Foo>

<Foo>{"Invalid single quote ' "}</Foo>

<Foo>{"Invalid double quotes \" "}</Foo>

<Foo foo={"Hello\nworld"}>{"Hello\nworld"}</Foo>

<Foo foo={'\u00a0'}>{'Hello \u00b7 world'}</Foo>

<Foo foo={"C:\\Users"}>{"C:\\Users"}</Foo>

<Foo foo={"Hello \"world\""} />

<Foo foo={'It\'s'} />

<Foo foo={"Hello \
world"}>{"Hello \
world"}</Foo>
</>
