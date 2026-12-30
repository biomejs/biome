/* should generate diagnostics */
const ArrowComponent = (props) => {
    return <div>{props.name}</div>;
};

const ExpressionComponent = function (props) {
    return <div>{props.name}</div>;
};

const ConciseBodyComponent = (props) => <div>{props.name}</div>;

const MemoComponent = memo((props) => {
    return <div>{props.name}</div>;
});

const MemoWithComparatorComponent = memo((props) => {
    return <div>{props.name}</div>;
}, areEqual);

AssignedComponent = (props) => {
    return <div>{props.name}</div>;
};

const ParenthesizedBodyComponent = (props) => (
    <div>{props.name}</div>
);

const LeadingCommentBodyComponent = (props) => (
    // Shown on the home page
    <div>{props.name}</div>
);

const ParenthesisCommentBodyComponent = (props) => ( // Shown on the home page
    <div>{props.name}</div>
);

const NextLineBodyComponent = (props) =>
    <div>{props.name}</div>;

const NextLineCommentBodyComponent = (props) =>
    // Shown on the home page
    <div>{props.name}</div>;

const TrailingCommentBodyComponent = (props) => (
    <div>{props.name}</div>
) // Shown on the home page
