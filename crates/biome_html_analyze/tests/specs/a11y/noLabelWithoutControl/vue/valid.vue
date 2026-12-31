<template>
	<!-- should not generate diagnostics -->
	<!-- Always valid -->
	<div></div>
	<CustomElement />
	<input type="hidden" />

	<!-- For element -->
	<label for="js_id"><span><span><span>A label</span></span></span></label>
	<label for="js_id" aria-label="A label"></label>
	<label for="js_id" aria-labelledby="A label"></label>

	<!-- Nesting valid -->
	<label>A label<input /></label>
	<label>A label<textarea></textarea></label>
	<label><img alt="A label" /><input /></label>
	<label><img aria-label="A label" /><input /></label>
	<label><span>A label<input /></span></label>
	<label><span>{{ stringVariable }}<input /></span></label>
	<label><span><span>A label<input /></span></span></label>
	<label><span><span><span>A label<input /></span></span></span></label>
	<label><span><span><span><span>A label</span><input /></span></span></span></label>
	<label><span><span><span><span aria-label="A label"></span><input /></span></span></span></label>
	<label><span><span><span><input aria-label="A label" /></span></span></span></label>

	<!-- Other controls -->
	<label>foo<meter></meter></label>
	<label>foo<output></output></label>
	<label>foo<progress></progress></label>
	<label>foo<textarea></textarea></label>

	<label for="btn_id"><button id="btn_id">Button</button></label>
	<label>A label<button></button></label>

	<button type="button" id="burger">Menu</button>
	<label for="burger">Menu</label>

	<label :for="inputId">Name</label>
	<input :id="inputId">

	<!-- A slot renders the content that the parent passes -->
	<label for="js_id"><slot /></label>
	<label for="js_id"><span><slot /></span></label>
	<label><slot /><input /></label>
</template>
