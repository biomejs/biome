// SCRIPT
class C { static { await + 1 } }
class D { static { await`x` } }
function f() { await ++x }
function g() { await --x }
async function h() { await + 1 }
