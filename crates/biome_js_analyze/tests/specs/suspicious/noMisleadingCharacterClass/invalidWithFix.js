/* should generate diagnostics */

// Ranges next to surrogate pairs
/[a-z👍]/;
/[👍a-z]/;
/[^a-z👍-]/;
/[-a👍]/;
/[a-z-9👍]/;
/[👍+--]/;
/[\x00-\x1F\cA-\cZ\t-\r👍]/;

// Character class escapes outside of a range
/[\d👍]/;
/[\da-z👍]/;
/[a-z\w👍-]/;

// Escaped code points
/[\u{1F44D}]/;
/[a-z\uD83D\uDC4D]/;
/[\uD83D\uDC4D]\uD83D\uDC4D/;

// Syntax that is also valid in Unicode mode
/[👍]{2}/;
/[👍]{2,}/;
/[👍]{2,5}/;
/[👍]\{/;
/[👍{}\]\-]/;
/(?:[👍])*/;
/(?=[👍])/;
/([👍])\1/;
/(?<thumb>[👍])\k<thumb>/;
/(?<a>[👍])\k<\u0061>/;
