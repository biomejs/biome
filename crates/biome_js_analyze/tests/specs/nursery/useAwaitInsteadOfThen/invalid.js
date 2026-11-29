/* should generate diagnostics */
function foo() { hey.then(x => {}) }
function chained() { hey.then(function() { }).then() }
function chainedCatch() { hey.then(function() { }).then(x).catch() }
async function asyncChained() { hey.then(function() { }).then(function() { }) }
function catchCall() { hey.catch(x => {}) }
function finallyCall() { hey.finally(x => {}) }

// Inside `await` or `yield`.
async function awaited() { await thing().then() }
async function awaitedCatch() { await thing().catch() }
async function awaitedFinally() { await thing().finally() }
function * yielded() { yield thing().then() }

// Inside a constructor.
class Foo {
  constructor () {
    doSomething.then(abc);
  }
}

// Other function-like scopes.
const arrow = () => promise.then(callback);
const object = {
  method() { return promise.then(callback) },
  get value() { return promise.then(callback) },
};
class Bar {
  field = promise.then(callback);
  static { promise.then(callback) }
  get value() { return promise.then(callback) }
}

// Other ways of accessing the method.
function optional() { promise?.then(callback) }
function parenthesized() { (promise.then)(callback) }
function stringMember() { promise["then"](callback) }

// A chain that only looks like Cypress.
function notCypress() { cy.foo.then(callback) }
function notCypressCall() { cypress.get().then(callback) }

// Computed keys inside a function.
function keysInFunction() {
  return { [promise.then(callback)]() {} };
}
