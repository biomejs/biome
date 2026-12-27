/* should generate diagnostics */
new Promise(function (reject, resolve) {});
new Promise(function (resolve, rej) {});
new Promise((yes) => {});
new Promise(yes => {});
new Promise((yes, no) => {});
new Promise((_, reject) => {});
new Promise((resolve, _) => {});
new Promise((__resolve, reject) => {});
new Promise(((ok) => {}));
(new (Promise)(function (done) {}));
