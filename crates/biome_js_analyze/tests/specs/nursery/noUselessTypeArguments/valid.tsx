// should not generate diagnostics
function Button<T = string>() {
    return <button />;
}
function App() {
    type Button = <T = number>() => any;
    return <Button<number> />;
}
