/* should generate diagnostics */
"something".match(new RegExp("thing"));
"something".match(new RegExp("thing", "i"));

const pattern = "thing";
"something".match(new RegExp(pattern));

const alias = new RegExp(pattern);
const regex = alias;
"something".match(regex);
"something".match(new RegExp(regex));
