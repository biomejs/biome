/* should generate diagnostics */
// Decorators inside a function.
function decoratedMember() {
  class Decorated {
    @register(promise.then(callback)) method() {}
  }
}
function decoratedClass() {
  @register(promise.then(callback))
  class Decorated {}
}
class Outer {
  method() {
    class Inner {
      @register(promise.then(callback)) method() {}
    }
  }
}

// The decorated member's body is still checked.
class DecoratedBody {
  @register(value) method() { return promise.then(callback) }
}

// Promises with TypeScript type syntax.
function promiseAs() { (promise as Promise<void>).then(callback) }
function promiseSatisfies() { (promise satisfies Promise<void>).then(callback) }
function promiseNonNull() { promise!.then(callback) }
function promiseTypeAssertion() { (<Promise<void>>promise).then(callback) }
function callAs() { (getPromise() as Promise<void>).then(callback) }
function notCypressAs() { (cypress.get() as Promise<void>).then(callback) }
