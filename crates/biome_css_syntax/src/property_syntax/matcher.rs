use super::{
    PropertySyntax, PropertySyntaxComponent, PropertySyntaxComponentName, PropertySyntaxMultiplier,
    PropertySyntaxType,
};
use crate::{
    AnyCssFunction, AnyCssGenericComponentValue, AnyCssValue, AnyScssExpression,
    AnyScssExpressionItem, CssGenericComponentValueList, ScssExpression, ScssListExpression,
    decode_css_identifier,
    keywords::{
        ANGLE_MATH_FUNCTIONS, ANGLE_UNITS, BASIC_KEYWORDS, COLOR_FUNCTIONS, COLOR_KEYWORDS,
        FUNCTION_KEYWORDS, IMAGE_FUNCTIONS, INTEGER_MATH_FUNCTIONS, LENGTH_ENVIRONMENT_VARIABLES,
        NUMBER_ENVIRONMENT_VARIABLES, NUMBER_MATH_FUNCTIONS, TIME_UNITS, TRANSFORM_FUNCTIONS,
        TYPED_MATH_FUNCTIONS,
    },
};
use biome_rowan::{AstNode, AstNodeList};
use biome_string_case::StrLikeExtension;

const ABSOLUTE_LENGTH_UNITS: &[&str] = &["cm", "in", "mm", "pc", "pt", "px", "q"];

impl PropertySyntax {
    /// Returns whether `values` have a shape accepted by this registered-property syntax.
    ///
    /// Supported functions are classified by their names. Their arguments and computational
    /// independence remain subject to browser validation.
    pub fn matches_value(&self, values: &CssGenericComponentValueList) -> bool {
        let Self::Components(components) = self else {
            return true;
        };

        // A CSS-wide keyword matches any registered syntax only when it is the entire value.
        if values.len() == 1
            && values
                .first()
                .and_then(|value| value.as_any_css_value()?.identifier_text())
                .is_some_and(|identifier| {
                    let identifier = decode_css_identifier(identifier.text());
                    BASIC_KEYWORDS
                        .binary_search_by(|item| item.cmp_ignore_ascii_case(&identifier))
                        .is_ok()
                })
        {
            return true;
        }

        components
            .iter()
            .any(|component| matches_component(component, values))
    }

    /// Returns whether `values` match this syntax and can be computed without external context.
    pub fn matches_initial_value(&self, values: &CssGenericComponentValueList) -> bool {
        self.matches_value(values) && is_computationally_independent(values)
    }

    /// Returns whether a static SCSS expression has a shape accepted by this syntax.
    ///
    /// Returns `None` when SCSS evaluation is required to determine the resulting CSS value.
    pub fn matches_scss_value(&self, expression: &ScssExpression) -> Option<bool> {
        let values = static_scss_values(expression)?;
        Some(self.matches_static_scss_values(&values))
    }

    /// Returns whether a static SCSS initial value matches this syntax and is computationally independent.
    ///
    /// Returns `None` when SCSS evaluation is required to determine the resulting CSS value.
    pub fn matches_scss_initial_value(&self, expression: &ScssExpression) -> Option<bool> {
        let values = static_scss_values(expression)?;
        Some(
            self.matches_static_scss_values(&values)
                && is_scss_computationally_independent(&values),
        )
    }

    fn matches_static_scss_values(&self, values: &[StaticScssValue]) -> bool {
        let Self::Components(components) = self else {
            return true;
        };

        if values.len() == 1
            && values[0].as_value().is_some_and(|value| {
                value.identifier_text().is_some_and(|identifier| {
                    let identifier = decode_css_identifier(identifier.text());
                    BASIC_KEYWORDS
                        .binary_search_by(|item| item.cmp_ignore_ascii_case(&identifier))
                        .is_ok()
                })
            })
        {
            return true;
        }

        components
            .iter()
            .any(|component| matches_scss_component(component, values))
    }
}

#[derive(Clone)]
enum StaticScssValue {
    Value(AnyCssValue),
    Comma,
    OtherDelimiter,
}

impl StaticScssValue {
    fn as_value(&self) -> Option<&AnyCssValue> {
        match self {
            Self::Value(value) => Some(value),
            Self::Comma | Self::OtherDelimiter => None,
        }
    }
}

fn static_scss_values(expression: &ScssExpression) -> Option<Vec<StaticScssValue>> {
    let mut values = Vec::new();
    append_scss_expression_values(expression, &mut values)?;
    Some(values)
}

fn append_scss_expression_values(
    expression: &ScssExpression,
    values: &mut Vec<StaticScssValue>,
) -> Option<()> {
    for item in expression.items() {
        match item {
            AnyScssExpressionItem::AnyCssValue(value) => {
                if is_dynamic_scss_value(&value) {
                    return None;
                }
                values.push(StaticScssValue::Value(value));
            }
            AnyScssExpressionItem::CssGenericDelimiter(delimiter) => {
                let delimiter = delimiter.value().ok()?;
                values.push(if delimiter.text_trimmed() == "," {
                    StaticScssValue::Comma
                } else {
                    StaticScssValue::OtherDelimiter
                });
            }
            AnyScssExpressionItem::ScssListExpression(list) => {
                append_scss_list_values(&list, values)?;
            }
            _ => return None,
        }
    }
    Some(())
}

fn append_scss_list_values(
    list: &ScssListExpression,
    values: &mut Vec<StaticScssValue>,
) -> Option<()> {
    for (index, element) in list.elements().into_iter().enumerate() {
        if index > 0 {
            values.push(StaticScssValue::Comma);
        }
        append_any_scss_expression_values(&element.ok()?.value().ok()?, values)?;
    }
    Some(())
}

fn append_any_scss_expression_values(
    expression: &AnyScssExpression,
    values: &mut Vec<StaticScssValue>,
) -> Option<()> {
    match expression {
        AnyScssExpression::AnyCssValue(value) => {
            if is_dynamic_scss_value(value) {
                None
            } else {
                values.push(StaticScssValue::Value(value.clone()));
                Some(())
            }
        }
        AnyScssExpression::ScssExpression(expression) => {
            append_scss_expression_values(expression, values)
        }
        AnyScssExpression::ScssListExpression(list) => append_scss_list_values(list, values),
        _ => None,
    }
}

fn is_dynamic_scss_value(value: &AnyCssValue) -> bool {
    fn is_dynamic(value: &AnyCssValue) -> bool {
        matches!(
            value,
            AnyCssValue::ScssInterpolatedIdentifier(_)
                | AnyCssValue::ScssInterpolatedString(_)
                | AnyCssValue::ScssInterpolatedValue(_)
                | AnyCssValue::ScssModuleMemberAccess(_)
                | AnyCssValue::ScssParentSelectorValue(_)
                | AnyCssValue::ScssVariable(_)
        ) || matches!(
            value,
            AnyCssValue::AnyCssFunction(AnyCssFunction::CssFunction(_))
        ) && !value.matches_function(FUNCTION_KEYWORDS)
    }

    is_dynamic(value)
        || value
            .syntax()
            .descendants()
            .filter_map(AnyCssValue::cast)
            .any(|value| is_dynamic(&value))
}

fn matches_scss_component(component: &PropertySyntaxComponent, values: &[StaticScssValue]) -> bool {
    match component.multiplier {
        PropertySyntaxMultiplier::None => {
            if matches!(
                component.name,
                PropertySyntaxComponentName::Type(PropertySyntaxType::TransformList)
            ) {
                return !values.is_empty()
                    && values
                        .iter()
                        .all(|value| matches_scss_component_value(&component.name, value));
            }
            matches!(values, [value] if matches_scss_component_value(&component.name, value))
        }
        PropertySyntaxMultiplier::SpaceSeparated => {
            !values.is_empty()
                && values
                    .iter()
                    .all(|value| matches_scss_component_value(&component.name, value))
        }
        PropertySyntaxMultiplier::CommaSeparated => {
            let mut expect_value = true;
            let mut count = 0;
            for value in values {
                if expect_value {
                    if !matches_scss_component_value(&component.name, value) {
                        return false;
                    }
                    count += 1;
                } else if !matches!(value, StaticScssValue::Comma) {
                    return false;
                }
                expect_value = !expect_value;
            }
            count > 0 && !expect_value
        }
    }
}

fn matches_scss_component_value(
    component: &PropertySyntaxComponentName,
    value: &StaticScssValue,
) -> bool {
    let Some(value) = value.as_value() else {
        return false;
    };
    match component {
        PropertySyntaxComponentName::Type(syntax_type) => matches_type(*syntax_type, value),
        PropertySyntaxComponentName::CustomIdentifier(identifier) => value
            .identifier_text()
            .is_some_and(|value| decode_css_identifier(value.text()) == identifier.as_ref()),
    }
}

fn is_scss_computationally_independent(values: &[StaticScssValue]) -> bool {
    values
        .iter()
        .filter_map(StaticScssValue::as_value)
        .all(|value| {
            is_computationally_independent_value(value)
                && value
                    .syntax()
                    .descendants()
                    .filter_map(AnyCssValue::cast)
                    .all(|value| is_computationally_independent_value(&value))
        })
}

/// Returns whether an initial value can be computed without external style or environment data.
///
/// The check traverses nested values and rejects `attr()`, `env()`, `if()`, and `var()`,
/// context-dependent keywords such as `currentColor` and CSS-wide keywords, and relative length
/// units. Absolute length units and values whose computed form depends only on their own tokens are
/// accepted.
fn is_computationally_independent(values: &CssGenericComponentValueList) -> bool {
    values
        .syntax()
        .descendants()
        .filter_map(AnyCssValue::cast)
        .all(|value| is_computationally_independent_value(&value))
}

fn is_computationally_independent_value(value: &AnyCssValue) -> bool {
    if matches!(
        value,
        AnyCssValue::AnyCssFunction(
            AnyCssFunction::CssAttrFunction(_) | AnyCssFunction::CssIfFunction(_)
        )
    ) || value.matches_function(&["env", "var"])
    {
        return false;
    }
    if value.identifier_text().is_some_and(|identifier| {
        let identifier = decode_css_identifier(identifier.text());
        identifier.eq_ignore_ascii_case("currentcolor")
            || BASIC_KEYWORDS
                .binary_search_by(|item| item.cmp_ignore_ascii_case(&identifier))
                .is_ok()
    }) {
        return false;
    }
    !value.as_css_regular_dimension().is_some_and(|dimension| {
        dimension.matches_unit(crate::keywords::LENGTH_UNITS)
            && !dimension.matches_unit(ABSOLUTE_LENGTH_UNITS)
    })
}

/// Returns whether the complete value list satisfies a syntax component and its multiplier.
///
/// An unmultiplied component accepts exactly one value, except `<transform-list>`, which accepts
/// one or more transform functions. The `+` multiplier accepts one or more space-separated values,
/// while `#` accepts one or more comma-separated values.
fn matches_component(
    component: &PropertySyntaxComponent,
    values: &CssGenericComponentValueList,
) -> bool {
    let mut values = values.iter();
    match component.multiplier {
        PropertySyntaxMultiplier::None => {
            if matches!(
                component.name,
                PropertySyntaxComponentName::Type(PropertySyntaxType::TransformList)
            ) {
                // Exhausting the loop validates every function; the count also rejects an empty
                // transform list.
                let mut count = 0;
                for value in values {
                    if !matches_value(&component.name, &value) {
                        return false;
                    }
                    count += 1;
                }
                return count > 0;
            }
            let Some(value) = values.next() else {
                return false;
            };
            values.next().is_none() && matches_value(&component.name, &value)
        }
        PropertySyntaxMultiplier::SpaceSeparated => {
            // Exhausting the loop validates every value; the count enforces the multiplier's
            // one-or-more requirement.
            let mut count = 0;
            for value in values {
                if !matches_value(&component.name, &value) {
                    return false;
                }
                count += 1;
            }
            count > 0
        }
        PropertySyntaxMultiplier::CommaSeparated => {
            // The count rejects an empty list, while `expect_value` rejects a trailing comma.
            let mut expect_value = true;
            let mut count = 0;
            for value in values {
                if expect_value {
                    if !matches_value(&component.name, &value) {
                        return false;
                    }
                    count += 1;
                } else {
                    let AnyCssGenericComponentValue::CssGenericDelimiter(delimiter) = value else {
                        return false;
                    };
                    if !delimiter
                        .value()
                        .is_ok_and(|token| token.text_trimmed() == ",")
                    {
                        return false;
                    }
                }
                expect_value = !expect_value;
            }
            count > 0 && !expect_value
        }
    }
}

fn matches_value(
    component: &PropertySyntaxComponentName,
    value: &AnyCssGenericComponentValue,
) -> bool {
    let Some(value) = value.as_any_css_value() else {
        return false;
    };

    match component {
        PropertySyntaxComponentName::Type(syntax_type) => matches_type(*syntax_type, value),
        PropertySyntaxComponentName::CustomIdentifier(identifier) => value
            .identifier_text()
            .is_some_and(|value| decode_css_identifier(value.text()) == identifier.as_ref()),
    }
}

fn matches_type(syntax_type: PropertySyntaxType, value: &AnyCssValue) -> bool {
    if let Some(matches) = matches_environment_function(syntax_type, value) {
        return matches;
    }
    if value.matches_function(TYPED_MATH_FUNCTIONS) {
        return matches!(
            syntax_type,
            PropertySyntaxType::Angle
                | PropertySyntaxType::Integer
                | PropertySyntaxType::Length
                | PropertySyntaxType::LengthPercentage
                | PropertySyntaxType::Number
                | PropertySyntaxType::Percentage
                | PropertySyntaxType::Resolution
                | PropertySyntaxType::Time
        );
    }
    if value.matches_function(ANGLE_MATH_FUNCTIONS) {
        return syntax_type == PropertySyntaxType::Angle;
    }
    if value.matches_function(INTEGER_MATH_FUNCTIONS) {
        return matches!(
            syntax_type,
            PropertySyntaxType::Integer | PropertySyntaxType::Number
        );
    }
    if value.matches_function(NUMBER_MATH_FUNCTIONS) {
        return syntax_type == PropertySyntaxType::Number;
    }

    match syntax_type {
        PropertySyntaxType::Angle => value
            .as_css_regular_dimension()
            .is_some_and(|dimension| dimension.matches_unit(ANGLE_UNITS)),
        PropertySyntaxType::Color => {
            matches!(value, AnyCssValue::CssColor(_))
                || value.identifier_text().is_some_and(|identifier| {
                    let identifier = decode_css_identifier(identifier.text());
                    COLOR_KEYWORDS
                        .binary_search_by(|item| item.cmp_ignore_ascii_case(&identifier))
                        .is_ok()
                })
                || value.matches_function(COLOR_FUNCTIONS)
        }
        PropertySyntaxType::CustomIdent => value.identifier_text().is_some_and(|identifier| {
            let identifier = decode_css_identifier(identifier.text());
            !identifier.eq_ignore_ascii_case("default")
                && BASIC_KEYWORDS
                    .binary_search_by(|item| item.cmp_ignore_ascii_case(&identifier))
                    .is_err()
        }),
        PropertySyntaxType::Image => value.matches_url() || value.matches_function(IMAGE_FUNCTIONS),
        PropertySyntaxType::Integer => value
            .as_css_number()
            .is_some_and(|number| number.is_integer()),
        PropertySyntaxType::Length => value.matches_length(),
        PropertySyntaxType::LengthPercentage => {
            value.matches_length() || value.matches_percentage()
        }
        PropertySyntaxType::Number => matches!(value, AnyCssValue::CssNumber(_)),
        PropertySyntaxType::Percentage => value.matches_percentage(),
        PropertySyntaxType::Resolution => value.matches_resolution(),
        PropertySyntaxType::String => matches!(value, AnyCssValue::CssString(_)),
        PropertySyntaxType::Time => value
            .as_css_regular_dimension()
            .is_some_and(|dimension| dimension.matches_unit(TIME_UNITS)),
        PropertySyntaxType::TransformFunction => value.matches_function(TRANSFORM_FUNCTIONS),
        PropertySyntaxType::TransformList => value.matches_function(TRANSFORM_FUNCTIONS),
        PropertySyntaxType::Url => value.matches_url(),
    }
}

fn matches_environment_function(
    syntax_type: PropertySyntaxType,
    value: &AnyCssValue,
) -> Option<bool> {
    if !value.matches_function(&["env"]) {
        return None;
    }
    let AnyCssValue::AnyCssFunction(AnyCssFunction::CssFunction(function)) = value else {
        return None;
    };

    let name_token = function.items().syntax().first_token()?;
    if name_token
        .next_token()
        .is_some_and(|token| !matches!(token.text_trimmed(), "," | ")"))
    {
        return Some(true);
    }

    let name = decode_css_identifier(name_token.text_trimmed());
    if LENGTH_ENVIRONMENT_VARIABLES
        .binary_search_by(|item| item.cmp_ignore_ascii_case(&name))
        .is_ok()
    {
        return Some(matches!(
            syntax_type,
            PropertySyntaxType::Length | PropertySyntaxType::LengthPercentage
        ));
    }
    if NUMBER_ENVIRONMENT_VARIABLES
        .binary_search_by(|item| item.cmp_ignore_ascii_case(&name))
        .is_ok()
    {
        return Some(syntax_type == PropertySyntaxType::Number);
    }

    Some(true)
}
