/* should generate diagnostics */
function FunctionDeclarationComponent(props) {
    return <div>{props.name}</div>;
}

const ArrowComponent = (props) => {
    return <div>{props.name}</div>;
};

const ConciseBodyComponent = (props) => <div>{props.name}</div>;

const LeadingCommentBodyComponent = (props) => (
    // Shown on the home page
    <div>{props.name}</div>
);

const NextLineBodyComponent = (props) =>
    <div>{props.name}</div>;

const TrailingCommentBodyComponent = (props) => (
    <div>{props.name}</div>
) // Shown on the home page
