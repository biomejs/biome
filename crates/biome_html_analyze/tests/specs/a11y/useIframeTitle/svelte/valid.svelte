<!-- should not generate diagnostics -->
<iframe title="This is a unique title"></iframe>
<iframe title={titleValue}></iframe>
<iframe {title}></iframe>
<Iframe />

<!-- A spread attribute can provide the attribute -->
<iframe {...rest}></iframe>
<iframe title="" {...rest}></iframe>
