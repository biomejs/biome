/* should not generate diagnostics */
new Promise(function (resolve, reject) {});
new Promise(function (resolve, _reject) {});
new Promise(function (_resolve, reject) {});
new Promise(function (_resolve, _reject) {});
new Promise(function (resolve) {});
new Promise(function (_resolve) {});
new Promise(resolve => {});
new Promise((resolve, reject) => {});
new Promise(() => {});
new Promise();
new Promise(executor);
new Promise((...args) => {});
new Promise(({ resolve }, [reject]) => {});
new Promise((resolve, ...rest) => {});
new NonPromise((yes, no) => {});
new globalThis.Promise((yes, no) => {});
Promise((yes, no) => {});

function shadowed(Promise) {
	new Promise((yes, no) => {});
}
new Promise(function (resolve, reject, extra) {}, function (other) {});
new Promise((resolve, { message }, extra) => {});
