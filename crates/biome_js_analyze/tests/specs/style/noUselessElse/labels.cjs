function labeled(flag, fn) {
    if (flag) {
        return fn;
    } else {
        outer: inner: function fn() {}
        return fn;
    }
}

function ordinary(flag) {
    if (flag) {
        return 0;
    } else {
        var result = 1;
        return result;
    }
}
