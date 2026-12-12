<!-- should not generate diagnostics -->
<template>
    <Form />
    <form :method="method" />
    <form :method="'patch'" />
    <form v-bind:method="'put'" />
    <form :method="false" />
    <form v-bind="attrs" />
    <form method="bad" :[name]="value" />
</template>
