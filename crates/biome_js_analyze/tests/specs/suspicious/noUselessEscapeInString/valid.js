/* should not generate diagnostics */
var s = {
    '\0\'': "\n\"",
    "abc\u42efg": tagged` test ${1} \a`,
    key: `\``,
    escapeTemplateLiteralInterpolation1: `\${`,
    escapeTemplateLiteralInterpolation2: `\${}`,
    escapeTemplateLiteralInterpolation3: `$\{`,
    escapeTemplateLiteralInterpolation4: `$\{}`,
    // `<\/` prevents an end tag such as `</script>` in inline scripts
    closingScriptTag1: "<\/script>",
    closingScriptTag2: '<\/script>',
    closingScriptTag3: `<\/script>`
};
