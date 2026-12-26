// should generate diagnostics
function Button<T = string>() {
    return <button />;
}
const first = <Button<string>></Button>;
const second = <Button<string> />;

function App() {
    type Button = <T = number>() => any;
    return <Button<string> />;
}

declare const Component: {
    <T, U = string>(): any;
    new<T = number, U = boolean>(): any;
};
const mixed = <Component<number, string> />;
