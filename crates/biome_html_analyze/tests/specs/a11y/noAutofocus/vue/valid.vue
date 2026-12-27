<!-- should not generate diagnostics -->
<template>
<input />
<textarea>content</textarea>
<button>Submit</button>

<!-- autofocus inside dialog is valid -->
<dialog><input autofocus /></dialog>
<dialog><textarea autofocus>content</textarea></dialog>

<!-- autofocus inside element with popover is valid -->
<div popover><input autofocus /></div>
<div v-bind:popover="popoverValue"><input autofocus /></div>
<div :popover="popoverValue"><input autofocus /></div>
<div popover><input v-bind:autofocus="autofocusValue" /></div>
<div popover><input :autofocus="autofocusValue" /></div>
<div popover="auto"><button autofocus>Submit</button></div>

<dialog autofocus>content</dialog>
<div popover autofocus>content</div>

<!-- nested cases -->
<dialog>
    <div>
        <input autofocus />
    </div>
</dialog>
<div popover>
    <div>
        <input autofocus />
    </div>
</div>
</template>
