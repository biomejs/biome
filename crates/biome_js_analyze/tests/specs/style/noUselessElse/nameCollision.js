/* should generate diagnostics */

// The fix is withheld: the `else` block redeclares a name of the enclosing scope.
function sameScope(a) {
    const v = 1;
    if (a) {
        return v;
    } else {
        const v = 2;
        return v;
    }
}

// The fix is withheld: the enclosing scope reads an outer variable
// that the moved declaration would shadow.
const outer = 1;
function shadowsOuter(a) {
    if (a) {
        return outer;
    } else {
        const outer = 2;
        return outer;
    }
}

// The fix is withheld: the enclosing scope reads a global
// that the moved declaration would shadow.
function shadowsGlobal(a) {
    if (a) {
        return globalValue;
    } else {
        const globalValue = 2;
        return globalValue;
    }
}

// The fix is withheld: a parameter cannot be redeclared in the function body.
function redeclaresParameter(a, v) {
    if (a) {
        return 0;
    } else {
        const v = 2;
        return v;
    }
}

// The fix is withheld: the `catch` binding cannot be redeclared in the `catch` block.
function redeclaresCatchBinding(a) {
    try {
        a();
    } catch (error) {
        if (a) {
            return 0;
        } else {
            const error = 2;
            return error;
        }
    }
}

// The fix is withheld: the `var` in the nested block is hoisted through the enclosing block.
function collidesWithHoistedVar(a) {
    {
        if (a) {
            return 0;
        } else {
            let v = 2;
            a(v);
        }
        {
            var v;
        }
    }
}

// The fix is withheld: the moved class would redeclare a name of the enclosing scope.
function redeclaresWithClass(a) {
    const C = 1;
    if (a) {
        return C;
    } else {
        class C {}
        return C;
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
        const unique = 2;
        return unique;
    }
}

// The fix is applied: the outer `unused` is not referenced in the function.
const unused = 1;
function outerNotReferenced(a) {
    if (a) {
        return 0;
    } else {
        const unused = 2;
        return unused;
    }
}
