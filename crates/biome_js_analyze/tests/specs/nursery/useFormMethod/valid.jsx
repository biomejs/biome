/* should not generate diagnostics */
<>
    <form method="get"></form>
    <form method="POST" />
    <form method={'Dialog'} />
    <form method={'p\u006fst'} />
    <form method="p&#111;st" />
    <form method={'\01'} />
    <form method={method} />
    <form method={chooseMethod`key`} />
    <form method={save ? "post" : "get"} />
    <form {...props} />
    <form method="put" {...props} />
    <Form />
    <UI.form method="patch" />
    <div method="put" />
</>;

function Search(undefined = "get") {
    return <form method={undefined} />;
}
