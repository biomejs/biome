/* should not generate diagnostics */
async function hi() { await thing() }

// Cypress commands aren't promises.
function cypress() { cy.get(".myClass").then(go) }
function cypressChain() { cy.get("button").click().then() }
function cypressParenthesized() { (cy.get("button")).then() }

// Outside of any function.
something().then(async () => await somethingElse());
promise.catch(handleError);
promise.finally(cleanup);
{ promise.then(callback) }

a = async () => (await something());
a = async () => {
  try { await something() } catch (error) { somethingElse() }
};

function foo() { hey.somethingElse(x => {}) }
const isThenable = (obj) => {
  return obj && typeof obj.then === 'function';
};
function isThenableTwo(obj) {
  return obj && typeof obj.then === 'function';
}

// Not a direct call of the method.
function call() { promise.then.call(promise, callback) }
function computed() { promise[then](callback) }

// Computed keys run outside of the member they belong to.
const keys = {
  [promise.then(callback)]() {},
  get [promise.then(callback)]() {},
  set [promise.then(callback)](value) {},
};
class Keys {
  [promise.then(callback)]() {}
  [promise.catch(callback)] = 1;
}
