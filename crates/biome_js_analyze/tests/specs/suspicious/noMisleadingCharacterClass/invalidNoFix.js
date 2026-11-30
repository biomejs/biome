// Patterns that are invalid with the u flag should not be fixed
const vote = /[👍]{$/;
const escapedVote = /[\uD83D\uDC4D]{$/;
const identityEscape = /[👍]\a/;
const surrogateRange = /[\uD83D\uDE00-\uDE01]/;
