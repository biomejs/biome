<template>
	<Foo @="handlers" #="props" />
	<Foo   @.once="handlers"   />
	<Foo @="{   click: onClick,   keyup: onKeyup }" />
	<Foo #="{   item,   index }" />
</template>
