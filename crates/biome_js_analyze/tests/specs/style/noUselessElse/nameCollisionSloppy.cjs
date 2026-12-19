/* should generate diagnostics */

// The fix is withheld: in sloppy mode, the function is also hoisted out of the `else` block,
// and moving it out of the block changes how it is hoisted.
function hoistedFunction(a) {
    if (a) {
        return 0;
    } else {
        function g() {}
        return g;
    }
}

// The fix is withheld: the moved function would redeclare a name of the enclosing scope.
function redeclaresWithFunction(a) {
    const g = 1;
    if (a) {
        return g;
    } else {
        function g() {}
        return g;
    }
}

// The fix is applied: no other code in the function uses `unique`.
function noCollision(a) {
    if (a) {
        return 0;
    } else {
        let unique = 2;
        return unique;
    }
}
