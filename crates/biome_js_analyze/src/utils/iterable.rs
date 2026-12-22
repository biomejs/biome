use crate::utils::indexed_collection::TYPED_ARRAY_CONSTRUCTORS;
use biome_js_semantic::SemanticModel;
use biome_js_syntax::{
    AnyJsExpression, JsCallArgumentList, JsCallArguments, JsCallExpression, JsForOfStatement,
    JsNewExpression, JsParenthesizedExpression, JsSyntaxToken, JsYieldArgument, global_identifier,
    static_value::StaticValue,
};
use biome_rowan::{AstNode, AstSeparatedList, Direction};

/// A construct that accepts an iterable directly.
pub enum IterableConsumer {
    ForOf,
    YieldStar,
    /// `new Map()`, `new Set()`, and similar. Holds the callee.
    Constructor(AnyJsExpression),
    /// `Promise.all()`, `Array.from()`, and similar. Holds the callee.
    Function(AnyJsExpression),
}

impl IterableConsumer {
    /// Checks where a spread array or a `.toArray()` call is used.
    pub(crate) fn from_conversion(child: &AnyJsExpression, model: &SemanticModel) -> Option<Self> {
        let parent = child.syntax().parent()?;
        if let Some(for_of) = JsForOfStatement::cast_ref(&parent) {
            return (for_of.expression().ok()? == *child).then_some(Self::ForOf);
        }
        if let Some(argument) = JsYieldArgument::cast_ref(&parent) {
            return argument.star_token().is_some().then_some(Self::YieldStar);
        }
        let arguments = JsCallArgumentList::cast(parent)?;
        let is_spread_array = child
            .clone()
            .omit_parentheses()
            .as_js_array_expression()
            .is_some();
        let single = arguments.len() == 1;
        if !single && (is_spread_array || arguments.first()?.ok()?.syntax() != child.syntax()) {
            return None;
        }
        let call_like = arguments.parent::<JsCallArguments>()?.syntax().parent()?;
        if let Some(new) = JsNewExpression::cast_ref(&call_like) {
            let callee = new.callee().ok()?;
            let name = global_name(&callee, model)?;
            let accepts_iterable = (single && is_collection(name.text()))
                || (!is_spread_array
                    && TYPED_ARRAY_CONSTRUCTORS.binary_search(&name.text()).is_ok());
            return accepts_iterable.then_some(Self::Constructor(callee));
        }
        let call = JsCallExpression::cast(call_like)?;
        let (object, method) = static_method_call(&call)?;
        let object_name = global_name(&object, model)?;
        let accepts_iterable = match object_name.text() {
            "Promise" => {
                single && matches!(method.text_trimmed(), "all" | "allSettled" | "any" | "race")
            }
            "Object" => method.text_trimmed() == "fromEntries",
            "Array" => method.text_trimmed() == "from",
            name => {
                method.text_trimmed() == "from"
                    && TYPED_ARRAY_CONSTRUCTORS.binary_search(&name).is_ok()
            }
        };
        accepts_iterable.then_some(Self::Function(call.callee().ok()?))
    }
}

impl biome_console::fmt::Display for IterableConsumer {
    fn fmt(&self, fmt: &mut biome_console::fmt::Formatter<'_>) -> std::io::Result<()> {
        match self {
            Self::ForOf => fmt.write_str("for...of"),
            Self::YieldStar => fmt.write_str("yield*"),
            Self::Constructor(callee) => {
                fmt.write_str("new ")?;
                TrimmedText(callee).fmt(fmt)?;
                fmt.write_str("()")
            }
            Self::Function(callee) => {
                TrimmedText(callee).fmt(fmt)?;
                fmt.write_str("()")
            }
        }
    }
}

/// Writes the source text of an expression without trivia, such as `Promise.all` for `Promise . all`.
pub(crate) struct TrimmedText<'a>(pub(crate) &'a AnyJsExpression);

impl biome_console::fmt::Display for TrimmedText<'_> {
    fn fmt(&self, fmt: &mut biome_console::fmt::Formatter<'_>) -> std::io::Result<()> {
        for token in self.0.syntax().descendants_tokens(Direction::Next) {
            fmt.write_str(token.text_trimmed())?;
        }
        Ok(())
    }
}

/// Keeps type assertions and sequence expressions intact when checking the consumer.
pub(crate) fn outer_parentheses(expression: AnyJsExpression) -> Option<AnyJsExpression> {
    std::iter::successors(Some(expression), |child| {
        child.parent::<JsParenthesizedExpression>().map(Into::into)
    })
    .last()
}

/// Returns the name of the global variable that `expression` refers to.
/// Returns `None` if a local declaration shadows it.
pub(crate) fn global_name(
    expression: &AnyJsExpression,
    model: &SemanticModel,
) -> Option<StaticValue> {
    let (reference, name) = global_identifier(&expression.as_any_global_identifier_expression()?)?;
    model.binding(&reference).is_none().then_some(name)
}

/// Returns the callee of `new` if it is one of the global `Map`, `WeakMap`, `Set`,
/// or `WeakSet` constructors, which read a single iterable.
pub(crate) fn collection_constructor(
    new: &JsNewExpression,
    model: &SemanticModel,
) -> Option<AnyJsExpression> {
    let callee = new.callee().ok()?;
    let name = global_name(&callee, model)?;
    is_collection(name.text()).then_some(callee)
}

fn is_collection(name: &str) -> bool {
    matches!(name, "Map" | "WeakMap" | "Set" | "WeakSet")
}

/// Returns the object and method name of a call that uses dot notation without optional
/// chaining, such as `object` and `method` for `object.method()`.
pub(crate) fn static_method_call(
    call: &JsCallExpression,
) -> Option<(AnyJsExpression, JsSyntaxToken)> {
    if call.is_optional() {
        return None;
    }
    let callee = call.callee().ok()?.omit_parentheses();
    let member = callee.as_js_static_member_expression()?;
    if member.is_optional() {
        return None;
    }
    let name = member.member().ok()?.as_js_name()?.value_token().ok()?;
    Some((member.object().ok()?, name))
}
