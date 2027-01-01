<template>
	<!-- should generate diagnostics -->
	<label for="js_id"></label>
	<label for="js_id"><input /></label>
	<label for="js_id"><textarea></textarea></label>
	<label></label>
	<label>A label</label>
	<div><label></label><input /></div>
	<div><label>A label</label><input /></div>
	<!-- A hidden slot gives the label no text -->
	<label for="js_id"><slot aria-hidden="true" /></label>
	<label for="js_id"><span aria-hidden="true"><slot /></span></label>
</template>
