/* should not generate diagnostics */
// https://github.com/biomejs/biome/issues/13738
var s = {
    closingTag: "<\/script>",
    closingTagUppercase: '<\/SCRIPT>',
    closingTagInTemplate: `<\/script>`,
    closingTagInTemplateWithSubstitution: `${0}<\/script>`,
    "<\/script>": 0,
};
