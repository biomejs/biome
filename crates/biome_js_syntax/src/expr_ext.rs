//! Extensions for things which are not easily generated in ast expr nodes
use crate::numbers::parse_js_number;
use crate::static_value::StaticValue;
use crate::{
    AnyJsArrayElement, AnyJsArrowFunctionParameters, AnyJsAssignment, AnyJsCallArgument,
    AnyJsClassMemberName, AnyJsExpression, AnyJsFunctionBody, AnyJsLiteralExpression, AnyJsName,
    AnyJsObjectMember, AnyJsObjectMemberName, AnyJsTemplateElement, AnyTsEnumMemberName,
    JsArrayExpression, JsArrayHole, JsAssignmentExpression, JsBinaryExpression, JsCallArgumentList,
    JsCallArguments, JsCallExpression, JsComputedMemberAssignment, JsComputedMemberExpression,
    JsConditionalExpression, JsDoWhileStatement, JsForStatement, JsIdentifierExpression,
    JsIfStatement, JsLiteralMemberName, JsLogicalExpression, JsNewExpression,
    JsNumberLiteralExpression, JsObjectExpression, JsPostUpdateExpression, JsPreUpdateExpression,
    JsReferenceIdentifier, JsRegexLiteralExpression, JsSequenceExpression,
    JsStaticMemberExpression, JsStringLiteralExpression, JsSyntaxKind, JsSyntaxNode, JsSyntaxToken,
    JsTemplateChunkElement, JsTemplateExpression, JsUnaryExpression, JsWhileStatement,
    OperatorPrecedence, TsStringLiteralType, inner_string_text,
};
use biome_rowan::{
    AstNode, AstNodeList, AstSeparatedList, NodeOrToken, SyntaxNodeCast, SyntaxResult, TextRange,
    TextSize, TokenText, declare_node_union,
};
use core::iter;
use smallvec::SmallVec;

const GLOBAL_THIS: &str = "globalThis";
const UNDEFINED: &str = "undefined";
const WINDOW: &str = "window";

declare_node_union! {
    pub JsNewOrCallExpression = JsNewExpression | JsCallExpression
}

impl JsNewOrCallExpression {
    pub fn callee(&self) -> SyntaxResult<AnyJsExpression> {
        match self {
            Self::JsNewExpression(node) => node.callee(),
            Self::JsCallExpression(node) => node.callee(),
        }
    }

    pub fn arguments(&self) -> Option<JsCallArguments> {
        match self {
            Self::JsNewExpression(node) => node.arguments(),
            Self::JsCallExpression(node) => node.arguments().ok(),
        }
    }
}
impl From<JsNewOrCallExpression> for AnyJsExpression {
    fn from(value: JsNewOrCallExpression) -> Self {
        match value {
            JsNewOrCallExpression::JsNewExpression(expr) => Self::JsNewExpression(expr),
            JsNewOrCallExpression::JsCallExpression(expr) => Self::JsCallExpression(expr),
        }
    }
}

impl From<AnyJsCallArgument> for AnyJsArrayElement {
    fn from(value: AnyJsCallArgument) -> Self {
        match value {
            AnyJsCallArgument::AnyJsExpression(expr) => Self::AnyJsExpression(expr),
            AnyJsCallArgument::JsSpread(spread) => Self::JsSpread(spread),
        }
    }
}

impl JsReferenceIdentifier {
    /// Returns `true` if this identifier refers to the `undefined` symbol.
    ///
    /// ## Examples
    ///
    /// ```
    /// use biome_js_factory::make::{js_reference_identifier, ident};
    ///
    /// assert!(js_reference_identifier(ident("undefined")).is_undefined());
    /// assert!(!js_reference_identifier(ident("x")).is_undefined());
    /// ```
    pub fn is_undefined(&self) -> bool {
        self.has_name(UNDEFINED)
    }

    /// Returns `true` if this identifier refers to the `globalThis` symbol.
    ///
    /// ## Examples
    ///
    /// ```
    /// use biome_js_factory::make::{js_reference_identifier, ident};
    ///
    /// assert!(js_reference_identifier(ident("globalThis")).is_global_this());
    /// assert!(!js_reference_identifier(ident("x")).is_global_this());
    /// ```
    pub fn is_global_this(&self) -> bool {
        self.has_name(GLOBAL_THIS)
    }

    /// Returns `true` if this identifier has the given name.
    ///
    /// ## Examples
    ///
    /// ```
    /// use biome_js_factory::make::{js_reference_identifier, ident};
    ///
    /// assert!(js_reference_identifier(ident("foo")).has_name("foo"));
    /// assert!(!js_reference_identifier(ident("bar")).has_name("foo"));
    /// ```
    pub fn has_name(&self, name: &str) -> bool {
        self.value_token()
            .is_ok_and(|token| token.text_trimmed() == name)
    }

    pub fn name(&self) -> SyntaxResult<TokenText> {
        Ok(self.value_token()?.token_text_trimmed())
    }
}

impl JsLiteralMemberName {
    /// Returns the name of the member as a syntax text
    ///
    /// ## Examples
    ///
    /// Getting the name of a static member containing a string literal
    ///
    /// ```
    /// use biome_js_syntax::{JsSyntaxKind, JsLanguage, JsSyntaxNode, JsLiteralMemberName};
    /// use biome_js_factory::JsSyntaxTreeBuilder;
    /// use biome_rowan::AstNode;
    ///
    /// let node: JsSyntaxNode =
    ///     JsSyntaxTreeBuilder::wrap_with_node(JsSyntaxKind::JS_LITERAL_MEMBER_NAME, |builder| {
    ///         builder.token(JsSyntaxKind::JS_STRING_LITERAL, "\"abcd\"");
    ///     });
    ///
    /// let static_member_name = JsLiteralMemberName::unwrap_cast(node);
    ///
    /// assert_eq!("abcd", static_member_name.name().unwrap());
    /// ```
    ///
    /// Getting the name of a static member containing a number literal
    ///
    /// ```
    /// use biome_js_syntax::{JsSyntaxKind, JsLanguage, JsSyntaxNode, JsLiteralMemberName};
    /// use biome_js_factory::JsSyntaxTreeBuilder;
    /// use biome_rowan::AstNode;
    ///
    /// let node: JsSyntaxNode =
    ///     JsSyntaxTreeBuilder::wrap_with_node(JsSyntaxKind::JS_LITERAL_MEMBER_NAME, |builder| {
    ///         builder.token(JsSyntaxKind::JS_NUMBER_LITERAL, "5");
    ///     });
    ///
    /// let static_member_name = JsLiteralMemberName::unwrap_cast(node);
    ///
    /// assert_eq!("5", static_member_name.name().unwrap());
    /// ```
    ///
    /// Getting the name of a static member containing an identifier
    ///
    /// ```
    /// use biome_js_syntax::{JsSyntaxKind, JsLanguage, JsSyntaxNode, JsLiteralMemberName};
    /// use biome_js_factory::JsSyntaxTreeBuilder;
    /// use biome_rowan::AstNode;
    ///
    /// let node: JsSyntaxNode =
    ///     JsSyntaxTreeBuilder::wrap_with_node(JsSyntaxKind::JS_LITERAL_MEMBER_NAME, |builder| {
    ///         builder.token(JsSyntaxKind::IDENT, "abcd");
    ///     });
    ///
    /// let static_member_name = JsLiteralMemberName::unwrap_cast(node);
    ///
    /// assert_eq!("abcd", static_member_name.name().unwrap().text());
    /// ```
    pub fn name(&self) -> SyntaxResult<TokenText> {
        Ok(inner_string_text(&self.value()?))
    }
}

/// A binary operation applied to two expressions
///
/// The variants are ordered based on their precedence
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum JsBinaryOperator {
    /// `<`
    LessThan,
    /// `>`
    GreaterThan,
    /// `<=`
    LessThanOrEqual,
    /// `>=`
    GreaterThanOrEqual,
    /// `==`
    Equality,
    /// `===`
    StrictEquality,
    /// `!=`
    Inequality,
    /// `!==`
    StrictInequality,
    /// `+`
    Plus,
    /// `-`
    Minus,
    /// `*`
    Times,
    /// `/`
    Divide,
    /// `%`
    Remainder,
    /// `**`
    Exponent,
    /// `<<`
    LeftShift,
    /// `>>`
    RightShift,
    /// `>>>`
    UnsignedRightShift,
    /// `&`
    BitwiseAnd,
    /// `|`
    BitwiseOr,
    /// `^`
    BitwiseXor,
}

impl JsBinaryOperator {
    pub const fn precedence(&self) -> OperatorPrecedence {
        match self {
            Self::LessThan
            | Self::GreaterThan
            | Self::LessThanOrEqual
            | Self::GreaterThanOrEqual => OperatorPrecedence::Relational,

            Self::Equality | Self::StrictEquality | Self::Inequality | Self::StrictInequality => {
                OperatorPrecedence::Equality
            }

            Self::Plus | Self::Minus => OperatorPrecedence::Additive,

            Self::Times | Self::Divide | Self::Remainder => OperatorPrecedence::Multiplicative,
            Self::Exponent => OperatorPrecedence::Exponential,

            Self::LeftShift | Self::RightShift | Self::UnsignedRightShift => {
                OperatorPrecedence::Shift
            }

            Self::BitwiseAnd => OperatorPrecedence::BitwiseAnd,
            Self::BitwiseOr => OperatorPrecedence::BitwiseOr,
            Self::BitwiseXor => OperatorPrecedence::BitwiseXor,
        }
    }

    /// Determines whether a binary operator is commutative, meaning that the order of its operands
    /// does not affect the result.
    ///
    /// # Examples
    ///
    /// ```
    /// use biome_js_syntax::JsBinaryOperator;
    ///
    /// let times = JsBinaryOperator::Times;
    ///
    /// assert!(times.is_commutative());
    ///
    ///  let plus = JsBinaryOperator::Plus; // Non-commutative operator
    /// assert!(!plus.is_commutative());
    /// ```
    pub const fn is_commutative(&self) -> bool {
        matches!(
            self,
            Self::Times | Self::BitwiseAnd | Self::BitwiseOr | Self::BitwiseXor
        )
    }
}

impl JsBinaryExpression {
    pub fn operator(&self) -> SyntaxResult<JsBinaryOperator> {
        let kind = match self.operator_token()?.kind() {
            T![<] => JsBinaryOperator::LessThan,
            T![>] => JsBinaryOperator::GreaterThan,
            T![<=] => JsBinaryOperator::LessThanOrEqual,
            T![>=] => JsBinaryOperator::GreaterThanOrEqual,
            T![==] => JsBinaryOperator::Equality,
            T![===] => JsBinaryOperator::StrictEquality,
            T![!=] => JsBinaryOperator::Inequality,
            T![!==] => JsBinaryOperator::StrictInequality,
            T![+] => JsBinaryOperator::Plus,
            T![-] => JsBinaryOperator::Minus,
            T![*] => JsBinaryOperator::Times,
            T![/] => JsBinaryOperator::Divide,
            T![%] => JsBinaryOperator::Remainder,
            T![**] => JsBinaryOperator::Exponent,
            T![<<] => JsBinaryOperator::LeftShift,
            T![>>] => JsBinaryOperator::RightShift,
            T![>>>] => JsBinaryOperator::UnsignedRightShift,
            T![&] => JsBinaryOperator::BitwiseAnd,
            T![|] => JsBinaryOperator::BitwiseOr,
            T![^] => JsBinaryOperator::BitwiseXor,
            _ => unreachable!(),
        };

        Ok(kind)
    }

    /// Whether this is a numeric operation, such as `+`, `-`, `*`, `%`, `**`.
    pub fn is_numeric_operation(&self) -> bool {
        matches!(
            self.operator_token().map(|t| t.kind()),
            Ok(T![+] | T![-] | T![*] | T![/] | T![%] | T![**])
        )
    }

    /// Whether this is a binary operation, such as `<<`, `>>`, `>>>`, `&`, `|`, `^`.
    pub fn is_binary_operation(&self) -> bool {
        matches!(
            self.operator_token().map(|t| t.kind()),
            Ok(T![<<] | T![>>] | T![>>>] | T![&] | T![|] | T![^])
        )
    }

    /// Whether this is a comparison operation, such as `>`, `<`, `==`, `!=`, `===`, etc.
    pub fn is_comparison_operator(&self) -> bool {
        matches!(
            self.operator_token().map(|t| t.kind()),
            Ok(T![>] | T![<] | T![>=] | T![<=] | T![==] | T![===] | T![!=] | T![!==])
        )
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, Ord, PartialOrd)]
pub enum JsLogicalOperator {
    /// `??`
    NullishCoalescing,
    /// `||`
    LogicalOr,
    /// `&&`
    LogicalAnd,
}

impl JsLogicalOperator {
    pub const fn precedence(&self) -> OperatorPrecedence {
        match self {
            Self::NullishCoalescing => OperatorPrecedence::Coalesce,
            Self::LogicalOr => OperatorPrecedence::LogicalOr,
            Self::LogicalAnd => OperatorPrecedence::LogicalAnd,
        }
    }
}

impl JsLogicalExpression {
    pub fn operator(&self) -> SyntaxResult<JsLogicalOperator> {
        let kind = match self.operator_token()?.kind() {
            T![&&] => JsLogicalOperator::LogicalAnd,
            T![||] => JsLogicalOperator::LogicalOr,
            T![??] => JsLogicalOperator::NullishCoalescing,
            _ => unreachable!(),
        };

        Ok(kind)
    }
}

impl JsArrayHole {
    pub fn hole_token(&self) -> Option<JsSyntaxToken> {
        None
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum JsUnaryOperator {
    /// `delete`
    Delete,
    /// `void`
    Void,
    /// `typeof`
    Typeof,
    /// `+`
    Plus,
    /// `-`
    Minus,
    /// `~`
    BitwiseNot,
    /// `!`
    LogicalNot,
}

impl JsUnaryOperator {
    pub const fn precedence(&self) -> OperatorPrecedence {
        OperatorPrecedence::Unary
    }
}

impl JsUnaryExpression {
    pub fn operator(&self) -> SyntaxResult<JsUnaryOperator> {
        let operator = self.operator_token()?;

        Ok(match operator.kind() {
            T![+] => JsUnaryOperator::Plus,
            T![-] => JsUnaryOperator::Minus,
            T![~] => JsUnaryOperator::BitwiseNot,
            T![!] => JsUnaryOperator::LogicalNot,
            T![typeof] => JsUnaryOperator::Typeof,
            T![void] => JsUnaryOperator::Void,
            T![delete] => JsUnaryOperator::Delete,
            _ => unreachable!(),
        })
    }

    pub fn is_void(&self) -> SyntaxResult<bool> {
        let operator = self.operator()?;

        Ok(matches!(operator, JsUnaryOperator::Void))
    }

    /// This function checks that `JsUnaryExpression` is a signed numeric literal:
    /// ```js
    ///     +123
    ///     -321
    /// ```
    pub fn is_signed_numeric_literal(&self) -> SyntaxResult<bool> {
        let argument = self.argument()?;

        let is_signed = matches!(
            self.operator()?,
            JsUnaryOperator::Plus | JsUnaryOperator::Minus
        );

        let is_numeric_literal = matches!(
            argument,
            AnyJsExpression::AnyJsLiteralExpression(
                AnyJsLiteralExpression::JsNumberLiteralExpression(_)
            )
        );

        Ok(is_signed && is_numeric_literal)
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum JsPreUpdateOperator {
    /// `++`
    Increment,
    /// `--`
    Decrement,
}

impl JsPreUpdateOperator {
    pub const fn precedence(&self) -> OperatorPrecedence {
        OperatorPrecedence::Unary
    }
}

impl JsPreUpdateExpression {
    pub fn operator(&self) -> SyntaxResult<JsPreUpdateOperator> {
        let operator = self.operator_token()?;

        Ok(match operator.kind() {
            T![++] => JsPreUpdateOperator::Increment,
            T![--] => JsPreUpdateOperator::Decrement,
            _ => unreachable!(),
        })
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum JsPostUpdateOperator {
    /// `++`
    Increment,
    /// `--`
    Decrement,
}

impl JsPostUpdateOperator {
    pub const fn precedence(&self) -> OperatorPrecedence {
        OperatorPrecedence::Unary
    }
}

impl JsPostUpdateExpression {
    pub fn operator(&self) -> SyntaxResult<JsPostUpdateOperator> {
        let operator = self.operator_token()?;

        Ok(match operator.kind() {
            T![++] => JsPostUpdateOperator::Increment,
            T![--] => JsPostUpdateOperator::Decrement,
            _ => unreachable!(),
        })
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum JsAssignmentOperator {
    Assign,
    AddAssign,
    SubtractAssign,
    TimesAssign,
    SlashAssign,
    RemainderAssign,
    ExponentAssign,
    LeftShiftAssign,
    RightShiftAssign,
    UnsignedRightShiftAssign,
    BitwiseAndAssign,
    BitwiseOrAssign,
    BitwiseXorAssign,
    LogicalAndAssign,
    LogicalOrAssign,
    NullishCoalescingAssign,
}

impl JsAssignmentExpression {
    pub fn operator(&self) -> SyntaxResult<JsAssignmentOperator> {
        let operator = match self.operator_token()?.kind() {
            T![=] => JsAssignmentOperator::Assign,
            T![+=] => JsAssignmentOperator::AddAssign,
            T![-=] => JsAssignmentOperator::SubtractAssign,
            T![*=] => JsAssignmentOperator::TimesAssign,
            T![/=] => JsAssignmentOperator::SlashAssign,
            T![%=] => JsAssignmentOperator::RemainderAssign,
            T![**=] => JsAssignmentOperator::ExponentAssign,
            T![>>=] => JsAssignmentOperator::LeftShiftAssign,
            T![<<=] => JsAssignmentOperator::RightShiftAssign,
            T![>>>=] => JsAssignmentOperator::UnsignedRightShiftAssign,
            T![&=] => JsAssignmentOperator::BitwiseAndAssign,
            T![|=] => JsAssignmentOperator::BitwiseOrAssign,
            T![^=] => JsAssignmentOperator::BitwiseXorAssign,
            T![&&=] => JsAssignmentOperator::LogicalAndAssign,
            T![||=] => JsAssignmentOperator::LogicalOrAssign,
            T![??=] => JsAssignmentOperator::NullishCoalescingAssign,
            _ => unreachable!(),
        };

        Ok(operator)
    }
}

impl JsArrayExpression {
    pub fn has_trailing_comma(&self) -> bool {
        self.elements().trailing_separator().is_some()
    }
}

impl JsObjectExpression {
    pub fn has_trailing_comma(&self) -> bool {
        self.members().trailing_separator().is_some()
    }

    pub fn is_empty(&self) -> bool {
        self.members().is_empty()
    }

    /// Returns the first member with the given name.
    ///
    /// Names are resolved by [`AnyJsObjectMember::name`], so computed members only match when
    /// their name is a literal.
    pub fn find_member(&self, name: &str) -> Option<AnyJsObjectMember> {
        self.members().iter().flatten().find(|member| {
            member
                .name()
                .is_some_and(|member_name| member_name.text() == name)
        })
    }
}

impl JsNumberLiteralExpression {
    /// ## Examples
    ///
    /// ```
    /// use biome_js_factory::make;
    ///
    /// let number = make::js_number_literal_expression(make::js_number_literal("1.23")
    ///     .with_trailing_space());
    /// assert_eq!(number.as_number().unwrap(), 1.23);
    /// ```
    pub fn as_number(&self) -> Option<f64> {
        parse_js_number(self.value_token().unwrap().text_trimmed())
    }
}

impl JsStringLiteralExpression {
    /// Get the inner text of a string not including the quotes
    ///
    /// ## Examples
    ///
    /// ```
    /// use biome_js_factory::make;
    ///
    ///let string = make::js_string_literal_expression(make::js_string_literal("foo")
    ///     .with_leading_space());
    /// assert_eq!(string.inner_string_text().unwrap().text(), "foo");
    /// ```
    pub fn inner_string_text(&self) -> SyntaxResult<TokenText> {
        Ok(inner_string_text(&self.value_token()?))
    }
}

impl JsTemplateExpression {
    /// Returns true if `self` is a template expression without a tag and without template elements.
    ///
    /// # Examples
    ///
    /// ```
    /// use biome_js_factory::make;
    /// use biome_js_syntax::{AnyJsExpression, AnyJsTemplateElement, JsSyntaxKind, JsSyntaxToken};
    /// use std::iter;
    ///
    /// let tick = make::token(JsSyntaxKind::BACKTICK);
    /// let empty_str = make::js_template_expression(
    ///     tick.clone(),
    ///     make::js_template_element_list([]),
    ///     tick.clone(),
    /// ).build();
    ///
    /// let chunk = AnyJsTemplateElement::JsTemplateChunkElement(
    ///     make::js_template_chunk_element(
    ///         JsSyntaxToken::new_detached(JsSyntaxKind::TEMPLATE_CHUNK, "text", [], [])
    ///     )
    /// );
    /// let constant_str = make::js_template_expression(
    ///     tick.clone(),
    ///     make::js_template_element_list([chunk.clone()]),
    ///     tick.clone(),
    /// ).build();
    ///
    /// let constant_str2 = make::js_template_expression(
    ///     tick.clone(),
    ///     make::js_template_element_list([chunk.clone(), chunk]),
    ///     tick.clone(),
    /// ).build();
    ///
    /// let template_elt = AnyJsTemplateElement::JsTemplateElement(
    ///     make::js_template_element(
    ///         JsSyntaxToken::new_detached(JsSyntaxKind::DOLLAR_CURLY, "${", [], []),
    ///         AnyJsExpression::JsIdentifierExpression(
    ///             make::js_identifier_expression(
    ///                 make::js_reference_identifier(make::ident("var")),
    ///             ),
    ///         ),
    ///         make::token(JsSyntaxKind::R_CURLY),
    ///     )
    /// );
    /// let template_str = make::js_template_expression(
    ///     tick.clone(),
    ///     make::js_template_element_list([template_elt]),
    ///     tick,
    /// ).build();
    ///
    /// assert!(empty_str.is_constant());
    /// assert!(constant_str.is_constant());
    /// assert!(constant_str2.is_constant());
    /// assert!(!template_str.is_constant());
    /// ```
    ///
    pub fn is_constant(&self) -> bool {
        self.tag().is_none()
            && self
                .elements()
                .into_iter()
                .all(|e| JsTemplateChunkElement::can_cast(e.syntax().kind()))
    }

    /// The string chunks of the template. aka:
    /// `foo ${bar} foo` breaks down into:
    /// `QUASIS ELEMENT{EXPR} QUASIS`
    pub fn quasis(&self) -> impl Iterator<Item = JsSyntaxToken> + use<> {
        self.syntax()
            .children_with_tokens()
            .filter_map(NodeOrToken::into_token)
            .filter(|t| t.kind() == JsSyntaxKind::TEMPLATE_CHUNK)
    }

    pub fn template_range(&self) -> Option<TextRange> {
        let start = self
            .syntax()
            .children_with_tokens()
            .filter_map(|x| x.into_token())
            .find(|tok| tok.kind() == JsSyntaxKind::BACKTICK)?;
        Some(TextRange::new(
            start.text_range().start(),
            self.syntax().text_range_with_trivia().end(),
        ))
    }

    pub fn is_test_each_pattern(&self) -> bool {
        self.is_test_each_pattern_callee() && self.is_test_each_pattern_elements()
    }

    /// Checks if this expression contains a test.each pattern based on [`contains_a_test_each_pattern`].
    ///
    /// [`contains_a_test_each_pattern`]: crate::AnyJsExpression::contains_a_test_each_pattern
    ///
    pub fn is_test_each_pattern_callee(&self) -> bool {
        if let Some(tag) = self.tag() {
            tag.contains_a_test_each_pattern()
        } else {
            false
        }
    }

    fn is_test_each_pattern_elements(&self) -> bool {
        let mut iter = self.elements().into_iter();

        // the table must have a header as JsTemplateChunkElement
        // e.g. a | b | expected
        if !matches!(
            iter.next(),
            Some(AnyJsTemplateElement::JsTemplateChunkElement(_))
        ) {
            return false;
        }

        // Guarding against skipped token trivia on elements that we remove.
        // Because that would result in the skipped token trivia being emitted before the template.
        for element in self.elements() {
            if let AnyJsTemplateElement::JsTemplateChunkElement(element) = element
                && let Some(leading_trivia) = element.syntax().first_leading_trivia()
                && leading_trivia.has_skipped()
            {
                return false;
            }
        }

        true
    }
}

impl JsRegexLiteralExpression {
    /// Decompose a regular expression into its pattern and flags.
    ///
    /// ```
    /// use biome_js_factory::make;
    /// use biome_js_syntax::{JsSyntaxKind, JsSyntaxToken};
    ///
    /// let token = JsSyntaxToken::new_detached(JsSyntaxKind::JS_REGEX_LITERAL, &format!("/a+/igu"), [], []);
    /// let regex = make::js_regex_literal_expression(token);
    /// let (pattern, flags) = regex.decompose().unwrap();
    /// assert_eq!(pattern.text(), "a+");
    /// assert_eq!(flags.text(), "igu");
    ///
    /// let token = JsSyntaxToken::new_detached(JsSyntaxKind::JS_REGEX_LITERAL, &format!("/a+/"), [], []);
    /// let regex = make::js_regex_literal_expression(token);
    /// let (pattern, flags) = regex.decompose().unwrap();
    /// assert_eq!(pattern.text(), "a+");
    /// assert_eq!(flags.text(), "");
    ///
    /// let token = JsSyntaxToken::new_detached(JsSyntaxKind::JS_REGEX_LITERAL, &format!("/a+"), [], []);
    /// let regex = make::js_regex_literal_expression(token);
    /// let (pattern, flags) = regex.decompose().unwrap();
    /// assert_eq!(pattern.text(), "a+");
    /// assert_eq!(flags.text(), "");
    /// ```
    pub fn decompose(&self) -> SyntaxResult<(TokenText, TokenText)> {
        let token = self.value_token()?;
        let text_trimmed = token.text_trimmed();
        let token_text = token.token_text_trimmed();
        let len = TextSize::from(text_trimmed.len() as u32);
        let Some(end_slash_pos) = text_trimmed[1..].rfind('/').map(|x| x + 1) else {
            return Ok((
                token_text
                    .clone()
                    .slice(TextRange::new(TextSize::from(1), len)),
                token_text.slice(TextRange::empty(len)),
            ));
        };
        let end_slash_pos = end_slash_pos as u32;
        let pattern = token_text.clone().slice(TextRange::new(
            TextSize::from(1),
            TextSize::from(end_slash_pos),
        ));
        let flags = token_text.slice(TextRange::new(TextSize::from(end_slash_pos + 1), len));
        Ok((pattern, flags))
    }
}

impl AnyJsAssignment {
    /// Returns the assignment target inside any parentheses, such as `a` in `((a)) = b`.
    pub fn omit_parentheses(self) -> Self {
        let first = self
            .as_js_parenthesized_assignment()
            .and_then(|assignment| assignment.assignment().ok());

        iter::successors(first, |assignment| {
            let parenthesized = assignment.as_js_parenthesized_assignment()?;
            parenthesized.assignment().ok()
        })
        .last()
        .unwrap_or(self)
    }

    /// Returns the assignment target inside any parentheses and TypeScript syntax that
    /// only affects types, such as `a` in `(a as T) = b` or `a! = b`. This is the
    /// assignment counterpart of [`AnyJsExpression::omit_type_wrappers`].
    ///
    /// Returns `None` if the syntax tree is incomplete.
    pub fn omit_type_wrappers(mut self) -> Option<Self> {
        loop {
            self = match self {
                Self::JsParenthesizedAssignment(assignment) => assignment.assignment().ok()?,
                Self::TsAsAssignment(assignment) => assignment.assignment().ok()?,
                Self::TsSatisfiesAssignment(assignment) => assignment.assignment().ok()?,
                Self::TsNonNullAssertionAssignment(assignment) => assignment.assignment().ok()?,
                Self::TsTypeAssertionAssignment(assignment) => assignment.assignment().ok()?,
                assignment => return Some(assignment),
            };
        }
    }
}

impl AnyJsExpression {
    /// Try to extract non `JsParenthesizedExpression` from `JsAnyExpression`
    pub fn omit_parentheses(self) -> Self {
        let first = self
            .as_js_parenthesized_expression()
            .and_then(|expression| expression.expression().ok());

        iter::successors(first, |expression| {
            let parenthesized = expression.as_js_parenthesized_expression()?;
            parenthesized.expression().ok()
        })
        .last()
        .unwrap_or(self)
    }

    pub fn as_any_global_identifier_expression(&self) -> Option<AnyPossibleGlobalIdentifier> {
        match self {
            Self::JsIdentifierExpression(expr) => Some(expr.clone().into()),
            Self::JsComputedMemberExpression(expr) => {
                Some(AnyJsMemberExpression::from(expr.clone()).into())
            }
            Self::JsStaticMemberExpression(expr) => {
                Some(AnyJsMemberExpression::from(expr.clone()).into())
            }
            _ => None,
        }
    }

    pub fn precedence(&self) -> SyntaxResult<OperatorPrecedence> {
        let precedence = match self {
            Self::JsSequenceExpression(_) => OperatorPrecedence::Comma,
            Self::JsYieldExpression(_) => OperatorPrecedence::Yield,
            Self::JsConditionalExpression(_) => OperatorPrecedence::Conditional,
            Self::JsAssignmentExpression(_) => OperatorPrecedence::Assignment,
            Self::JsInExpression(_)
            | Self::JsInstanceofExpression(_)
            | Self::TsAsExpression(_)
            | Self::TsSatisfiesExpression(_) => OperatorPrecedence::Relational,
            Self::JsLogicalExpression(expression) => expression.operator()?.precedence(),
            Self::JsBinaryExpression(expression) => expression.operator()?.precedence(),
            Self::TsTypeAssertionExpression(_)
            | Self::TsNonNullAssertionExpression(_)
            | Self::JsUnaryExpression(_)
            | Self::JsAwaitExpression(_) => OperatorPrecedence::Unary,
            Self::JsPostUpdateExpression(_) | Self::JsPreUpdateExpression(_) => {
                OperatorPrecedence::Update
            }
            Self::JsCallExpression(_)
            | Self::JsImportCallExpression(_)
            | Self::JsSuperExpression(_) => OperatorPrecedence::LeftHandSide,

            Self::JsNewExpression(expression) => {
                if expression.arguments().is_none() {
                    OperatorPrecedence::NewWithoutArguments
                } else {
                    OperatorPrecedence::LeftHandSide
                }
            }
            Self::JsComputedMemberExpression(_)
            | Self::JsStaticMemberExpression(_)
            | Self::JsImportMetaExpression(_)
            | Self::TsInstantiationExpression(_)
            | Self::JsNewTargetExpression(_) => OperatorPrecedence::Member,

            Self::JsThisExpression(_)
            | Self::AnyJsLiteralExpression(_)
            | Self::JsArrayExpression(_)
            | Self::JsArrowFunctionExpression(_)
            | Self::JsClassExpression(_)
            | Self::JsFunctionExpression(_)
            | Self::JsIdentifierExpression(_)
            | Self::JsObjectExpression(_)
            | Self::JsxTagExpression(_) => OperatorPrecedence::Primary,

            Self::JsTemplateExpression(template) => {
                if template.tag().is_some() {
                    OperatorPrecedence::Member
                } else {
                    OperatorPrecedence::Primary
                }
            }

            Self::JsBogusExpression(_) | Self::JsMetavariable(_) => OperatorPrecedence::lowest(),
            Self::JsParenthesizedExpression(_) => OperatorPrecedence::highest(),
        };

        Ok(precedence)
    }

    /// Return identifier if the expression is an identifier expression.
    pub fn as_js_reference_identifier(&self) -> Option<JsReferenceIdentifier> {
        self.as_js_identifier_expression()?.name().ok()
    }

    pub fn as_static_value(&self) -> Option<StaticValue> {
        match self {
            Self::AnyJsLiteralExpression(literal) => literal.as_static_value(),
            Self::JsTemplateExpression(template) => {
                let element_list = template.elements();
                if element_list.len() == 0 {
                    let range = template
                        .l_tick_token()
                        .ok()?
                        .text_trimmed_range()
                        .add_start(1.into());
                    return Some(StaticValue::EmptyString(range));
                }
                if element_list.len() > 1 {
                    return None;
                }
                match element_list.first()? {
                    AnyJsTemplateElement::JsTemplateChunkElement(element) => {
                        Some(StaticValue::String(element.template_chunk_token().ok()?))
                    }
                    _ => None,
                }
            }
            Self::JsIdentifierExpression(identifier) => {
                let identifier_token = identifier.name().ok()?.value_token().ok()?;
                match identifier_token.text_trimmed() {
                    UNDEFINED => Some(StaticValue::Undefined(identifier_token)),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    pub fn get_callee_object_name(&self) -> Option<JsSyntaxToken> {
        let identifier = self.get_callee_object_identifier()?;
        identifier.value_token().ok()
    }

    pub fn get_callee_object_identifier(&self) -> Option<JsReferenceIdentifier> {
        match self {
            Self::JsStaticMemberExpression(node) => {
                let member = node.object().ok()?;
                member.as_js_identifier_expression()?.name().ok()
            }
            Self::JsTemplateExpression(node) => {
                let tag = node.tag()?;
                let tag = tag.as_js_static_member_expression()?;
                let member = tag.object().ok()?;
                member.as_js_identifier_expression()?.name().ok()
            }
            Self::JsIdentifierExpression(node) => node.name().ok(),
            _ => None,
        }
    }

    pub fn get_callee_member_name(&self) -> Option<JsSyntaxToken> {
        match self {
            Self::JsStaticMemberExpression(node) => {
                let member = node.member().ok()?;
                let member = member.as_js_name()?;
                member.value_token().ok()
            }
            Self::JsTemplateExpression(node) => {
                let tag = node.tag()?;
                let tag = tag.as_js_static_member_expression()?;
                let member = tag.member().ok()?;
                let member = member.as_js_name()?;
                member.value_token().ok()
            }
            Self::JsIdentifierExpression(node) => node.name().ok()?.value_token().ok(),
            _ => None,
        }
    }

    /// This function checks if a call expressions has one of the following members:
    ///
    /// - `it.(only|skip|fixme|todo|fails|failing|concurrent|sequential)`
    /// - `it.(only|skip|fixme|todo|fails|failing|concurrent|sequential).(only|skip|fixme|todo|fails|failing|concurrent|sequential)`
    /// - `test.(only|skip|fixme|todo|fails|failing|concurrent|sequential)`
    /// - `test.(only|skip|fixme|todo|fails|failing|concurrent|sequential).(only|skip|fixme|todo|fails|failing|concurrent|sequential)`
    /// - `describe.(only|skip|fixme|todo|shuffle|concurrent|sequential)`
    /// - `describe.(only|skip|fixme|todo|shuffle|concurrent|sequential).(only|skip|fixme|todo|shuffle|concurrent|sequential)`
    /// - `suite.(only|skip|fixme|todo|shuffle|concurrent|sequential)`
    /// - `suite.(only|skip|fixme|todo|shuffle|concurrent|sequential).(only|skip|fixme|todo|shuffle|concurrent|sequential)`
    /// - `test.step`
    /// - `test.step.(skip|fixme)`
    /// - `test.describe`
    /// - `test.describe.(only|skip|fixme)`
    /// - `test.describe.(parallel|serial)`
    /// - `test.describe.(parallel|serial).(only|skip|fixme)`
    /// - `test.suite`
    /// - `test.suite.(only|skip|fixme)`
    /// - `test.suite.(parallel|serial)`
    /// - `test.suite.(parallel|serial).(only|skip|fixme)`
    /// - `skip`
    /// - `xit`
    /// - `xdescribe`
    /// - `xtest`
    /// - `xsuite`
    /// - `fit`
    /// - `fdescribe`
    /// - `ftest`
    /// - `fsuite`
    /// - `Deno.test`
    ///
    /// Elements within parentheses `()` can be any of the listed options separated by `|`.
    ///
    /// Implementation first collects the tokens of callee names
    /// and checks if they match any of the listed options via the tries data structure described in this [article].
    ///
    /// [article]: https://craftinginterpreters.com/scanning-on-demand.html#tries-and-state-machines
    pub fn contains_a_test_pattern(&self) -> bool {
        callee_names(self.clone()).is_some_and(|names| {
            let names: SmallVec<[_; 5]> = names.iter().rev().map(TokenText::text).collect();
            is_test_pattern(&names)
        })
    }

    /// Checks if this expression contains a test.each pattern.
    ///
    /// A valid test.each pattern must:
    /// - Start with a valid test pattern (see [`contains_a_test_pattern`])
    /// - End with `.each`, `.for`, or `.prop`
    ///
    /// `.prop` is [`@fast-check/vitest`](https://github.com/dubzzz/fast-check/tree/main/packages/vitest)'s
    /// property-based-testing counterpart to `.each`: it also takes a table
    /// (of arbitraries) and is itself called with the test name and callback.
    ///
    /// ## Examples
    ///
    /// - `test.each`
    /// - `describe.each`
    /// - `suite.each`
    /// - `it.each`
    /// - `test.only.each`
    /// - `describe.skip.each`
    /// - `suite.skip.each`
    /// - `it.concurrent.each`
    /// - `test.prop`
    ///
    /// [`contains_a_test_pattern`]:  crate::AnyJsExpression::contains_a_test_pattern
    ///
    pub fn contains_a_test_each_pattern(&self) -> bool {
        let Self::JsStaticMemberExpression(member_expression) = self else {
            return false;
        };

        if matches!(member_expression.object(), Ok(rest) if !rest.contains_a_test_pattern()) {
            return false;
        }

        match member_expression.member().ok() {
            Some(AnyJsName::JsName(name)) => {
                if let Some(token) = name
                    .value_token()
                    .ok()
                    .map(|token| token.token_text_trimmed())
                {
                    return matches!(token.text(), "each" | "for" | "prop");
                }

                false
            }
            _ => false,
        }
    }

    /// Checks whether the current function call is:
    /// - `describe` or `suite`
    pub fn contains_describe_call(&self) -> bool {
        callee_names(self.clone()).is_some_and(|members| {
            members
                .first()
                .is_some_and(|member| matches!(member.text(), "describe" | "suite"))
        })
    }

    /// Checks whether the current function call is a test body context:
    /// - `it` and `test` calls accepted by [`contains_a_test_pattern`], such as
    ///   `it.only` or `test.concurrent`
    /// - `it.each` and `test.each` table test calls accepted by
    ///   [`contains_a_test_each_pattern`], such as `test.concurrent.each`
    /// - [`Deno.test`](https://docs.deno.com/runtime/manual/basics/testing/)
    /// - [`waitFor`](https://testing-library.com/docs/dom-testing-library/api-async/#waitfor)
    ///
    /// [`contains_a_test_pattern`]: crate::AnyJsExpression::contains_a_test_pattern
    /// [`contains_a_test_each_pattern`]: crate::AnyJsExpression::contains_a_test_each_pattern
    pub fn contains_it_call(&self) -> bool {
        let Some(members) = callee_names(self.clone()) else {
            return false;
        };
        let mut members = members.iter().rev();
        let first = members.next().map(TokenText::text);
        let second = members.next().map(TokenText::text);

        match first {
            Some("test" | "it") => {
                self.contains_a_test_pattern() || self.contains_a_test_each_pattern()
            }
            Some("waitFor") => true,
            Some("Deno") => matches!(second, Some("test")),
            _ => false,
        }
    }

    /// Returns the identifier that this callee starts with, if the callee is a
    /// test body context whenever that identifier is another name for `test`.
    ///
    /// A test function can have any name, for example when `test.extend()`
    /// creates it. This method accepts the same members after that name as
    /// [`contains_it_call`] accepts after `test`. The caller decides whether
    /// the returned identifier refers to a test function.
    ///
    /// ## Examples
    ///
    /// ```javascript
    /// myTest -> Some(`myTest`)
    /// myTest.skip.each -> Some(`myTest`)
    /// myTest.beforeEach -> None
    /// ```
    ///
    /// [`contains_it_call`]: crate::AnyJsExpression::contains_it_call
    pub fn to_it_call_alias(&self) -> Option<JsReferenceIdentifier> {
        let names = callee_names(self.clone())?;
        let (_, members) = names.split_last()?;
        let names: SmallVec<[_; 5]> = iter::once("test")
            .chain(members.iter().rev().map(TokenText::text))
            .collect();

        let is_test_each_pattern = || {
            matches!(self, Self::JsStaticMemberExpression(_))
                && matches!(
                    names.split_last(),
                    Some((&("each" | "for" | "prop"), rest)) if is_test_pattern(rest)
                )
        };
        if !is_test_pattern(&names) && !is_test_each_pattern() {
            return None;
        }

        let mut current = self.clone();
        loop {
            current = match current {
                Self::JsIdentifierExpression(identifier) => return identifier.name().ok(),
                Self::JsStaticMemberExpression(member) => member.object().ok()?,
                Self::JsComputedMemberExpression(member) => member.object().ok()?,
                _ => return None,
            };
        }
    }

    /// Checks whether the current expression contains a focused test pattern.
    ///
    /// This method detects any of the following focused test patterns:
    /// - `describe.only`, `it.only`, `test.only`, `suite.only`
    /// - `fdescribe`, `fit`, `ftest`, `fsuite`
    /// - `test.concurrent.only`
    /// - `it.concurrent.only`
    ///
    /// ## Examples
    ///
    /// ```javascript
    /// describe.only() // returns true
    /// test.only() // returns true
    /// fdescribe() // returns true
    /// fit() // returns true
    /// describe() // returns false
    /// test() // returns false
    /// ```
    pub fn contains_focused_test(&self) -> SyntaxResult<bool> {
        let Some(members) = callee_names(self.clone()) else {
            return Ok(false);
        };
        let mut members = members.iter();

        let first = members.next();
        let second = members.next();

        // Jasmine / Angular focused test patterns (f prepended)
        let is_direct_call = self
            .clone()
            .omit_parentheses()
            .as_js_identifier_expression()
            .is_some();
        if let Some(token) = &first {
            let name = token.text();
            if matches!(name, "fdescribe" | "fit" | "ftest" | "fsuite")
                && second.is_none()
                && is_direct_call
            {
                return Ok(true);
            }
        }

        // Handle cases with .only
        if let (Some(first_token), Some(second_token)) = (&first, &second) {
            // Check for direct .only pattern: test.only, it.only, describe.only, suite.only
            if first_token.text() == "only"
                && matches!(second_token.text(), "test" | "it" | "describe" | "suite")
            {
                return Ok(true);
            }

            // Check for concurrent.only pattern: test.concurrent.only
            if first_token.text() == "only"
                && second_token.text() == "concurrent"
                && let Some(third_token) = members.next()
                && matches!(third_token.text(), "test" | "it")
            {
                return Ok(true);
            }
        }

        Ok(false)
    }

    /// Checks if the expression represents a test.only.each() pattern.
    ///
    /// This method detects patterns like:
    /// - `test.only.each`
    /// - `describe.only.each`
    /// - `suite.only.each`
    /// - `it.only.each`
    ///
    /// ## Examples
    ///
    /// ```javascript
    /// test.only.each // returns true
    /// describe.only.each // returns true
    /// test.each // returns false
    /// ```
    pub fn contains_only_each_pattern(&self) -> SyntaxResult<bool> {
        let Some(members) = callee_names(self.clone()) else {
            return Ok(false);
        };
        let mut members = members.iter();

        let first = members.next();
        let second = members.next();
        let third = members.next();

        if let (Some(first_token), Some(second_token), Some(third_token)) =
            (&first, &second, &third)
        {
            // The innermost token must be "each"
            if first_token.text() != "each" {
                return Ok(false);
            }

            // The second token must be "only"
            if second_token.text() != "only" {
                return Ok(false);
            }

            // The third token could be a test function or "concurrent"
            if matches!(
                third_token.text(),
                "test"
                    | "it"
                    | "describe"
                    | "suite"
                    | "xtest"
                    | "xit"
                    | "xdescribe"
                    | "xsuite"
                    | "ftest"
                    | "fit"
                    | "fdescribe"
                    | "fsuite"
            ) {
                return Ok(true);
            }

            // Check for "test.concurrent.only.each" pattern
            if third_token.text() == "concurrent"
                && let Some(fourth_token) = members.next()
                && matches!(
                    fourth_token.text(),
                    "test" | "it" | "xtest" | "xit" | "ftest" | "fit"
                )
            {
                return Ok(true);
            }
        }

        Ok(false)
    }

    /// Checks whether the current called is named:
    /// - `expect`
    /// - `assert`
    /// - `assertEquals`
    pub fn to_assertion_call(&self) -> Option<TokenText> {
        let members = callee_names(self.clone())?;

        let (first, second) = match members.as_slice() {
            [first] => (first, None),
            [second, first, ..] => (first, Some(second)),
            [] => return None,
        };

        if first.text() == "assert" {
            if second.is_some() {
                Some(first.clone())
            } else {
                None
            }
        } else if matches!(first.text(), "expect" | "assertEquals") {
            Some(first.clone())
        } else {
            None
        }
    }

    /// Determining if an expression is literal
    /// - Any literal: 1, true, null, etc
    /// - Static template literals: `foo`
    /// - Negative numeric literal: -1
    /// - Parenthesized expression: (1)
    ///
    /// ## Example
    ///
    /// ```
    /// use biome_js_factory::make;
    /// use biome_js_syntax::{
    ///     AnyJsExpression, AnyJsLiteralExpression, AnyJsTemplateElement, JsSyntaxToken, JsUnaryOperator, T
    /// };
    ///
    /// // Any literal: 1, true, null, etc
    /// let number_literal = AnyJsExpression::AnyJsLiteralExpression(
    ///     AnyJsLiteralExpression::from(make::js_number_literal_expression(make::js_number_literal("1")))
    /// );
    /// assert_eq!(number_literal.is_literal_expression(), true);
    ///
    /// // Static template literals: `foo`
    /// let template = AnyJsExpression::JsTemplateExpression(
    ///     make::js_template_expression(
    ///         make::token(T!['`']),
    ///         make::js_template_element_list(
    ///             vec![
    ///                 AnyJsTemplateElement::from(make::js_template_chunk_element(
    ///                     make::js_template_chunk("foo"),
    ///                 ))
    ///             ]
    ///         ),
    ///         make::token(T!['`']),
    ///     )
    ///     .build()
    /// );
    /// assert_eq!(template.is_literal_expression(), true);
    ///
    /// // Negative numeric literal: -1
    /// let negative_numeric_literal = AnyJsExpression::JsUnaryExpression(
    ///     make::js_unary_expression(make::token(T![-]), number_literal.clone())
    /// );
    /// assert_eq!(negative_numeric_literal.is_literal_expression(), true);
    ///
    /// // Parenthesized expression: (1)
    /// let parenthesized = AnyJsExpression::JsParenthesizedExpression(
    ///     make::js_parenthesized_expression(make::token(T!['(']), number_literal, make::token(T![')']))
    /// );
    /// assert_eq!(parenthesized.is_literal_expression(), true);
    /// ```
    pub fn is_literal_expression(&self) -> bool {
        match self {
            // Any literal: 1, true, null, etc
            Self::AnyJsLiteralExpression(_) => true,

            // Static template literals: `foo`
            Self::JsTemplateExpression(template_expression) => template_expression
                .elements()
                .into_iter()
                .all(|element| element.as_js_template_chunk_element().is_some()),

            // Negative numeric literal: -1
            Self::JsUnaryExpression(unary_expression) => {
                let is_minus_operator =
                    matches!(unary_expression.operator(), Ok(JsUnaryOperator::Minus));
                let is_number_expression = matches!(
                    unary_expression.argument(),
                    Ok(Self::AnyJsLiteralExpression(
                        AnyJsLiteralExpression::JsNumberLiteralExpression(_)
                    ))
                );

                is_minus_operator && is_number_expression
            }

            // Parenthesized expression: (1)
            Self::JsParenthesizedExpression(parenthesized_expression) => parenthesized_expression
                .expression()
                .is_ok_and(|expression| expression.is_literal_expression()),

            _ => false,
        }
    }

    pub fn has_trivially_inferrable_type(&self) -> bool {
        match self {
            Self::AnyJsLiteralExpression(_) => true,
            Self::JsTemplateExpression(tpl_expr) => tpl_expr.tag().is_none(),
            Self::JsUnaryExpression(unary_exp) => {
                let kind = unary_exp.operator_token().map(|t| t.kind());
                matches!(
                    kind,
                    Ok(JsSyntaxKind::BANG
                        | JsSyntaxKind::MINUS
                        | JsSyntaxKind::PLUS
                        | JsSyntaxKind::VOID_KW)
                )
            }
            _ => false,
        }
    }

    /// Removes parentheses and the TypeScript syntax that only affects types: `as`,
    /// `satisfies`, `<T>value`, `value!`, and `value<T>`.
    ///
    /// The returned expression evaluates to the same value as `self`, with the same side
    /// effects. Use [`Self::inner_expression`] to also look through sequence expressions.
    ///
    /// Returns `None` if the syntax tree is incomplete.
    pub fn omit_type_wrappers(mut self) -> Option<Self> {
        loop {
            self = match self {
                Self::JsParenthesizedExpression(expression) => expression.expression().ok()?,
                Self::TsAsExpression(expression) => expression.expression().ok()?,
                Self::TsSatisfiesExpression(expression) => expression.expression().ok()?,
                Self::TsNonNullAssertionExpression(expression) => expression.expression().ok()?,
                Self::TsTypeAssertionExpression(expression) => expression.expression().ok()?,
                Self::TsInstantiationExpression(expression) => expression.expression().ok()?,
                expression => return Some(expression),
            };
        }
    }

    /// Removes the non-null assertions (`!`) around the expression, but keeps parentheses.
    ///
    /// Returns `None` if the syntax tree is incomplete.
    pub fn omit_non_null_assertions(mut self) -> Option<Self> {
        while let Self::TsNonNullAssertionExpression(assertion) = self {
            self = assertion.expression().ok()?;
        }
        Some(self)
    }

    /// Returns the expression that produces the value of `self`, looking through everything
    /// that [`Self::omit_type_wrappers`] removes and through sequence expressions.
    ///
    /// A sequence expression evaluates to its last expression, so `(a, b)` returns `b`. The
    /// expressions before the last one still run and can have side effects, so the result
    /// isn't a safe replacement for `self` in a code fix.
    ///
    /// Returns `None` if the syntax tree is incomplete.
    pub fn inner_expression(&self) -> Option<Self> {
        let mut expression = self.clone();
        loop {
            expression = match expression.omit_type_wrappers()? {
                Self::JsSequenceExpression(sequence) => sequence.right().ok()?,
                expression => return Some(expression),
            };
        }
    }

    /// Returns the outermost expression, ignoring any parenthesized expressions or type assertions.
    pub fn outer_expression(&self) -> Option<Self> {
        iter::successors(Some(self.clone()), |expression| {
            let parent = expression.syntax().parent()?;

            if !is_transparent_expression_wrapper(&parent) {
                return None;
            }

            // Only the right-hand side determines the value of a sequence expression.
            if parent.kind() == JsSyntaxKind::JS_SEQUENCE_EXPRESSION
                && !JsSequenceExpression::cast(parent.clone())
                    .and_then(|sequence| sequence.right().ok())
                    .is_some_and(|right| right.syntax() == expression.syntax())
            {
                return None;
            }

            Self::cast(parent)
        })
        .last()
    }

    pub fn is_string_literal(&self) -> bool {
        matches!(
            self,
            Self::AnyJsLiteralExpression(AnyJsLiteralExpression::JsStringLiteralExpression(_),)
        )
    }

    /// Returns `true` if this expression is, or sits on, an optional chain (`?.`).
    ///
    /// Non-member, non-call expressions return `false`.
    pub fn is_optional_chain(&self) -> bool {
        AnyJsOptionalChainExpression::cast_ref(self.syntax())
            .is_some_and(|expr| expr.is_optional_chain())
    }
}

/// Returns `true` if this node is a transparent wrapper expression.
///
/// A transparent wrapper expression wraps another expression without
/// affecting the result of the expression.
pub fn is_transparent_expression_wrapper(node: &JsSyntaxNode) -> bool {
    matches!(
        node.kind(),
        JsSyntaxKind::JS_PARENTHESIZED_EXPRESSION
            | JsSyntaxKind::JS_SEQUENCE_EXPRESSION
            | JsSyntaxKind::TS_AS_EXPRESSION
            | JsSyntaxKind::TS_SATISFIES_EXPRESSION
            | JsSyntaxKind::TS_NON_NULL_ASSERTION_EXPRESSION
            | JsSyntaxKind::TS_TYPE_ASSERTION_EXPRESSION
            | JsSyntaxKind::TS_INSTANTIATION_EXPRESSION
    )
}

/// Checks whether `names` form one of the callees that
/// [`AnyJsExpression::contains_a_test_pattern`] accepts.
///
/// `names` are in source order, so `it.only` is `["it", "only"]`.
fn is_test_pattern(names: &[&str]) -> bool {
    if names
        .iter()
        .enumerate()
        .any(|(index, current)| names.iter().skip(index + 1).any(|other| current == other))
    {
        return false;
    }

    let mut names = names.iter().copied();
    let first = names.next();
    let second = names.next();
    let third = names.next();
    let fourth = names.next();
    let fifth = names.next();

    match first {
        Some("describe" | "suite") => match second {
            None => true,
            Some("concurrent" | "sequential" | "only" | "skip" | "fixme" | "todo" | "shuffle") => {
                matches!(
                    third,
                    None | Some(
                        "concurrent"
                            | "sequential"
                            | "only"
                            | "skip"
                            | "fixme"
                            | "todo"
                            | "shuffle",
                    )
                )
            }
            _ => false,
        },
        Some("it" | "test") => match second {
            None => true,
            Some("step") => match third {
                None => true,
                Some("skip" | "fixme") => fourth.is_none(),
                _ => false,
            },
            Some(
                "concurrent" | "sequential" | "only" | "skip" | "fixme" | "todo" | "fails"
                | "failing",
            ) => matches!(
                third,
                None | Some(
                    "concurrent"
                        | "sequential"
                        | "only"
                        | "skip"
                        | "fixme"
                        | "todo"
                        | "fails"
                        | "failing",
                )
            ),
            Some("describe" | "suite") => match third {
                None => true,
                Some("only" | "skip" | "fixme") => fourth.is_none(),
                Some("parallel" | "serial") => match fourth {
                    None => true,
                    Some("only" | "skip" | "fixme") => fifth.is_none(),
                    _ => false,
                },
                _ => false,
            },
            _ => false,
        },
        Some("Deno") => match second {
            Some("test") => third.is_none(),
            _ => false,
        },
        Some(
            "skip" | "xit" | "xdescribe" | "xtest" | "fit" | "fdescribe" | "ftest" | "fsuite"
            | "xsuite",
        ) => true,
        _ => false,
    }
}

/// Returns the callee names in "top down order".
///
/// Returns `None` unless the callee is a chain of names rooted in an identifier,
/// so a callee like `/re/.test` isn't mistaken for `test`.
///
/// # Examples
///
/// ```javascript
/// it.only() -> Some([`only`, `it`])
/// /re/.test() -> None
/// ```
fn callee_names(callee: AnyJsExpression) -> Option<SmallVec<[TokenText; 5]>> {
    use AnyJsExpression::*;

    let mut names = SmallVec::new();
    let mut current = callee;
    loop {
        match current {
            JsIdentifierExpression(identifier) => {
                let name = identifier.name().ok()?.value_token().ok()?;
                names.push(name.token_text_trimmed());
                return Some(names);
            }
            JsStaticMemberExpression(member_expression) => {
                let AnyJsName::JsName(name) = member_expression.member().ok()? else {
                    return None;
                };
                names.push(name.value_token().ok()?.token_text_trimmed());
                current = member_expression.object().ok()?;
            }
            JsComputedMemberExpression(member_expression) => {
                let member = member_expression.member().ok()?;
                let string_lit = member
                    .as_any_js_literal_expression()?
                    .as_js_string_literal_expression()?;
                names.push(string_lit.inner_string_text().ok()?);
                current = member_expression.object().ok()?;
            }
            _ => return None,
        }
    }
}

impl AnyJsLiteralExpression {
    pub fn value_token(&self) -> SyntaxResult<JsSyntaxToken> {
        match self {
            Self::JsBigintLiteralExpression(expression) => expression.value_token(),
            Self::JsBooleanLiteralExpression(expression) => expression.value_token(),
            Self::JsNullLiteralExpression(expression) => expression.value_token(),
            Self::JsNumberLiteralExpression(expression) => expression.value_token(),
            Self::JsRegexLiteralExpression(expression) => expression.value_token(),
            Self::JsStringLiteralExpression(expression) => expression.value_token(),
        }
    }

    pub fn as_static_value(&self) -> Option<StaticValue> {
        match self {
            Self::JsBigintLiteralExpression(bigint) => {
                Some(StaticValue::BigInt(bigint.value_token().ok()?))
            }
            Self::JsBooleanLiteralExpression(boolean) => {
                Some(StaticValue::Boolean(boolean.value_token().ok()?))
            }
            Self::JsNullLiteralExpression(null) => {
                Some(StaticValue::Null(null.value_token().ok()?))
            }
            Self::JsNumberLiteralExpression(number) => {
                Some(StaticValue::Number(number.value_token().ok()?))
            }
            Self::JsRegexLiteralExpression(_) => None,
            Self::JsStringLiteralExpression(string) => {
                Some(StaticValue::String(string.value_token().ok()?))
            }
        }
    }
}

impl JsStaticMemberExpression {
    /// Returns `true` if this is an optional member access
    ///
    /// ```javascript
    /// a.b -> false,
    /// a?.b -> true
    /// a?.[b][c][d].e -> false
    /// ```
    pub fn is_optional(&self) -> bool {
        self.operator_token().map(|token| token.kind()) == Ok(T![?.])
    }

    /// Returns true if this member has an optional token or any member expression on the left side.
    ///
    /// ```javascript
    /// a.b -> false
    /// a?.b-> true
    /// a?.[b][c][d].e -> true
    /// ```
    pub fn is_optional_chain(&self) -> bool {
        AnyJsOptionalChainExpression::from(self.clone()).is_optional_chain()
    }
}

impl JsComputedMemberExpression {
    /// Returns `true` if this is an optional member access
    ///
    /// ```javascript
    /// a[b] -> false,
    /// a?.[b] -> true
    /// a?.b.c.d[e] -> false
    /// ```
    pub fn is_optional(&self) -> bool {
        self.optional_chain_token().is_some()
    }

    /// Returns true if this member has an optional token or any member expression on the left side.
    ///
    /// ```javascript
    /// a[b] -> false
    /// a?.[b]-> true
    /// a?.b.c.d[e] -> true
    /// ```
    pub fn is_optional_chain(&self) -> bool {
        AnyJsOptionalChainExpression::from(self.clone()).is_optional_chain()
    }
}

declare_node_union! {
    pub AnyJsComputedMember = JsComputedMemberExpression | JsComputedMemberAssignment
}

impl AnyJsComputedMember {
    pub fn object(&self) -> SyntaxResult<AnyJsExpression> {
        match self {
            Self::JsComputedMemberExpression(expression) => expression.object(),
            Self::JsComputedMemberAssignment(assignment) => assignment.object(),
        }
    }

    pub fn l_brack_token(&self) -> SyntaxResult<JsSyntaxToken> {
        match self {
            Self::JsComputedMemberExpression(expression) => expression.l_brack_token(),
            Self::JsComputedMemberAssignment(assignment) => assignment.l_brack_token(),
        }
    }

    pub fn optional_chain_token(&self) -> Option<JsSyntaxToken> {
        match self {
            Self::JsComputedMemberExpression(expression) => expression.optional_chain_token(),
            Self::JsComputedMemberAssignment(_) => None,
        }
    }

    pub fn member(&self) -> SyntaxResult<AnyJsExpression> {
        match self {
            Self::JsComputedMemberExpression(expression) => expression.member(),
            Self::JsComputedMemberAssignment(assignment) => assignment.member(),
        }
    }

    pub fn r_brack_token(&self) -> SyntaxResult<JsSyntaxToken> {
        match self {
            Self::JsComputedMemberExpression(expression) => expression.r_brack_token(),
            Self::JsComputedMemberAssignment(assignment) => assignment.r_brack_token(),
        }
    }
}

declare_node_union! {
    pub AnyJsMemberExpression = JsStaticMemberExpression | JsComputedMemberExpression
}

impl AnyJsMemberExpression {
    pub fn object(&self) -> SyntaxResult<AnyJsExpression> {
        match self {
            Self::JsStaticMemberExpression(expr) => expr.object(),
            Self::JsComputedMemberExpression(expr) => expr.object(),
        }
    }

    pub fn is_optional_chain(&self) -> bool {
        match self {
            Self::JsComputedMemberExpression(e) => e.is_optional_chain(),
            Self::JsStaticMemberExpression(e) => e.is_optional_chain(),
        }
    }

    /// Returns the member name of `self` if `self` is a static member or a computed member with a literal string.
    ///
    /// ## Examples
    ///
    /// ```
    /// use biome_js_syntax::{AnyJsExpression, AnyJsLiteralExpression, AnyJsMemberExpression, T};
    /// use biome_js_factory::make;
    ///
    /// let math_id = make::js_reference_identifier(make::ident("Math"));
    /// let math_id = make::js_identifier_expression(math_id);
    /// let pow_ident_token = make::ident("pow");
    /// let pow_name = make::js_name(pow_ident_token);
    /// let static_member = make::js_static_member_expression(math_id.clone().into(), make::token(T![.]), pow_name.into());
    /// let static_member: AnyJsMemberExpression = static_member.into();
    /// let member_name = static_member.member_name().unwrap();
    /// assert_eq!(member_name.text(), "pow");
    ///
    /// let pow_str_token = make::js_string_literal("pow");
    /// let pow_str_literal = make::js_string_literal_expression(pow_str_token.clone());
    /// let pow_str_literal = AnyJsExpression::AnyJsLiteralExpression(AnyJsLiteralExpression::from(pow_str_literal));
    /// let computed_member = make::js_computed_member_expression(math_id.into(), make::token(T!['[']), pow_str_literal, make::token(T![']'])).build();
    /// let computed_member: AnyJsMemberExpression = computed_member.into();
    /// let member_name = computed_member.member_name().unwrap();
    /// assert_eq!(member_name.text(), "pow");
    /// ```
    pub fn member_name(&self) -> Option<StaticValue> {
        let value = match self {
            Self::JsStaticMemberExpression(e) => {
                StaticValue::String(e.member().ok()?.as_js_name()?.value_token().ok()?)
            }
            Self::JsComputedMemberExpression(e) => {
                let member = e.member().ok()?.omit_parentheses();
                let result = member.as_static_value()?;
                if !matches!(result, StaticValue::String(_) | StaticValue::EmptyString(_)) {
                    return None;
                }
                result
            }
        };
        Some(value)
    }
}

declare_node_union! {
    pub AnyPossibleGlobalIdentifier = AnyJsMemberExpression | JsIdentifierExpression
}

impl AnyPossibleGlobalIdentifier {
    pub fn as_js_reference_identifier(&self) -> Option<JsReferenceIdentifier> {
        match self {
            Self::AnyJsMemberExpression(_) => None,
            Self::JsIdentifierExpression(identifier) => identifier.name().ok(),
        }
    }

    pub fn as_any_js_member_expression(&self) -> Option<AnyJsMemberExpression> {
        match self {
            Self::AnyJsMemberExpression(member_expression) => Some(member_expression.clone()),
            Self::JsIdentifierExpression(_) => None,
        }
    }
}

impl From<AnyPossibleGlobalIdentifier> for AnyJsExpression {
    fn from(value: AnyPossibleGlobalIdentifier) -> Self {
        match value {
            AnyPossibleGlobalIdentifier::AnyJsMemberExpression(node) => node.into(),
            AnyPossibleGlobalIdentifier::JsIdentifierExpression(expression) => {
                Self::JsIdentifierExpression(expression)
            }
        }
    }
}

declare_node_union! {
    pub AnyJsOptionalChainExpression = JsStaticMemberExpression | JsComputedMemberExpression | JsCallExpression
}

impl AnyJsOptionalChainExpression {
    pub fn object(&self) -> SyntaxResult<AnyJsExpression> {
        match self {
            Self::JsStaticMemberExpression(expr) => expr.object(),
            Self::JsComputedMemberExpression(expr) => expr.object(),
            Self::JsCallExpression(expr) => expr.callee(),
        }
    }

    pub fn optional_chain_token(&self) -> Option<JsSyntaxToken> {
        match self {
            Self::JsStaticMemberExpression(expr) => {
                expr.operator_token().ok().filter(|x| x.kind() == T![?.])
            }
            Self::JsComputedMemberExpression(expr) => expr.optional_chain_token(),
            Self::JsCallExpression(expr) => expr.optional_chain_token(),
        }
    }

    /// Returns `true` if this expression has an optional chain token.
    pub fn is_optional(&self) -> bool {
        self.optional_chain_token().is_some()
    }

    /// Returns `true` if this expression is a chain of at least one expression with an optional chain token.
    ///
    /// ```
    /// use biome_js_syntax::{AnyJsExpression, AnyJsLiteralExpression, AnyJsOptionalChainExpression, T};
    /// use biome_js_factory::make;
    ///
    /// let a_id = make::js_identifier_expression(make::js_reference_identifier(make::ident("a")));
    /// let b_name = make::js_name(make::ident("b"));
    /// let c_name = make::js_name(make::ident("c"));
    /// let d_name = make::js_name(make::ident("c"));
    ///
    /// // a.b?.c.d
    /// let ab = make::js_static_member_expression(a_id.into(), make::token(T![.]), b_name.into());
    /// let abc = make::js_static_member_expression(ab.clone().into(), make::token(T![?.]), c_name.into());
    /// let abcd = make::js_static_member_expression(abc.into(), make::token(T![.]), d_name.into());
    /// let abcd: AnyJsOptionalChainExpression = abcd.into();
    /// assert!(abcd.is_optional_chain());
    /// assert!(!ab.is_optional_chain());
    /// ```
    pub fn is_optional_chain(&self) -> bool {
        if self.optional_chain_token().is_some() {
            return true;
        }
        let mut current_expression = self.object();
        while let Some(member_expr) = current_expression
            .ok()
            .and_then(|expr| Self::cast(expr.into_syntax()))
        {
            if member_expr.optional_chain_token().is_some() {
                return true;
            }
            current_expression = member_expr.object();
        }
        false
    }
}

impl From<AnyJsOptionalChainExpression> for AnyJsExpression {
    fn from(node: AnyJsOptionalChainExpression) -> Self {
        match node {
            AnyJsOptionalChainExpression::JsStaticMemberExpression(expression) => expression.into(),
            AnyJsOptionalChainExpression::JsComputedMemberExpression(expression) => {
                expression.into()
            }
            AnyJsOptionalChainExpression::JsCallExpression(expression) => expression.into(),
        }
    }
}

impl AnyJsObjectMember {
    /// Returns the member name of the current node
    /// if it is a literal member name or a computed member with a literal value.
    pub fn name(&self) -> Option<TokenText> {
        Some(inner_string_text(&self.name_token()?))
    }

    /// Returns the token that holds the text of [Self::name].
    ///
    /// The token text can include the quotes around the name.
    pub fn name_token(&self) -> Option<JsSyntaxToken> {
        let name = match self {
            Self::JsGetterObjectMember(member) => member.name(),
            Self::JsMethodObjectMember(member) => member.name(),
            Self::JsPropertyObjectMember(member) => member.name(),
            Self::JsSetterObjectMember(member) => member.name(),
            Self::JsShorthandPropertyObjectMember(member) => {
                return member.name().ok()?.value_token().ok();
            }
            Self::JsBogusMember(_) | Self::JsSpread(_) | Self::JsMetavariable(_) => {
                return None;
            }
        };
        name.ok()?.name_token()
    }
}

impl AnyJsObjectMemberName {
    /// Returns the member name of the current node
    /// if it is a literal member name or a computed member with a literal value.
    ///
    /// ## Examples
    ///
    /// ```
    /// use biome_js_syntax::{AnyJsObjectMemberName, AnyJsExpression, AnyJsLiteralExpression, T};
    /// use biome_js_factory::make;
    ///
    /// let name = make::js_literal_member_name(make::ident("a"));
    /// let name = AnyJsObjectMemberName::JsLiteralMemberName(name);
    /// assert_eq!(name.name().unwrap().text(), "a");
    ///
    /// let quoted_name = make::js_literal_member_name(make::js_string_literal("a"));
    /// let quoted_name = AnyJsObjectMemberName::JsLiteralMemberName(quoted_name);
    /// assert_eq!(quoted_name.name().unwrap().text(), "a");
    ///
    /// let number_name = make::js_literal_member_name(make::js_number_literal(42));
    /// let number_name = AnyJsObjectMemberName::JsLiteralMemberName(number_name);
    /// assert_eq!(number_name.name().unwrap().text(), "42");
    ///
    /// let string_literal = make::js_string_literal_expression(make::js_string_literal("a"));
    /// let string_literal = AnyJsExpression::AnyJsLiteralExpression(AnyJsLiteralExpression::from(string_literal));
    /// let computed = make::js_computed_member_name(make::token(T!['[']), string_literal, make::token(T![']']));
    /// let computed = AnyJsObjectMemberName::JsComputedMemberName(computed);
    /// assert_eq!(computed.name().unwrap().text(), "a");
    /// ```
    pub fn name(&self) -> Option<TokenText> {
        Some(inner_string_text(&self.name_token()?))
    }

    /// Returns the token that holds the text of [Self::name].
    ///
    /// The token text can include the quotes around the name.
    pub fn name_token(&self) -> Option<JsSyntaxToken> {
        let token = match self {
            Self::JsComputedMemberName(expr) => {
                let expr = expr.expression().ok()?;
                match expr.omit_parentheses() {
                    AnyJsExpression::AnyJsLiteralExpression(expr) => expr.value_token().ok()?,
                    AnyJsExpression::JsTemplateExpression(expr) => {
                        if !expr.is_constant() {
                            return None;
                        }
                        let chunk = expr.elements().first()?;
                        let chunk = chunk.as_js_template_chunk_element()?;
                        chunk.template_chunk_token().ok()?
                    }
                    _ => return None,
                }
            }
            Self::JsLiteralMemberName(expr) => expr.value().ok()?,
            Self::JsMetavariable(_) => return None,
        };
        Some(token)
    }
}

impl AnyTsEnumMemberName {
    /// Returns the member name of the current node
    /// if it is a literal member name or a computed member with a literal value.
    ///
    /// ## Examples
    ///
    /// ```
    /// use biome_js_syntax::{AnyTsEnumMemberName, AnyJsExpression, AnyJsLiteralExpression, T};
    /// use biome_js_factory::make;
    ///
    /// let name = make::ts_literal_enum_member_name(make::ident("a"));
    /// let name = AnyTsEnumMemberName::TsLiteralEnumMemberName(name);
    /// assert_eq!(name.name().unwrap().text(), "a");
    ///
    /// let quoted_name = make::ts_literal_enum_member_name(make::js_string_literal("a"));
    /// let quoted_name = AnyTsEnumMemberName::TsLiteralEnumMemberName(quoted_name);
    /// assert_eq!(quoted_name.name().unwrap().text(), "a");
    ///
    /// let number_name = make::ts_literal_enum_member_name(make::js_number_literal(42));
    /// let number_name = AnyTsEnumMemberName::TsLiteralEnumMemberName(number_name);
    /// assert_eq!(number_name.name().unwrap().text(), "42");
    ///
    /// let string_literal = make::js_string_literal_expression(make::js_string_literal("a"));
    /// let string_literal = AnyJsExpression::AnyJsLiteralExpression(AnyJsLiteralExpression::from(string_literal));
    /// let computed = make::js_computed_member_name(make::token(T!['[']), string_literal, make::token(T![']']));
    /// let computed = AnyTsEnumMemberName::JsComputedMemberName(computed);
    /// assert_eq!(computed.name().unwrap().text(), "a");
    /// ```
    pub fn name(&self) -> Option<TokenText> {
        let token = match self {
            Self::JsComputedMemberName(expr) => {
                let expr = expr.expression().ok()?;
                match expr.omit_parentheses() {
                    AnyJsExpression::AnyJsLiteralExpression(expr) => expr.value_token().ok()?,
                    AnyJsExpression::JsTemplateExpression(expr) => {
                        if !expr.is_constant() {
                            return None;
                        }
                        let chunk = expr.elements().first()?;
                        let chunk = chunk.as_js_template_chunk_element()?;
                        chunk.template_chunk_token().ok()?
                    }
                    _ => return None,
                }
            }
            Self::TsLiteralEnumMemberName(expr) => expr.value().ok()?,
        };
        Some(inner_string_text(&token))
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum ClassMemberName {
    /// Name that is preceded in the source code by the private marker `#`.
    /// For example `class { #f(){} }`
    Private(TokenText),
    /// Name that is NOT preceded in the source code by the private marker `#`.
    /// For example `class { f(){} }`
    Public(TokenText),
}
impl ClassMemberName {
    pub fn text(&self) -> &str {
        match self {
            Self::Private(name) => name.text(),
            Self::Public(name) => name.text(),
        }
    }
}
impl From<ClassMemberName> for TokenText {
    fn from(value: ClassMemberName) -> Self {
        match value {
            ClassMemberName::Private(name) => name,
            ClassMemberName::Public(name) => name,
        }
    }
}

impl AnyJsClassMemberName {
    /// Returns the member name of the current node
    /// if it is a literal, a computed, or a private class member with a literal value.
    ///
    /// ## Examples
    ///
    /// ```
    /// use biome_js_syntax::{AnyJsClassMemberName, AnyJsExpression, AnyJsLiteralExpression, T};
    /// use biome_js_factory::make;
    ///
    /// let name = make::js_literal_member_name(make::ident("a"));
    /// let name = AnyJsClassMemberName::JsLiteralMemberName(name);
    /// assert_eq!(name.name().unwrap().text(), "a");
    ///
    /// let quoted_name = make::js_literal_member_name(make::js_string_literal("a"));
    /// let quoted_name = AnyJsClassMemberName::JsLiteralMemberName(quoted_name);
    /// assert_eq!(quoted_name.name().unwrap().text(), "a");
    ///
    /// let number_name = make::js_literal_member_name(make::js_number_literal(42));
    /// let number_name = AnyJsClassMemberName::JsLiteralMemberName(number_name);
    /// assert_eq!(number_name.name().unwrap().text(), "42");
    ///
    /// let string_literal = make::js_string_literal_expression(make::js_string_literal("a"));
    /// let string_literal = AnyJsExpression::AnyJsLiteralExpression(AnyJsLiteralExpression::from(string_literal));
    /// let computed = make::js_computed_member_name(make::token(T!['[']), string_literal, make::token(T![']']));
    /// let computed = AnyJsClassMemberName::JsComputedMemberName(computed);
    /// assert_eq!(computed.name().unwrap().text(), "a");
    /// ```
    pub fn name(&self) -> Option<ClassMemberName> {
        let token = match self {
            Self::JsComputedMemberName(expr) => {
                let expr = expr.expression().ok()?;
                match expr.omit_parentheses() {
                    AnyJsExpression::AnyJsLiteralExpression(expr) => expr.value_token().ok()?,
                    AnyJsExpression::JsTemplateExpression(expr) => {
                        if !expr.is_constant() {
                            return None;
                        }
                        let chunk = expr.elements().first()?;
                        let chunk = chunk.as_js_template_chunk_element()?;
                        chunk.template_chunk_token().ok()?
                    }
                    _ => return None,
                }
            }
            Self::JsLiteralMemberName(expr) => expr.value().ok()?,
            Self::JsPrivateClassMemberName(expr) => {
                return Some(ClassMemberName::Private(inner_string_text(
                    &expr.id_token().ok()?,
                )));
            }
            Self::JsMetavariable(_) => return None,
        };
        Some(ClassMemberName::Public(inner_string_text(&token)))
    }
}

/// Check if `expr` refers to a name that is directly referenced or indirectly via `globalThis` or `window`.
/// Returns the reference and the name.
///
/// ### Examples
///
/// ```
/// use biome_js_syntax::{AnyJsExpression, AnyJsLiteralExpression, AnyJsMemberExpression, AnyPossibleGlobalIdentifier, global_identifier, T};
/// use biome_js_factory::make;
///
/// let math_reference = make::js_reference_identifier(make::ident("Math"));
/// let math_id = make::js_identifier_expression(math_reference.clone());
/// let math_id = AnyPossibleGlobalIdentifier::from(math_id);
/// let (reference, name) = global_identifier(&math_id).unwrap();
/// assert_eq!(name.text(), "Math");
/// assert_eq!(reference, math_reference);
///
/// let global_this_reference = make::js_reference_identifier(make::ident("globalThis"));
/// let global_this_id = make::js_identifier_expression(global_this_reference.clone());
/// let global_this_id = AnyJsExpression::from(global_this_id);
///
/// let math_ident_token = make::ident("Math");
/// let math_name = make::js_name(math_ident_token);
/// let static_member = make::js_static_member_expression(global_this_id.clone().into(), make::token(T![.]), math_name.into());
/// let static_member = AnyJsExpression::from(static_member);
/// let (reference, name) = global_identifier(&static_member.as_any_global_identifier_expression().unwrap()).unwrap();
/// assert_eq!(name.text(), "Math");
/// assert_eq!(reference, global_this_reference);
/// ```
pub fn global_identifier(
    expr: &AnyPossibleGlobalIdentifier,
) -> Option<(JsReferenceIdentifier, StaticValue)> {
    if let Some(reference) = expr.as_js_reference_identifier() {
        let name = StaticValue::String(reference.value_token().ok()?);
        return Some((reference, name));
    }
    let member_expr = AnyJsMemberExpression::cast_ref(expr.syntax())?;
    let name = member_expr.member_name()?;
    let mut expr = member_expr.object().ok()?.omit_parentheses();
    while let Some(member_expr) = AnyJsMemberExpression::cast_ref(expr.syntax()) {
        if !matches!(member_expr.member_name()?.text(), GLOBAL_THIS | WINDOW) {
            return None;
        }
        expr = member_expr.object().ok()?.omit_parentheses();
    }
    if let Some(reference) = expr.as_js_reference_identifier()
        && matches!(reference.name().ok()?.text(), GLOBAL_THIS | WINDOW)
    {
        return Some((reference, name));
    }
    None
}

impl From<AnyJsMemberExpression> for AnyJsExpression {
    fn from(expression: AnyJsMemberExpression) -> Self {
        match expression {
            AnyJsMemberExpression::JsComputedMemberExpression(expr) => expr.into(),
            AnyJsMemberExpression::JsStaticMemberExpression(expr) => expr.into(),
        }
    }
}

impl JsCallExpression {
    /// Returns `true` if this is an optional member access
    ///
    /// ```javascript
    /// a() -> false,
    /// a?.() -> true
    /// a?.b() -> false
    /// ```
    pub fn is_optional(&self) -> bool {
        self.optional_chain_token().is_some()
    }

    /// Returns true if this member has an optional token or any member expression on the left side.
    ///
    /// ```javascript
    /// a() -> false
    /// a?.()-> true
    /// a?.b.c.d() -> true
    /// ```
    pub fn is_optional_chain(&self) -> bool {
        AnyJsOptionalChainExpression::from(self.clone()).is_optional_chain()
    }

    pub fn has_callee(&self, name: &str) -> bool {
        self.callee().is_ok_and(|it| {
            it.as_js_reference_identifier()
                .is_some_and(|it| it.has_name(name))
        })
    }

    /// This is a specialized function that checks if the current [call expression]
    /// resembles a call expression usually used by testing frameworks.
    ///
    /// If the [call expression] matches the criteria, a different formatting is applied.
    ///
    /// To evaluate the eligibility of a [call expression] to be a test framework like,
    /// we need to check its [callee] and its [arguments].
    ///
    /// 1. The [callee] must contain a name or a chain of names that belongs to the
    ///    test frameworks, for example: `test()`, `test.only()`, etc.
    /// 2. The [arguments] should be at least 2
    /// 3. The first argument has to be a string literal
    /// 4. The second argument can be either:
    ///    - An [arrow function expression] or [function expression] (pattern: `(name, callback, [duration])`)
    ///    - An object expression for TestOptions (pattern: `(name, options, callback)`)
    /// 5. The third argument, if present, can be:
    ///    - A number literal for timeout duration, OR
    ///    - The callback function when the second argument is TestOptions
    /// 6. Function expressions in 3-argument patterns must have zero or one parameters
    ///
    /// [call expression]: crate::JsCallExpression
    /// [callee]: crate::AnyJsExpression
    /// [arguments]: crate::JsCallArgumentList
    /// [arrow function expression]: crate::JsArrowFunctionExpression
    /// [function expression]: crate::JsFunctionExpression
    pub fn is_test_call_expression(&self) -> SyntaxResult<bool> {
        use AnyJsExpression::*;

        let callee = self.callee()?;
        let arguments = self.arguments()?;

        let mut args = arguments.args().iter();

        match (args.next(), args.next(), args.next()) {
            (Some(Ok(argument)), None, None) if arguments.args().len() == 1 => {
                if is_angular_test_wrapper(&self.clone().into())
                    && self
                        .parent::<JsCallArgumentList>()
                        .and_then(|arguments_list| arguments_list.parent::<JsCallArguments>())
                        .and_then(|arguments| arguments.parent::<Self>())
                        .is_some_and(|parent| parent.is_test_call_expression().unwrap_or(false))
                {
                    return Ok(matches!(
                        argument,
                        AnyJsCallArgument::AnyJsExpression(
                            JsArrowFunctionExpression(_) | JsFunctionExpression(_)
                        )
                    ));
                }

                if is_unit_test_set_up_callee(&callee) {
                    return Ok(argument
                        .as_any_js_expression()
                        .is_some_and(is_angular_test_wrapper));
                }

                Ok(false)
            }

            // it("description", ..)
            // it(Test.name, ..)
            (Some(Ok(AnyJsCallArgument::AnyJsExpression(_))), Some(Ok(second)), third)
                if arguments.args().len() <= 3
                    && (callee.contains_a_test_pattern()
                        || matches!(callee, AnyJsExpression::JsCallExpression(call_expression) if call_expression.callee()?.contains_a_test_each_pattern())) =>
            {
                if second
                    .as_any_js_expression()
                    .is_some_and(is_angular_test_wrapper)
                {
                    return Ok(true);
                }

                // Pattern: (name, callback, [duration])
                if matches!(
                    second,
                    AnyJsCallArgument::AnyJsExpression(
                        JsFunctionExpression(_) | JsArrowFunctionExpression(_)
                    )
                ) {
                    // Pattern: (name, callback) - no param restrictions to match Prettier
                    if arguments.args().len() == 2 {
                        return Ok(true);
                    }
                    // Pattern: (name, callback, timeout) - stricter: requires block body and ≤1 param
                    if is_function_with_block_body(&second)? {
                        return Ok(matches!(
                            third,
                            Some(Ok(AnyJsCallArgument::AnyJsExpression(
                                AnyJsLiteralExpression(
                                    self::AnyJsLiteralExpression::JsNumberLiteralExpression(_)
                                )
                            )))
                        ));
                    }
                }

                // Pattern: (name, options, callback)
                if is_object_expression(&second)
                    && let Some(Ok(third_arg)) = third
                {
                    return is_function_with_block_body(&third_arg);
                }

                Ok(false)
            }
            _ => Ok(false),
        }
    }
}

/// Note: `inject` is used in AngularJS 1.x, `async` and `fakeAsync` in
/// Angular 2+, although `async` is deprecated and replaced by `waitForAsync`
/// since Angular 12.
///
/// example: https://docs.angularjs.org/guide/unit-testing#using-beforeall-
///
/// @param {CallExpression} node
/// @returns {boolean}
///
fn is_angular_test_wrapper(expression: &AnyJsExpression) -> bool {
    use AnyJsExpression::*;
    match expression {
        JsCallExpression(call_expression) => match call_expression.callee() {
            Ok(JsIdentifierExpression(identifier)) => identifier
                .name()
                .and_then(|name| name.value_token())
                .is_ok_and(|name| {
                    matches!(
                        name.text_trimmed(),
                        "async" | "inject" | "fakeAsync" | "waitForAsync"
                    )
                }),
            _ => false,
        },
        _ => false,
    }
}

/// Tests if the callee is a `beforeEach`, `beforeAll`, `afterEach` or `afterAll` identifier
/// that is commonly used in test frameworks.
fn is_unit_test_set_up_callee(callee: &AnyJsExpression) -> bool {
    match callee {
        AnyJsExpression::JsIdentifierExpression(identifier) => identifier
            .name()
            .and_then(|name| name.value_token())
            .is_ok_and(|name| {
                matches!(
                    name.text_trimmed(),
                    "beforeEach" | "beforeAll" | "afterEach" | "afterAll"
                )
            }),
        _ => false,
    }
}

/// Checks if a call argument is a function expression or arrow function with a block body
/// and at most one parameter. Used to detect test callback functions.
fn is_function_with_block_body(arg: &AnyJsCallArgument) -> SyntaxResult<bool> {
    use AnyJsExpression::*;

    let (parameters, has_block_body) = match arg {
        AnyJsCallArgument::AnyJsExpression(JsFunctionExpression(function)) => (
            function
                .parameters()
                .map(AnyJsArrowFunctionParameters::from),
            true,
        ),
        AnyJsCallArgument::AnyJsExpression(JsArrowFunctionExpression(arrow)) => (
            arrow.parameters(),
            arrow
                .body()
                .is_ok_and(|body| matches!(body, AnyJsFunctionBody::JsFunctionBody(_))),
        ),
        _ => return Ok(false),
    };

    Ok(parameters?.len() <= 1 && has_block_body)
}

/// Checks if a call argument is an object expression literal.
/// Used to detect TestOptions arguments like `{ retry: 2 }` in Vitest.
fn is_object_expression(arg: &AnyJsCallArgument) -> bool {
    matches!(
        arg.as_any_js_expression(),
        Some(AnyJsExpression::JsObjectExpression(_))
    )
}

impl JsNewExpression {
    pub fn has_callee(&self, name: &str) -> bool {
        self.callee().is_ok_and(|it| {
            it.as_js_reference_identifier()
                .is_some_and(|it| it.has_name(name))
        })
    }
}

impl TsStringLiteralType {
    /// Get the inner text of a string not including the quotes
    ///
    /// ## Examples
    ///
    /// ```
    /// use biome_js_factory::make;
    ///
    /// let string = make::ts_string_literal_type(make::js_string_literal("foo")
    ///     .with_leading_space());
    /// assert_eq!(string.inner_string_text().unwrap().text(), "foo");
    /// ```
    pub fn inner_string_text(&self) -> SyntaxResult<TokenText> {
        Ok(inner_string_text(&self.literal_token()?))
    }
}

/// Check if the SyntaxNode is a Negate Unary Expression
/// ## Example
/// ```js
/// !x
/// ```
pub fn is_negation(node: &JsSyntaxNode) -> Option<JsUnaryExpression> {
    let unary_expr = JsUnaryExpression::cast_ref(node)?;
    if unary_expr.operator().ok()? == JsUnaryOperator::LogicalNot {
        Some(unary_expr)
    } else {
        None
    }
}

/// Check if this node is in the position of `test` slot of parent syntax node.
/// ## Example
/// ```js
/// if (!!x) {
///     ^^^ this is a boolean context
/// }
/// ```
pub fn is_in_boolean_context(node: &JsSyntaxNode) -> Option<bool> {
    let parent = node.parent()?;
    match parent.kind() {
        JsSyntaxKind::JS_IF_STATEMENT => {
            Some(parent.cast::<JsIfStatement>()?.test().ok()?.syntax() == node)
        }
        JsSyntaxKind::JS_DO_WHILE_STATEMENT => {
            Some(parent.cast::<JsDoWhileStatement>()?.test().ok()?.syntax() == node)
        }
        JsSyntaxKind::JS_WHILE_STATEMENT => {
            Some(parent.cast::<JsWhileStatement>()?.test().ok()?.syntax() == node)
        }
        JsSyntaxKind::JS_FOR_STATEMENT => {
            Some(parent.cast::<JsForStatement>()?.test()?.syntax() == node)
        }
        JsSyntaxKind::JS_CONDITIONAL_EXPRESSION => Some(
            parent
                .cast::<JsConditionalExpression>()?
                .test()
                .ok()?
                .syntax()
                == node,
        ),
        JsSyntaxKind::JS_LOGICAL_EXPRESSION => {
            let operator = parent
                .clone()
                .cast::<JsLogicalExpression>()?
                .operator()
                .ok()?;

            if matches!(
                operator,
                JsLogicalOperator::LogicalOr | JsLogicalOperator::LogicalAnd
            ) {
                is_in_boolean_context(&parent)
            } else {
                None
            }
        }
        JsSyntaxKind::JS_UNARY_EXPRESSION => {
            let unary = parent.cast::<JsUnaryExpression>()?;

            if unary.operator().ok()? == JsUnaryOperator::LogicalNot {
                Some(true)
            } else {
                None
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod test {
    use biome_js_factory::syntax::{AnyJsExpression, JsCallExpression, JsTemplateExpression};
    use biome_js_parser::JsParserOptions;
    use biome_js_parser::{parse, parse_module};
    use biome_languages::JsFileSource;
    use biome_rowan::{AstNode, AstNodeList};

    fn extract_call_expression(src: &str) -> JsCallExpression {
        let result = parse_module(src, JsParserOptions::default());
        let module = result.tree().items().first().unwrap();

        module
            .as_any_js_statement()
            .unwrap()
            .as_js_expression_statement()
            .unwrap()
            .expression()
            .unwrap()
            .as_js_call_expression()
            .unwrap()
            .clone()
    }

    fn extract_template(src: &str) -> JsTemplateExpression {
        let result = parse_module(src, JsParserOptions::default());
        let module = result.tree().items().first().unwrap();

        module
            .as_any_js_statement()
            .unwrap()
            .as_js_expression_statement()
            .unwrap()
            .expression()
            .unwrap()
            .as_js_template_expression()
            .unwrap()
            .clone()
    }

    fn extract_ts_expression(src: &str) -> AnyJsExpression {
        let result = parse(src, JsFileSource::ts(), JsParserOptions::default());
        let module = result
            .tree()
            .as_js_module()
            .unwrap()
            .items()
            .first()
            .unwrap();

        module
            .as_any_js_statement()
            .unwrap()
            .as_js_expression_statement()
            .unwrap()
            .expression()
            .unwrap()
    }

    #[test]
    fn matches_simple_call() {
        let call_expression = extract_call_expression("test();");
        assert!(call_expression.callee().unwrap().contains_a_test_pattern());

        let call_expression = extract_call_expression("it();");
        assert!(call_expression.callee().unwrap().contains_a_test_pattern());
    }

    #[test]
    fn matches_static_member_expression() {
        let call_expression = extract_call_expression("test.only();");
        assert!(call_expression.callee().unwrap().contains_a_test_pattern());
    }

    #[test]
    fn matches_static_member_expression_deep() {
        let call_expression = extract_call_expression("test.describe.parallel.only();");
        assert!(call_expression.callee().unwrap().contains_a_test_pattern());
    }

    #[test]
    fn doesnt_static_member_expression_deep() {
        let call_expression = extract_call_expression("test.describe.parallel.only.AHAHA();");
        assert!(!call_expression.callee().unwrap().contains_a_test_pattern());
    }

    #[test]
    fn matches_it_call_alias() {
        for source in [
            "myTest();",
            "myTest.only();",
            "myTest.concurrent.skip();",
            "myTest.each(table)();",
            "myTest.skip.for(table)();",
            "myTest.each`table`();",
        ] {
            let callee = match extract_call_expression(source).callee().unwrap() {
                AnyJsExpression::JsCallExpression(call) => call.callee().unwrap(),
                AnyJsExpression::JsTemplateExpression(template) => template.tag().unwrap(),
                callee => callee,
            };
            let alias = callee
                .to_it_call_alias()
                .and_then(|alias| alias.value_token().ok());
            assert_eq!(
                alias.as_ref().map(|alias| alias.text_trimmed()),
                Some("myTest"),
                "{source}"
            );
        }
    }

    #[test]
    fn doesnt_match_it_call_alias() {
        for source in [
            "myTest.beforeEach();",
            "myTest.extend();",
            "myTest.only.only();",
            "myTest.each.only();",
            "myTest().only();",
            "this.myTest();",
        ] {
            let callee = extract_call_expression(source).callee().unwrap();
            assert!(callee.to_it_call_alias().is_none(), "{source}");
        }
    }

    #[test]
    fn doesnt_test_call_expression_with_duplicates() {
        let call_expression = extract_call_expression("test.only.only.only();");
        assert!(!call_expression.callee().unwrap().contains_a_test_pattern());

        let call_expression =
            extract_call_expression("test.only.skip.fixme.concurrent.sequential.only();");
        assert!(!call_expression.callee().unwrap().contains_a_test_pattern());
    }

    #[test]
    fn matches_test_call_expression() {
        let call_expression = extract_call_expression("test.only(name, () => {});");
        assert_eq!(call_expression.is_test_call_expression(), Ok(true));

        let call_expression = extract_call_expression("test.step(name, () => {});");
        assert_eq!(call_expression.is_test_call_expression(), Ok(true));

        let call_expression = extract_call_expression("test.only(Test.name, () => {});");
        assert_eq!(call_expression.is_test_call_expression(), Ok(true));

        let call_expression =
            extract_call_expression("test.only(name = name || 'test', () => {});");
        assert_eq!(call_expression.is_test_call_expression(), Ok(true));

        let call_expression = extract_call_expression("describe.only(name, () => {});");
        assert_eq!(call_expression.is_test_call_expression(), Ok(true));

        let call_expression = extract_call_expression("describe.only(Test.name, () => {});");
        assert_eq!(call_expression.is_test_call_expression(), Ok(true));

        let call_expression =
            extract_call_expression("describe.only(name = name || 'test', () => {});");
        assert_eq!(call_expression.is_test_call_expression(), Ok(true));

        let call_expression = extract_call_expression("describe.each([])(name, () => {});");
        assert_eq!(call_expression.is_test_call_expression(), Ok(true));

        let call_expression =
            extract_call_expression("test.skip.sequential.only.todo(Test.name, () => {});");
        assert_eq!(call_expression.is_test_call_expression(), Ok(true));

        let call_expression =
            extract_call_expression("test.skip.sequential.only.todo.each([])(name, () => {});");
        assert_eq!(call_expression.is_test_call_expression(), Ok(true));

        // Positive cases for TestOptions pattern
        let call_expression = extract_call_expression("test('foo', { retry: 3 }, () => {})");
        assert_eq!(call_expression.is_test_call_expression(), Ok(true));

        let call_expression =
            extract_call_expression("describe.only('bar', { timeout: 42*1000 }, () => {})");
        assert_eq!(call_expression.is_test_call_expression(), Ok(true));

        let call_expression =
            extract_call_expression("it('bar', { timeout: 5000 }, function() {})");
        assert_eq!(call_expression.is_test_call_expression(), Ok(true));

        // Negative cases for TestOptions pattern
        let call_expression = extract_call_expression("test('foo', { retry: 3 })");
        assert_eq!(call_expression.is_test_call_expression(), Ok(false));

        let call_expression = extract_call_expression("test('foo', { retry: 3 }, 42)");
        assert_eq!(call_expression.is_test_call_expression(), Ok(false));

        let call_expression = extract_call_expression("test('foo', x => x, 1000)");
        assert_eq!(call_expression.is_test_call_expression(), Ok(false));
    }

    #[test]
    fn matches_simple_each() {
        let template = extract_template("describe.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("test.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("it.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("xdescribe.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("xtest.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("xit.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("fdescribe.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("ftest.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("fit.each``");
        assert!(template.is_test_each_pattern_callee());
    }

    #[test]
    fn matches_skip_each() {
        let template = extract_template("describe.skip.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("test.skip.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("it.skip.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("xdescribe.skip.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("xtest.skip.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("xit.skip.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("fdescribe.skip.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("ftest.skip.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("fit.skip.each``");
        assert!(template.is_test_each_pattern_callee());
    }

    #[test]
    fn matches_only_each() {
        let template = extract_template("describe.only.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("test.only.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("it.only.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("xdescribe.only.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("xtest.only.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("xit.only.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("fdescribe.only.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("ftest.only.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("fit.only.each``");
        assert!(template.is_test_each_pattern_callee());
    }

    #[test]
    fn matches_failing_each() {
        let template = extract_template("test.failing.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("it.failing.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("xtest.failing.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("xit.failing.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("ftest.failing.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("fit.failing.each``");
        assert!(template.is_test_each_pattern_callee());
    }

    #[test]
    fn matches_concurrent_each() {
        let template = extract_template("test.concurrent.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("it.concurrent.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("xtest.concurrent.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("xit.concurrent.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("ftest.concurrent.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("fit.concurrent.each``");
        assert!(template.is_test_each_pattern_callee());
    }

    #[test]
    fn matches_concurrent_only_each() {
        let template = extract_template("test.concurrent.only.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("it.concurrent.only.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("xtest.concurrent.only.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("xit.concurrent.only.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("ftest.concurrent.only.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("fit.concurrent.only.each``");
        assert!(template.is_test_each_pattern_callee());
    }

    #[test]
    fn matches_concurrent_skip_each() {
        let template = extract_template("test.concurrent.skip.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("it.concurrent.skip.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("xtest.concurrent.skip.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("xit.concurrent.skip.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("ftest.concurrent.skip.each``");
        assert!(template.is_test_each_pattern_callee());

        let template = extract_template("fit.concurrent.skip.each``");
        assert!(template.is_test_each_pattern_callee());
    }

    #[test]
    fn matches_focused_test() {
        const VALID: &[&str] = &[
            "fit('name', () => {});",
            "fdescribe('name', () => {});",
            "fit('name', () => {});",
            "describe.only('name', () => {});",
            "it.only('name', () => {});",
            "test.only('name', () => {});",
        ];
        const INVALID: &[&str] = &[
            "test('name', () => {});",
            "describe('name', () => {});",
            "it('name', () => {});",
            "foo.fit()",
            "builder.image('url').fit('max');",
            "builder.image('url').auto('format').quality(90).fit('max');",
        ];
        for valid_case in VALID {
            let call_expression = extract_call_expression(valid_case);
            assert_eq!(
                call_expression.callee().unwrap().contains_focused_test(),
                Ok(true),
                "Expected this case to be valid: {valid_case}"
            );
        }
        for invalid_case in INVALID {
            let call_expression = extract_call_expression(invalid_case);
            assert_eq!(
                call_expression.callee().unwrap().contains_focused_test(),
                Ok(false),
                "Expected this case to be invalid: {invalid_case}"
            );
        }
    }

    #[test]
    fn contains_only_each_pattern() {
        const VALID: &[&str] = &[
            "test.only.each();",
            "describe.only.each();",
            "it.only.each();",
            "test.concurrent.only.each();",
            "it.concurrent.only.each();",
        ];
        const INVALID: &[&str] = &[
            "test.each();",
            "describe.each();",
            "it.each();",
            "test.skip.each();",
            "describe.skip.each();",
            "it.skip.each();",
            "test.only();",
            "describe.only();",
        ];
        for valid_case in VALID {
            let call_expression = extract_call_expression(valid_case);
            assert_eq!(
                call_expression
                    .callee()
                    .unwrap()
                    .contains_only_each_pattern(),
                Ok(true),
                "Expected this case to be valid: {valid_case}"
            );
        }
        for invalid_case in INVALID {
            let call_expression = extract_call_expression(invalid_case);
            assert_eq!(
                call_expression
                    .callee()
                    .unwrap()
                    .contains_only_each_pattern(),
                Ok(false),
                "Expected this case to be invalid: {invalid_case}"
            );
        }
    }

    #[test]
    fn omit_type_wrappers() {
        const CASES: &[(&str, &str)] = &[
            ("a;", "a"),
            ("((a));", "a"),
            ("(a as T);", "a"),
            ("(a satisfies T);", "a"),
            ("(<T>a);", "a"),
            ("a!;", "a"),
            ("(f<string>);", "f"),
            ("((<T>(a as U)!) satisfies V);", "a"),
            ("(a as T).b;", "(a as T).b"),
            ("(a, b);", "a, b"),
            ("((a, b) as T);", "a, b"),
        ];
        for (source, expected) in CASES {
            let expression = extract_ts_expression(source).omit_type_wrappers().unwrap();
            assert_eq!(
                expression.syntax().text_trimmed(),
                *expected,
                "Unexpected result for: {source}"
            );
        }
    }

    #[test]
    fn omit_non_null_assertions() {
        const CASES: &[(&str, &str)] = &[
            ("a;", "a"),
            ("a!!;", "a"),
            ("(a!);", "(a!)"),
            ("(a?.b)!;", "(a?.b)"),
            ("a!.b;", "a!.b"),
        ];
        for (source, expected) in CASES {
            let expression = extract_ts_expression(source)
                .omit_non_null_assertions()
                .unwrap();
            assert_eq!(
                expression.syntax().text_trimmed(),
                *expected,
                "Unexpected result for: {source}"
            );
        }
    }

    #[test]
    fn assignment_omit_parentheses() {
        const CASES: &[(&str, &str)] = &[
            ("a = 1;", "a"),
            ("(a) = 1;", "a"),
            ("(((a.b))) = 1;", "a.b"),
            ("((a as T)) = 1;", "a as T"),
        ];
        for (source, expected) in CASES {
            let target = extract_ts_expression(source)
                .as_js_assignment_expression()
                .unwrap()
                .left()
                .unwrap()
                .as_any_js_assignment()
                .unwrap()
                .clone()
                .omit_parentheses();
            assert_eq!(
                target.syntax().text_trimmed(),
                *expected,
                "Unexpected result for: {source}"
            );
        }
    }

    #[test]
    fn assignment_omit_type_wrappers() {
        const CASES: &[(&str, &str)] = &[
            ("a = 1;", "a"),
            ("((a)) = 1;", "a"),
            ("(a as T) = 1;", "a"),
            ("(a satisfies T) = 1;", "a"),
            ("(<T>a) = 1;", "a"),
            ("a! = 1;", "a"),
            ("((<T>(a.b as U)!) satisfies V) = 1;", "a.b"),
            ("(a as T).b = 1;", "(a as T).b"),
        ];
        for (source, expected) in CASES {
            let target = extract_ts_expression(source)
                .as_js_assignment_expression()
                .unwrap()
                .left()
                .unwrap()
                .as_any_js_assignment()
                .unwrap()
                .clone()
                .omit_type_wrappers()
                .unwrap();
            assert_eq!(
                target.syntax().text_trimmed(),
                *expected,
                "Unexpected result for: {source}"
            );
        }
    }

    #[test]
    fn inner_expression() {
        const CASES: &[(&str, &str)] = &[
            ("a;", "a"),
            ("((a as T)!);", "a"),
            ("(f<string>);", "f"),
            ("(a, b);", "b"),
            ("((a, (b as T)) satisfies U);", "b"),
            ("(a, (b, c!));", "c"),
            ("((a, b), c).d;", "((a, b), c).d"),
        ];
        for (source, expected) in CASES {
            let expression = extract_ts_expression(source).inner_expression().unwrap();
            assert_eq!(
                expression.syntax().text_trimmed(),
                *expected,
                "Unexpected result for: {source}"
            );
        }
    }
}

declare_node_union! {
    /// Subset of expressions supported by this rule.
    ///
    /// ## Examples
    ///
    /// - `JsStringLiteralExpression` &mdash; `"5"`
    /// - `JsNumberLiteralExpression` &mdash; `5`
    /// - `JsUnaryExpression` &mdash; `+5` | `-5`
    ///
    pub AnyNumberLikeExpression = JsStringLiteralExpression | JsNumberLiteralExpression | JsUnaryExpression
}

impl AnyNumberLikeExpression {
    /// Returns the value of a number-like expression; it returns the expression
    /// text for literal expressions. However, for unary expressions, it only
    /// returns the value for signed numeric expressions.
    pub fn value(&self) -> Option<String> {
        match self {
            Self::JsStringLiteralExpression(string_literal) => {
                return Some(string_literal.inner_string_text().ok()?.to_string());
            }
            Self::JsNumberLiteralExpression(number_literal) => {
                return Some(number_literal.value_token().ok()?.to_string());
            }
            Self::JsUnaryExpression(unary_expression) => {
                if unary_expression.is_signed_numeric_literal().ok()? {
                    return Some(unary_expression.to_trimmed_string());
                }
            }
        }
        None
    }
}
