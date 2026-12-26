a; /* leads b */ b;
c; /* first */ /* second */ d;
foo(); /** @type {X} */ (y).z();
e; /* e */ // e
; /* after empty statement */
f; // first
;// second
;// third
function g() {
} // first
; // second
h
;/* leads i */ i();
j; /* j */ ;
k;
function l() {
  a; /* a */ ;
  b;
}
m; /* m */ ; /* leads n */ n;
function o() { a;
// own line
; // end of line
}
p
/* leads q */ ;q()
r;
/* first */ /* second */ ;
s()
t

/* leads u */ ;u()
v
/* stays */ ;
