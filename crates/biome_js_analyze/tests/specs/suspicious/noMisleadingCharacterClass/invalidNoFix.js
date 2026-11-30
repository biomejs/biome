/* should generate diagnostics */

// Lone quantifier brackets and braces
/[👍]{$/;
/[👍]{/;
/[👍]}/;
/[👍]]/;
/[👍]a{,5}/;
/[\uD83D\uDC4D]{/;
/{[👍]/g;

// Escapes that Unicode mode doesn't allow
/[👍]\a/;
/[👍]\-/;
/[👍]\k/;
/[👍]\c1/;
/[👍]\1/;
/[👍]\00/;
/[👍\a]/;
/[👍\1]/;
/[👍\B]/;
/[👍]\u{110000}/;

// Quantified lookaheads
/[👍](?=a)*/;
/(?=[👍])+/;

// Character class escapes used as range endpoints
/[👍\d-z]/;
/[👍a-\d]/;
/[👍]|[\w-.]/;

// Ranges whose endpoints are out of order once surrogate pairs are combined
/[👍-\uFFFF]/;
/[\uD83D\uDC4D-\uFFFF]/;
/[👍]|[\u{1F44D}-~]/;

// Syntax whose validity in Unicode mode isn't checked
/[👍]\p{L}/;
/[👍]\p{Unknown}/;
/(?<é>[👍])/;
