use biome_js_semantic::SemanticModel;
use biome_js_syntax::{
    AnyJsExpression, JsBinaryExpression, JsSyntaxKind, JsSyntaxNode, JsUnaryOperator,
    JsVariableDeclarator, inner_string_text,
};
use biome_rowan::{AstNode, Direction, WalkEvent};
use biome_unicode_table::is_js_ident;
use rustc_hash::FxHasher;
use std::hash::{Hash, Hasher};
use std::iter;

pub mod batch;
pub mod builtin_collection;
pub mod condition;
pub mod early_exit;
pub mod function_return;
pub mod import;
pub mod indexed_collection;
pub mod module_constant;
pub mod module_exports;
pub mod property_key;
pub mod regexp;
pub mod rename;
pub mod same_reference;
#[cfg(test)]
pub mod tests;
pub mod trivia;

/// Verifies that both nodes are equal by checking their descendants (nodes included) kinds
/// and tokens (same kind and inner token text).
pub(crate) fn is_node_equal(a_node: &JsSyntaxNode, b_node: &JsSyntaxNode) -> bool {
    let a_tree = a_node.preorder_with_tokens(Direction::Next);
    let b_tree = b_node.preorder_with_tokens(Direction::Next);
    for (a_event, b_event) in iter::zip(a_tree, b_tree) {
        let (a_child, b_child) = match (a_event, b_event) {
            (WalkEvent::Enter(a), WalkEvent::Enter(b)) => (a, b),
            (WalkEvent::Leave(_), WalkEvent::Leave(_)) => continue,
            _ => return false,
        };
        if a_child.kind() != b_child.kind() {
            return false;
        }
        let a_token = a_child.as_token();
        let b_token = b_child.as_token();
        match (a_token, b_token) {
            // both are nodes
            (None, None) => {}
            // one of them is a node
            (None, Some(_)) | (Some(_), None) => return false,
            // both are tokens
            (Some(a), Some(b)) => {
                if inner_string_text(a) != inner_string_text(b) {
                    return false;
                }
            }
        }
    }
    true
}

/// Hashes the kinds and inner token texts that [is_node_equal] compares, so nodes that
/// [is_node_equal] considers equal have the same hash.
pub(crate) fn node_hash(node: &JsSyntaxNode) -> u64 {
    let mut hasher = FxHasher::default();
    for event in node.preorder_with_tokens(Direction::Next) {
        if let WalkEvent::Enter(element) = event {
            element.kind().hash(&mut hasher);
            if let Some(token) = element.as_token() {
                inner_string_text(token).text().hash(&mut hasher);
            }
        }
    }
    hasher.finish()
}

#[derive(Debug, PartialEq)]
pub enum VariablePosition {
    Right,
    Left,
}

/// Finds the position of a variable relative to a binary expression.
///
/// This function takes a reference to a JsBinaryExpression and the name of a variable as input.
/// It determines whether the variable appears to the left or right of the binary operator within
/// the expression and returns the result as an `Option<VariablePosition>`.
///
/// Depending on your specific expression and variable placement,
/// the result may vary between Left, Right, or None.
pub(crate) fn find_variable_position(
    binary_expression: &JsBinaryExpression,
    variable: &str,
) -> Option<VariablePosition> {
    let operator_range = binary_expression
        .operator_token()
        .ok()?
        .text_trimmed_range();

    binary_expression
        .syntax()
        .children()
        .filter_map(AnyJsExpression::cast)
        .map(|child| child.omit_parentheses())
        .filter(|child| child.syntax().text_trimmed() == variable)
        .map(|child| {
            if child.syntax().text_trimmed_range().end() <= operator_range.start() {
                return VariablePosition::Left;
            } else if operator_range.end() <= child.syntax().text_trimmed_range().start() {
                return VariablePosition::Right;
            }

            unreachable!("The node can't have the same range of the operator.")
        })
        .next()
}

/// Returns `true` if `name` can be declared as a variable in a module, where
/// strict mode reserves words such as `let` and `static`.
pub(crate) fn can_be_variable_name(name: &str) -> bool {
    is_js_ident(name)
        && !JsSyntaxKind::from_keyword(name)
            .is_some_and(|keyword| keyword.is_non_contextual_keyword())
}

// Parse the package name from an import value
pub(crate) fn parse_package_name(path: &str) -> Option<&str> {
    if path.is_empty() {
        return None;
    }

    let mut in_scope = false;
    for (i, c) in path.bytes().enumerate() {
        match c {
            b'@' if i == 0 => {
                in_scope = true;
            }
            // uppercase characters are not allowed in package name
            // Here we are more tolerant and accept them.
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' => {}
            b'.' if i != 0 => {}
            b'/' => {
                if in_scope {
                    if i == 1 {
                        // Invalid empty scope
                        // `@/`
                        return None;
                    } else {
                        // We consumed the scope.
                        // `@scope/`
                        in_scope = false;
                    }
                } else if i == 0 {
                    // absolute path
                    return None;
                } else {
                    // We consumed the package name
                    return Some(&path[..i]);
                }
            }
            _ => {
                return None;
            }
        }
    }

    // Reject scope-only names (`@scope`) and trailing slash (`@scope/` or `pkg/`).
    if in_scope || path.ends_with('/') {
        None
    } else {
        Some(path)
    }
}

/// Returns the value of `expression`, following `const` variables to the expression they're
/// initialized with. Parentheses and TypeScript-only syntax such as `as const` are ignored.
///
/// Returns `None` when `expression` reads a variable that isn't a `const` variable with an
/// initializer, such as a parameter, a `let` variable, or a destructured `const` variable.
pub(crate) fn resolve_constant(
    expression: AnyJsExpression,
    model: &SemanticModel,
) -> Option<AnyJsExpression> {
    let mut expression = expression.omit_type_wrappers()?;
    // The limit stops cycles such as `const a = b, b = a;`, which parse without errors.
    for _ in 0..MAX_CONSTANT_STEPS {
        let AnyJsExpression::JsIdentifierExpression(identifier) = &expression else {
            return Some(expression);
        };
        let binding = model.binding(&identifier.name().ok()?)?;
        let declarator = JsVariableDeclarator::cast(binding.syntax().parent()?)?;
        if !declarator.declaration()?.is_const() {
            return None;
        }
        expression = declarator
            .initializer()?
            .expression()
            .ok()?
            .omit_type_wrappers()?;
    }
    None
}

/// The number of `const` variables that [`resolve_constant`] follows before giving up.
const MAX_CONSTANT_STEPS: usize = 8;

/// Returns the value of a number literal, looking through parentheses, TypeScript type
/// wrappers, and unary `+` and `-`.
pub(crate) fn static_number_value(expression: &AnyJsExpression) -> Option<f64> {
    match expression.clone().omit_type_wrappers()? {
        AnyJsExpression::AnyJsLiteralExpression(literal) => {
            literal.as_js_number_literal_expression()?.as_number()
        }
        AnyJsExpression::JsUnaryExpression(unary) => {
            let value = static_number_value(&unary.argument().ok()?)?;
            match unary.operator().ok()? {
                JsUnaryOperator::Minus => Some(-value),
                JsUnaryOperator::Plus => Some(value),
                _ => None,
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod test {
    use crate::utils::{VariablePosition, find_variable_position, parse_package_name};
    use biome_js_parser::{JsParserOptions, parse};
    use biome_js_syntax::JsBinaryExpression;
    use biome_languages::JsFileSource;
    use biome_rowan::AstNode;

    #[test]
    fn find_variable_position_matches_on_left() {
        let source = "(a) + b";
        let parsed = parse(
            source,
            JsFileSource::js_module(),
            JsParserOptions::default(),
        );

        let binary_expression = parsed
            .syntax()
            .descendants()
            .find_map(JsBinaryExpression::cast);

        let variable = "a";
        let position = find_variable_position(
            &binary_expression.expect("valid binary expression"),
            variable,
        );

        assert_eq!(position, Some(VariablePosition::Left));
    }

    #[test]
    fn find_variable_position_matches_on_right() {
        let source = "a + b";
        let parsed = parse(
            source,
            JsFileSource::js_module(),
            JsParserOptions::default(),
        );

        let binary_expression = parsed
            .syntax()
            .descendants()
            .find_map(JsBinaryExpression::cast);

        let variable = "b";
        let position = find_variable_position(
            &binary_expression.expect("valid binary expression"),
            variable,
        );

        assert_eq!(position, Some(VariablePosition::Right));
    }

    #[test]
    fn find_variable_position_not_match() {
        let source = "a + b";
        let parsed = parse(
            source,
            JsFileSource::js_module(),
            JsParserOptions::default(),
        );

        let binary_expression = parsed
            .syntax()
            .descendants()
            .find_map(JsBinaryExpression::cast);

        let variable = "c";
        let position = find_variable_position(
            &binary_expression.expect("valid binary expression"),
            variable,
        );

        assert_eq!(position, None);
    }

    #[test]
    fn find_variable_position_when_the_operator_has_no_spaces_around() {
        let source = "l-c";
        let parsed = parse(
            source,
            JsFileSource::js_module(),
            JsParserOptions::default(),
        );

        let binary_expression = parsed
            .syntax()
            .descendants()
            .find_map(JsBinaryExpression::cast);

        let variable = "l";
        let position = find_variable_position(
            &binary_expression.expect("valid binary expression"),
            variable,
        );

        assert_eq!(position, Some(VariablePosition::Left));
    }

    #[test]
    fn parse_package_name_tests() {
        assert_eq!(
            parse_package_name("@scope/package-name"),
            Some("@scope/package-name")
        );
        assert_eq!(
            parse_package_name("@scope/package-name/path"),
            Some("@scope/package-name")
        );
        assert_eq!(parse_package_name("package_"), Some("package_"));
        assert_eq!(parse_package_name("package/path"), Some("package"));
        assert_eq!(parse_package_name("0"), Some("0"));
        assert_eq!(parse_package_name("0/path"), Some("0"));
        assert_eq!(parse_package_name("-"), Some("-"));
        assert_eq!(parse_package_name("-/path"), Some("-"));
        assert_eq!(parse_package_name("a.js"), Some("a.js"));
        assert_eq!(parse_package_name("@././file"), Some("@./."));

        // Invalid package names that we accept
        assert_eq!(parse_package_name("PACKAGE"), Some("PACKAGE"));
        assert_eq!(parse_package_name("_"), Some("_"));

        // Invalid package names that we reject
        assert_eq!(parse_package_name(""), None);
        assert_eq!(parse_package_name("@scope"), None);
        assert_eq!(parse_package_name("@/path"), None);
        assert_eq!(parse_package_name("."), None);
        assert_eq!(parse_package_name("./path"), None);
        assert_eq!(parse_package_name("#path"), None);
        assert_eq!(parse_package_name("/path"), None);
        assert_eq!(parse_package_name("p@ckage/name"), None);
    }
}
