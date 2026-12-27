function g(a) {
    const v = 1;
    if (a) {
        return v;
    } else {
        const v = 2;
        return v;
    }
}

function shadow(flag, value) {
    if (flag) {
        return value;
    } else {
        let { value } = flag;
        return value;
    }
}

function localClass(flag, Item) {
    if (flag) {
        return Item;
    } else {
        class Item {}
        return Item;
    }
}

function localFunction(flag, fn) {
    if (flag) {
        return fn;
    } else {
        function fn() {}
        return fn;
    }
}
