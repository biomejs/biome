// should not generate diagnostics
<div className="data-selected:flex data-[state=open]:flex data-[a_b]:flex" />;
<div className="aria-[checked]:flex aria-[checked=false]:flex aria-checked:flex" />;
<div className="supports-[display:grid]:grid supports-gap:grid" />;
<div className="bg-red-500/50 bg-red-500/[12.3%] bg-red-500/(--opacity)" />;
<div className="shadow-lg/100 text-lg/[1.5] group/sidebar" />;
<div className="bg-[length:10px] text-[length:var(--size)] shadow-(color:--brand)" />;
<div className={`data-[open]${suffix}`} />;
<div className={`bg-red-500/[50%]${suffix}`} />;
