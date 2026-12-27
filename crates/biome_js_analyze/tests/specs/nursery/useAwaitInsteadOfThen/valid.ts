/* should not generate diagnostics */
// Decorators run when the class is defined, outside of the member they belong to.
class Decorated {
  @register(promise.then(callback)) method() {}
  @register(promise.then(callback)) get value() { return 1 }
  @register(promise.then(callback)) field = 1;
  @register(promise.then(callback)) accessor stored = 1;
  @register(promise.then(callback)) static method() {}
}

@register(promise.then(callback))
class DecoratedClass {}

@register(promise.then(callback))
export class ExportedDecoratedClass {}

// Cypress chains with TypeScript type syntax.
function cypressAs() { (cy.get("button") as Cypress.Chainable).then(go) }
function cypressSatisfies() { (cy.get("button") satisfies Cypress.Chainable).then(go) }
function cypressNonNull() { cy.get("button")!.then(go) }
function cypressTypeAssertion() { (<Cypress.Chainable>cy.get("button")).then(go) }
function cypressNested() { ((cy as Cypress.cy).get("button") as Cypress.Chainable).click().then(go) }
