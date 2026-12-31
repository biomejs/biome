use crate::{
    AnyJsCallArgument, AnyJsExpression, AnyJsFunction, AnyJsFunctionBody, AnyJsStatement,
    JsCallArguments, JsCallExpression, JsConstructorClassMember, JsGetterClassMember,
    JsGetterObjectMember, JsMethodClassMember, JsMethodObjectMember, JsParameters,
    JsParenthesizedExpression, JsSetterClassMember, JsSetterObjectMember, JsStatementList,
    JsStaticInitializationBlockClassMember, JsSyntaxToken,
};
use biome_rowan::{AstNode, AstNodeList, SyntaxResult, TextRange, declare_node_union};

declare_node_union! {
    pub AnyFunctionLike = AnyJsFunction | JsMethodObjectMember | JsMethodClassMember | JsConstructorClassMember
}

declare_node_union! {
    /// Represents a node that opens a function scope: a function, a method,
    /// an accessor, or a static initialization block. Code inside it doesn't
    /// run where the node appears.
    pub AnyJsFunctionBoundary = AnyFunctionLike
        | JsGetterClassMember
        | JsGetterObjectMember
        | JsSetterClassMember
        | JsSetterObjectMember
        | JsStaticInitializationBlockClassMember
}

impl AnyJsFunction {
    /// Returns the function's parameters when they are parenthesized.
    pub fn parenthesized_parameters(&self) -> Option<JsParameters> {
        self.parameters().ok()?.as_js_parameters().cloned()
    }

    /// Checks if a function is an IIFE (Immediately Invoked Function Expressions)
    ///
    /// # Examples
    ///
    /// ```typescript
    /// (function () {})();
    /// (() => {})();
    /// ```
    pub fn is_iife(&self) -> bool {
        self.parent::<JsParenthesizedExpression>()
            .and_then(|expr| expr.parent::<JsCallExpression>())
            .is_some()
    }

    /// Returns the expression that the function returns when its body is a single expression,
    /// as in `(x) => x + 1`, or a single `return` statement, as in `function (x) { return x + 1; }`.
    ///
    /// Returns `None` for any other body, including `return;` without a value.
    pub fn single_return_expression(&self) -> Option<AnyJsExpression> {
        match self.body().ok()? {
            AnyJsFunctionBody::AnyJsExpression(expression) => Some(expression),
            AnyJsFunctionBody::JsFunctionBody(body) => {
                let statements = body.statements();
                if statements.len() != 1 {
                    return None;
                }
                match statements.first()? {
                    AnyJsStatement::JsReturnStatement(statement) => statement.argument(),
                    _ => None,
                }
            }
        }
    }
}

impl AnyFunctionLike {
    pub fn body(&self) -> SyntaxResult<AnyJsFunctionBody> {
        match self {
            Self::AnyJsFunction(js_function) => js_function.body(),
            Self::JsMethodObjectMember(js_object_method) => js_object_method
                .body()
                .map(AnyJsFunctionBody::JsFunctionBody),
            Self::JsMethodClassMember(js_class_method) => js_class_method
                .body()
                .map(AnyJsFunctionBody::JsFunctionBody),
            Self::JsConstructorClassMember(js_class_constructor) => js_class_constructor
                .body()
                .map(AnyJsFunctionBody::JsFunctionBody),
        }
    }

    pub fn fat_arrow_token(&self) -> Option<JsSyntaxToken> {
        match self {
            Self::AnyJsFunction(any_js_function) => {
                if let Some(arrow_expression) = any_js_function.as_js_arrow_function_expression() {
                    arrow_expression.fat_arrow_token().ok()
                } else {
                    None
                }
            }
            Self::JsMethodClassMember(_)
            | Self::JsMethodObjectMember(_)
            | Self::JsConstructorClassMember(_) => None,
        }
    }

    pub fn function_token(&self) -> Option<JsSyntaxToken> {
        match self {
            Self::AnyJsFunction(any_js_function) => any_js_function.function_token().ok().flatten(),
            Self::JsMethodClassMember(_)
            | Self::JsMethodObjectMember(_)
            | Self::JsConstructorClassMember(_) => None,
        }
    }

    pub fn is_generator(&self) -> bool {
        match self {
            Self::AnyJsFunction(any_js_function) => any_js_function.is_generator(),
            Self::JsMethodClassMember(method_class_member) => {
                method_class_member.star_token().is_some()
            }
            Self::JsMethodObjectMember(method_obj_member) => {
                method_obj_member.star_token().is_some()
            }
            Self::JsConstructorClassMember(_) => false,
        }
    }

    pub fn is_async(&self) -> bool {
        match self {
            Self::AnyJsFunction(any_js_function) => any_js_function.is_async(),
            Self::JsMethodClassMember(method_class_member) => {
                method_class_member.async_token().is_some()
            }
            Self::JsConstructorClassMember(_) => false,
            Self::JsMethodObjectMember(method_obj_member) => {
                method_obj_member.async_token().is_some()
            }
        }
    }

    pub fn name_range(&self) -> Option<TextRange> {
        match self {
            Self::AnyJsFunction(js_function) => {
                js_function.id().ok().flatten().map(|id| id.range())
            }
            Self::JsMethodObjectMember(js_object_method) => {
                js_object_method.name().ok().map(|name| name.range())
            }
            Self::JsMethodClassMember(js_class_method) => {
                js_class_method.name().ok().map(|name| name.range())
            }
            Self::JsConstructorClassMember(js_class_constructor) => {
                js_class_constructor.name().ok().map(|name| name.range())
            }
        }
    }

    pub fn statements(&self) -> Option<JsStatementList> {
        Some(match self {
            Self::AnyJsFunction(any_js_function) => any_js_function
                .body()
                .ok()?
                .as_js_function_body()?
                .statements(),
            Self::JsMethodClassMember(method_class_member) => {
                method_class_member.body().ok()?.statements()
            }
            Self::JsConstructorClassMember(js_class_constructor) => {
                js_class_constructor.body().ok()?.statements()
            }
            Self::JsMethodObjectMember(method_obj_member) => {
                method_obj_member.body().ok()?.statements()
            }
        })
    }
}

impl JsCallArguments {
    /// Get [AnyJsCallArgument] by its index inside the [crate::JsCallExpression] argument list.
    ///
    /// Each index inside `indices` should be unique qnd in-order.
    ///
    /// Supports a maximum of 16 indices to avoid stack overflow.
    pub fn get_arguments_by_index<const N: usize>(
        &self,
        indices: [usize; N],
    ) -> [Option<AnyJsCallArgument>; N] {
        debug_assert!(N <= 16);
        // assert there are no duplicates and they are in-order
        debug_assert!(indices.windows(2).all(|vs| vs[0] < vs[1]));

        const INIT: Option<AnyJsCallArgument> = None;
        let mut result = [INIT; N];
        let mut next = 0;
        for (i, arg) in self.args().into_iter().flatten().enumerate() {
            if i == indices[next] {
                result[next] = Some(arg);
                next += 1;
                if next == N {
                    break;
                }
            }
        }
        result
    }
}
