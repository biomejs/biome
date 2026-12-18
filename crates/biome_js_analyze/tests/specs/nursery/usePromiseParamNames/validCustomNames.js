/* should not generate diagnostics */
new Promise((yes, no) => {});
new Promise((ok, fail) => {});
new Promise((_yes, _no) => {});
new Promise((yes) => {});
