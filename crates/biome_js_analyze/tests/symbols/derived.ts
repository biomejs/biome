import { Base } from "./base";
export class Derived extends Base {}
export { original as exposed } from "./base";
export class Override extends Base { m(): void { return; } }
export { type Box as RenamedBox } from "./base";
