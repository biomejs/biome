/* should not generate diagnostics */
"use strict";

{
 function h() {}
}

function nested() {
 "use strict";
 {
  function h() {}
 }
 return typeof h;
}

class K {
 m() {
  {
   function h() {}
  }
  return typeof h;
 }
}
