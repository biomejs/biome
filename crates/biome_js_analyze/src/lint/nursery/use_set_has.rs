use crate::{
    JsRuleAction,
    services::{embedded::EmbeddedService, semantic::Semantic},
    utils::static_number_value,
};
use biome_analyze::{
    FixKind, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_js_factory::make;
use biome_js_semantic::{Binding, SemanticModel};
use biome_js_syntax::{
    AnyJsArrayElement, AnyJsArrowFunctionParameters, AnyJsBinding, AnyJsBindingPattern,
    AnyJsCallArgument, AnyJsExpression, AnyJsObjectMember, AnyJsParameter, AnyTsName, AnyTsType,
    AnyTsVariableAnnotation, JsArrayElementList, JsArrayExpression, JsArrowFunctionExpression,
    JsCallArgumentList, JsCallArguments, JsCallExpression, JsDoWhileStatement, JsForInStatement,
    JsForOfStatement, JsForStatement, JsFormalParameter, JsFunctionBody, JsIdentifierBinding,
    JsIdentifierExpression, JsLanguage, JsParenthesizedExpression, JsReferenceIdentifier,
    JsRestParameter, JsSpread, JsStaticMemberExpression, JsSyntaxKind, JsSyntaxToken,
    JsUnaryExpression, JsUnaryOperator, JsVariableDeclarator, JsWhileStatement, T,
    binding_ext::AnyJsBindingDeclaration, global_identifier, inner_string_text,
    numbers::canonicalize_js_bigint_literal, static_value::StaticValue, unescape_js_string,
};
use biome_rowan::{
    AstNode, AstSeparatedList, BatchMutationExt, Direction, SyntaxKindSet, Text, TextRange,
    TriviaPieceKind,
};
use biome_rule_options::use_set_has::UseSetHasOptions;
use rustc_hash::FxHashSet;
use std::borrow::Cow;

declare_lint_rule! {
    /// Prefer a `Set` and its `has()` method over an array and its `includes()` method when checking whether a value is present.
    ///
    /// `includes()` searches an array one item at a time, while `has()` on a `Set` finds a value directly.
    /// The rule reports arrays that can become a `Set` when `includes()` is called more than once, or is called inside a loop or a function.
    ///
    /// The fix is unsafe because the rule can't always tell whether a value is really an array.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// const allowed = ["read", "write"];
    /// function isAllowed(permission) {
    ///     return allowed.includes(permission);
    /// }
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// const vowels = ["a", "e", "i", "o", "u"];
    /// for (const letter of word) {
    ///     if (vowels.includes(letter)) {
    ///         count++;
    ///     }
    /// }
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// const primes = [2, 3, 5, 7];
    /// console.log(`Checking ${primes.length} primes`);
    /// const hasValue = (value) => primes.includes(value);
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js
    /// const allowed = new Set(["read", "write"]);
    /// function isAllowed(permission) {
    ///     return allowed.has(permission);
    /// }
    ///
    /// // `includes()` is only called once, outside of any loop or function.
    /// const colors = ["red", "green"];
    /// const hasRed = colors.includes("red");
    ///
    /// // `push()` doesn't exist on a `Set`.
    /// const names = ["Ada", "Grace"];
    /// const isKnown = (name) => names.includes(name);
    /// names.push("Linus");
    /// ```
    ///
    /// ## Options
    ///
    /// ### `minimumItems`
    ///
    /// Default: `0`
    ///
    /// The smallest number of items an array must have before the rule reports it.
    /// When this is greater than `0`, the rule only reports arrays whose number of items is written directly in the code, such as `[1, 2, 3]`, `Array.of(1, 2, 3)`, or `new Array(3)`.
    ///
    /// ```json,options
    /// {
    ///     "options": {
    ///         "minimumItems": 5
    ///     }
    /// }
    /// ```
    ///
    /// #### Invalid
    ///
    /// ```js,expect_diagnostic,use_options
    /// const digits = [1, 2, 3, 4, 5];
    /// const isDigit = (value) => digits.includes(value);
    /// ```
    ///
    /// #### Valid
    ///
    /// ```js,use_options
    /// const small = [1, 2, 3, 4];
    /// const isSmall = (value) => small.includes(value);
    ///
    /// // The number of items isn't written in the code.
    /// const doubled = values.map((value) => value * 2);
    /// const isDoubled = (value) => doubled.includes(value);
    /// ```
    ///
    pub UseSetHas {
        version: "2.6.11",
        name: "useSetHas",
        language: "js",
        sources: &[RuleSource::EslintUnicorn("prefer-set-has").inspired()],
        recommended: false,
        fix_kind: FixKind::Unsafe,
    }
}

impl Rule for UseSetHas {
    type Query = Semantic<JsVariableDeclarator>;
    /// The `includes` and `length` member names that the fix renames to `has` and `size`.
    type State = Box<[JsSyntaxToken]>;
    type Signals = Option<Self::State>;
    type Options = UseSetHasOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let declarator = ctx.query();
        let model = ctx.model();

        let AnyJsBindingPattern::AnyJsBinding(AnyJsBinding::JsIdentifierBinding(id)) =
            declarator.id().ok()?
        else {
            return None;
        };
        let initializer = declarator
            .initializer()?
            .expression()
            .ok()?
            .omit_parentheses();
        // Only rejects other kinds of expression. Finding out whether the receiver of `slice()` or
        // `concat()` is an array can follow many variables, so that waits for the other checks.
        array_creation(&initializer, model)?;

        let minimum_items = ctx.options().minimum_items();
        if minimum_items > 0
            && known_array_length(&initializer, model).is_none_or(|length| length < minimum_items)
        {
            return None;
        }

        let binding = model.as_binding(&id);
        if binding.is_exported() {
            return None;
        }
        let mut renamed_members = Vec::new();
        let mut first_includes_call = None;
        let mut includes_call_count = 0usize;
        let mut has_other_uses = false;
        for reference in binding.all_references() {
            match ArrayUse::from_reference(&JsReferenceIdentifier::cast(reference.syntax())?)? {
                ArrayUse::Includes { call, member } => {
                    includes_call_count += 1;
                    first_includes_call.get_or_insert(call);
                    renamed_members.push(member);
                }
                ArrayUse::Length(member) => {
                    has_other_uses = true;
                    renamed_members.push(member);
                }
                ArrayUse::Iteration => has_other_uses = true,
            }
        }

        let first_includes_call = first_includes_call?;
        if has_other_uses
            && !initializer
                .as_js_array_expression()
                .is_some_and(|array| has_unique_static_items(array, model))
        {
            return None;
        }
        if includes_call_count == 1 && !runs_repeatedly(&first_includes_call, declarator) {
            return None;
        }

        let is_var = declarator.declaration()?.is_var();
        // Templates and other scripts of the same file aren't part of the semantic model, and can
        // only use variables declared outside of functions. The lookup is by name, so a variable
        // inside a function would be confused with another one of the same name.
        let name = id.name_token().ok()?;
        let is_read_elsewhere = binding
            .scope()
            .ancestors()
            .all(|scope| scope.syntax_kind() != JsSyntaxKind::JS_FUNCTION_BODY)
            && ctx
                .get_service::<EmbeddedService>()
                .is_some_and(|embedded| embedded.is_binding_read(&name));
        if is_read_elsewhere || !is_array_creation(&initializer, model) {
            return None;
        }
        // Looking for another declaration visits every variable of the scope, so it comes last.
        if is_var && is_redeclared(&binding, &id) {
            return None;
        }

        Some(renamed_members.into_boxed_slice())
    }

    fn diagnostic(ctx: &RuleContext<Self>, _state: &Self::State) -> Option<RuleDiagnostic> {
        let id = ctx.query().id().ok()?;
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                id.range(),
                markup! {
                    "This array is used to check whether it contains a value."
                },
            )
            .note(markup! {
                "The "<Emphasis>"includes()"</Emphasis>" method compares the value with every item of the array, while the "<Emphasis>"has()"</Emphasis>" method of a "<Emphasis>"Set"</Emphasis>" finds the value directly, which is faster."
            })
            .note(markup! {
                "Store the values in a "<Emphasis>"Set"</Emphasis>" and use its "<Emphasis>"has()"</Emphasis>" method instead."
            }),
        )
    }

    fn action(ctx: &RuleContext<Self>, renamed_members: &Self::State) -> Option<JsRuleAction> {
        let declarator = ctx.query();
        let model = ctx.model();

        // The fix adds references to these names, so they must not refer to local declarations.
        if model.scope(declarator.syntax()).ancestors().any(|scope| {
            ["Set", "ReadonlySet"]
                .into_iter()
                .any(|name| scope.get_binding(name).is_some())
        }) {
            return None;
        }

        // Wrapping the initializer would discard changes made inside it, such as in
        // `const array = [() => array.includes(1)]`.
        let initializer = declarator.initializer()?.expression().ok()?;
        if renamed_members.iter().any(|member| {
            initializer
                .range()
                .contains_range(member.text_trimmed_range())
        }) {
            return None;
        }

        let mut mutation = ctx.root().begin();

        if let Some(annotation) = declarator.variable_annotation() {
            let AnyTsVariableAnnotation::TsTypeAnnotation(annotation) = annotation else {
                return None;
            };
            let ty = annotation.ty().ok()?;
            let set_type = set_type_from_array_type(&ty, model)?;
            mutation.replace_node(ty, set_type);
        }

        mutation.wrap_node(initializer, |initializer| {
            AnyJsExpression::from(
                make::js_new_expression(
                    make::token(T![new]).with_trailing_trivia([(TriviaPieceKind::Whitespace, " ")]),
                    make::js_identifier_expression(make::js_reference_identifier(make::ident(
                        "Set",
                    )))
                    .into(),
                )
                .with_arguments(make::js_call_arguments(
                    make::token(T!['(']),
                    make::js_call_argument_list(
                        [AnyJsCallArgument::AnyJsExpression(initializer)],
                        [],
                    ),
                    make::token(T![')']),
                ))
                .build(),
            )
        });

        for member in renamed_members {
            let name = if member.text_trimmed() == "includes" {
                "has"
            } else {
                "size"
            };
            mutation.replace_token(member.clone(), make::ident(name));
        }

        let name = declarator
            .id()
            .ok()?
            .as_any_js_binding()?
            .as_js_identifier_binding()?
            .name_token()
            .ok()?;
        Some(JsRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            ctx.metadata().applicability(),
            markup! { "Convert "<Emphasis>{name.text_trimmed()}</Emphasis>" to a "<Emphasis>"Set"</Emphasis>"." },
            mutation,
        ))
    }
}

/// Returns `true` if the `var` variable `binding`, declared by `id`, has another declaration, such
/// as a second `var` or a parameter of the function.
///
/// A `var` belongs to the whole function even when it's written inside a block, and the parameters
/// are in the parent of the scope of the function body.
fn is_redeclared(binding: &Binding, id: &JsIdentifierBinding) -> bool {
    let Ok(name) = id.name_token() else {
        return false;
    };
    let mut scope = Some(binding.scope());
    let mut is_parameter_scope = false;
    while let Some(current) = scope {
        if current.bindings().any(|other| {
            other != *binding
                // Comparing lengths first avoids looking up most of the nodes.
                && other.range().len() == name.text_trimmed_range().len()
                && other
                    .tree_near(id.syntax())
                    .name_token()
                    .is_ok_and(|other_name| other_name.text_trimmed() == name.text_trimmed())
        }) {
            return true;
        }
        if is_parameter_scope {
            return false;
        }
        is_parameter_scope = current.syntax_kind() == JsSyntaxKind::JS_FUNCTION_BODY;
        scope = current.parent();
    }
    false
}

/// Describes how a reference to the array variable uses the array.
enum ArrayUse {
    /// `array.includes(value)`, with the `includes` member name.
    Includes {
        call: JsCallExpression,
        member: JsSyntaxToken,
    },
    /// A read of `array.length`, with the `length` member name.
    Length(JsSyntaxToken),
    /// A use that only goes over the items of the array: `for (const item of array)`,
    /// `[...array]`, `call(...array)`, or `array.forEach((item) => {})`.
    Iteration,
}

impl ArrayUse {
    /// Returns `None` if the reference uses the array in a way that doesn't work the same on a
    /// `Set`.
    fn from_reference(reference: &JsReferenceIdentifier) -> Option<Self> {
        let expression =
            omit_outer_parentheses(reference.parent::<JsIdentifierExpression>()?.into());
        let parent = expression.syntax().parent()?;

        if let Some(member) = JsStaticMemberExpression::cast_ref(&parent) {
            if member.is_optional() {
                return None;
            }
            let name = member.member().ok()?.as_js_name()?.value_token().ok()?;
            // An expression whose parent is a call expression is its callee.
            let call = omit_outer_parentheses(member.clone().into()).parent::<JsCallExpression>();
            return match name.text_trimmed() {
                "includes" => {
                    let call = call?;
                    (!call.is_optional() && single_argument(&call.arguments().ok()?).is_some())
                        .then_some(Self::Includes { call, member: name })
                }
                "length" => (!is_called_or_deleted(&member)).then_some(Self::Length(name)),
                "forEach" => {
                    let call = call?;
                    let callback = single_argument(&call.arguments().ok()?)?.omit_parentheses();
                    (!call.is_optional()
                        && callback
                            .as_js_arrow_function_expression()
                            .is_some_and(has_single_parameter))
                    .then_some(Self::Iteration)
                }
                _ => None,
            };
        }

        if let Some(for_of) = JsForOfStatement::cast_ref(&parent) {
            return (for_of.expression().ok()?.syntax() == expression.syntax())
                .then_some(Self::Iteration);
        }

        if JsSpread::can_cast(parent.kind()) {
            return SPREAD_LIST_KINDS
                .matches(parent.parent()?.kind())
                .then_some(Self::Iteration);
        }

        None
    }
}

/// Returns the outermost expression that only wraps `expression` in parentheses.
fn omit_outer_parentheses(expression: AnyJsExpression) -> AnyJsExpression {
    expression
        .syntax()
        .ancestors()
        .skip(1)
        .map_while(JsParenthesizedExpression::cast)
        .last()
        .map_or(expression, AnyJsExpression::from)
}

/// Returns `true` if `expression` creates a new array.
///
/// `slice()` and `concat()` also exist on strings, so they only count when the value they're
/// called on is itself known to be an array.
fn is_array_creation(expression: &AnyJsExpression, model: &SemanticModel) -> bool {
    let mut expression = expression.clone();
    // The initializers visited through `const` variables, to stop on circular references.
    let mut visited = FxHashSet::default();
    loop {
        let receiver = match array_creation(&expression, model) {
            Some(ArrayCreation::Array) => return true,
            Some(ArrayCreation::IfReceiverIsArray(receiver)) => receiver,
            None => return false,
        };
        let Some(receiver) = receiver.omit_type_wrappers() else {
            return false;
        };
        expression = match receiver {
            AnyJsExpression::JsIdentifierExpression(identifier) => {
                let Some(initializer) = const_initializer(&identifier, model) else {
                    return false;
                };
                let range = initializer.range();
                if !visited.insert(range) {
                    return false;
                }
                initializer.omit_parentheses()
            }
            receiver => receiver,
        };
    }
}

enum ArrayCreation {
    /// The expression creates an array.
    Array,
    /// The expression creates an array if the given receiver of `slice()` or `concat()` is an array.
    IfReceiverIsArray(AnyJsExpression),
}

fn array_creation(expression: &AnyJsExpression, model: &SemanticModel) -> Option<ArrayCreation> {
    if expression.as_js_array_expression().is_some() || array_factory(expression, model).is_some() {
        return Some(ArrayCreation::Array);
    }

    let call = expression.as_js_call_expression()?;
    // `array?.map()` can be `undefined`.
    if call.is_optional_chain() {
        return None;
    }
    let callee = call.callee().ok()?.omit_parentheses();
    let callee = callee.as_js_static_member_expression()?;
    let name = callee.member().ok()?.as_js_name()?.value_token().ok()?;
    let name = name.text_trimmed();
    if ARRAY_RETURNING_METHODS.binary_search(&name).is_ok() {
        Some(ArrayCreation::Array)
    } else if matches!(name, "slice" | "concat") {
        Some(ArrayCreation::IfReceiverIsArray(callee.object().ok()?))
    } else {
        None
    }
}

/// The built-in functions that create arrays.
enum ArrayFactory {
    /// `Array()` or `new Array()`
    Array,
    /// `Array.from()`
    From,
    /// `Array.of()`
    Of,
}

/// Returns the function and its arguments if `expression` calls one of the built-in functions
/// that create arrays.
fn array_factory(
    expression: &AnyJsExpression,
    model: &SemanticModel,
) -> Option<(ArrayFactory, Option<JsCallArguments>)> {
    let (callee, arguments) = match expression {
        AnyJsExpression::JsNewExpression(new) => {
            let callee = new.callee().ok()?.omit_parentheses();
            return is_global_array(&callee, model).then(|| (ArrayFactory::Array, new.arguments()));
        }
        AnyJsExpression::JsCallExpression(call) if !call.is_optional() => (
            call.callee().ok()?.omit_parentheses(),
            call.arguments().ok()?,
        ),
        _ => return None,
    };

    if is_global_array(&callee, model) {
        return Some((ArrayFactory::Array, Some(arguments)));
    }

    let callee = callee.as_js_static_member_expression()?;
    if callee.is_optional() || !is_global_array(&callee.object().ok()?.omit_parentheses(), model) {
        return None;
    }
    let factory = match callee
        .member()
        .ok()?
        .as_js_name()?
        .value_token()
        .ok()?
        .text_trimmed()
    {
        "from" => ArrayFactory::From,
        "of" => ArrayFactory::Of,
        _ => return None,
    };
    Some((factory, Some(arguments)))
}

/// Returns `true` if `expression` is the global `Array` identifier.
fn is_global_array(expression: &AnyJsExpression, model: &SemanticModel) -> bool {
    expression
        .as_any_global_identifier_expression()
        .and_then(|expression| global_identifier(&expression))
        .is_some_and(|(reference, name)| {
            name.text() == "Array" && model.binding(&reference).is_none()
        })
}

/// Returns the initializer of the variable that `identifier` refers to, if the variable is
/// declared with `const` and is not destructured.
fn const_initializer(
    identifier: &JsIdentifierExpression,
    model: &SemanticModel,
) -> Option<AnyJsExpression> {
    let binding = model.binding(&identifier.name().ok()?)?;
    let AnyJsBindingDeclaration::JsVariableDeclarator(declarator) =
        binding.tree_near(identifier.syntax()).declaration()?
    else {
        return None;
    };
    if !declarator.declaration()?.is_const() {
        return None;
    }
    declarator.initializer()?.expression().ok()
}

/// Returns the number of items in the array that `expression` creates, if the code states it.
fn known_array_length(expression: &AnyJsExpression, model: &SemanticModel) -> Option<u32> {
    if let AnyJsExpression::JsArrayExpression(array) = expression {
        return item_count(array);
    }

    let (factory, arguments) = array_factory(expression, model)?;
    let Some(arguments) = arguments else {
        // `new Array` without parentheses creates an empty array.
        return Some(0);
    };
    let arguments = arguments.args();
    if arguments
        .iter()
        .any(|argument| matches!(argument, Ok(AnyJsCallArgument::JsSpread(_))))
    {
        return None;
    }

    match factory {
        ArrayFactory::Of => u32::try_from(arguments.len()).ok(),
        ArrayFactory::Array => {
            if arguments.len() != 1 {
                return u32::try_from(arguments.len()).ok();
            }
            let Ok(AnyJsCallArgument::AnyJsExpression(argument)) = arguments.first()? else {
                return None;
            };
            // `Array(3)` creates an array with 3 empty slots, while `Array("a")` creates an array
            // with the single item `"a"`.
            if let Some(length) = static_number_value(&argument) {
                return array_length(length);
            }
            static_value(&argument.omit_parentheses()).map(|_| 1)
        }
        ArrayFactory::From => {
            let Ok(AnyJsCallArgument::AnyJsExpression(source)) = arguments.first()? else {
                return None;
            };
            match source.omit_parentheses() {
                AnyJsExpression::JsArrayExpression(array) => item_count(&array),
                AnyJsExpression::JsObjectExpression(object) => {
                    // `Array.from({ length: 3 })`
                    let mut members = object.members().iter();
                    let Some(Ok(AnyJsObjectMember::JsPropertyObjectMember(member))) =
                        members.next()
                    else {
                        return None;
                    };
                    if members.next().is_some() || member.name().ok()?.name()?.text() != "length" {
                        return None;
                    }
                    array_length(static_number_value(&member.value().ok()?)?)
                }
                source => {
                    // `Array.from("abc")` creates an array with one item per character.
                    let text = unescaped_string(&static_value(&source)?)?;
                    u32::try_from(text.text().chars().count()).ok()
                }
            }
        }
    }
}

/// Returns the number of items in `array`, or `None` if it contains a spread.
fn item_count(array: &JsArrayExpression) -> Option<u32> {
    let elements = array.elements();
    if elements
        .iter()
        .any(|element| matches!(element, Ok(AnyJsArrayElement::JsSpread(_))))
    {
        return None;
    }
    u32::try_from(elements.len()).ok()
}

/// Returns `value` if it is a valid array length.
fn array_length(value: f64) -> Option<u32> {
    (value.fract() == 0.0 && value >= 0.0 && value <= f64::from(u32::MAX)).then_some(value as u32)
}

/// Returns `true` if every item of `array` is a plain value written in the code, such as a
/// number or a string, and no value appears twice.
///
/// A `Set` keeps each value once, so converting an array with repeated values changes what
/// iterating over it or reading its `length` returns.
fn has_unique_static_items(array: &JsArrayExpression, model: &SemanticModel) -> bool {
    let mut items = Vec::new();
    for element in array.elements() {
        let Ok(AnyJsArrayElement::AnyJsExpression(expression)) = element else {
            return false;
        };
        let Some(item) = StaticItem::from_expression(&expression, model) else {
            return false;
        };
        items.push(item);
    }

    let mut seen = FxHashSet::default();
    items
        .iter()
        .all(|item| item.key().is_some_and(|key| seen.insert(key)))
}

/// A plain value written as an array item.
enum StaticItem {
    Number(f64),
    /// The text of a string, after processing its escape sequences.
    String(Text),
    Value(StaticValue),
}

impl StaticItem {
    fn from_expression(expression: &AnyJsExpression, model: &SemanticModel) -> Option<Self> {
        let expression = expression.clone().omit_type_wrappers()?;
        if let Some(number) = static_number_value(&expression) {
            // A `Set` stores `-0` as `0`.
            return (number != 0.0 || number.is_sign_positive()).then_some(Self::Number(number));
        }
        if let AnyJsExpression::JsIdentifierExpression(identifier) = &expression
            && model.binding(&identifier.name().ok()?).is_some()
        {
            // A local variable named `undefined`
            return None;
        }

        let value = static_value(&expression)?;
        match value {
            StaticValue::String(_) | StaticValue::EmptyString(_) => {
                unescaped_string(&value).map(Self::String)
            }
            value => Some(Self::Value(value)),
        }
    }

    /// Returns a key that is equal for two items exactly when they hold the same value.
    fn key(&self) -> Option<StaticItemKey<'_>> {
        Some(match self {
            Self::Number(number) => StaticItemKey::Number(number.to_bits()),
            Self::String(text) => StaticItemKey::String(text.text()),
            Self::Value(value) => match value {
                StaticValue::BigInt(token) => {
                    StaticItemKey::BigInt(canonicalize_js_bigint_literal(token.text_trimmed())?)
                }
                StaticValue::Boolean(token) => StaticItemKey::Boolean(token.kind() == T![true]),
                StaticValue::Null(_) => StaticItemKey::Null,
                StaticValue::Undefined(_) => StaticItemKey::Undefined,
                StaticValue::Number(_) | StaticValue::String(_) | StaticValue::EmptyString(_) => {
                    return None;
                }
            },
        })
    }
}

#[derive(Eq, Hash, PartialEq)]
enum StaticItemKey<'a> {
    Number(u64),
    String(&'a str),
    BigInt(Cow<'a, str>),
    Boolean(bool),
    Null,
    Undefined,
}

/// Returns the static value of `expression`.
///
/// A tagged template has no static value, because it evaluates to what its tag function returns.
fn static_value(expression: &AnyJsExpression) -> Option<StaticValue> {
    if let AnyJsExpression::JsTemplateExpression(template) = expression
        && template.tag().is_some()
    {
        return None;
    }
    expression.as_static_value()
}

/// Returns the text of the string `value` with its escape sequences processed.
///
/// Returns `None` if the text can't be determined reliably: line continuations and line breaks are
/// normalized by the language, and escaped surrogates can't be represented on their own.
fn unescaped_string(value: &StaticValue) -> Option<Text> {
    let token = match value {
        StaticValue::String(token) => token,
        StaticValue::EmptyString(_) => return Some(Text::new_static("")),
        _ => return None,
    };
    let text = if token.kind() == JsSyntaxKind::JS_STRING_LITERAL {
        inner_string_text(token)
    } else {
        token.token_text_trimmed()
    };
    if text.contains('\r')
        || text.contains("\\\n")
        || text.contains("\\\u{2028}")
        || text.contains("\\\u{2029}")
    {
        return None;
    }
    let is_escaped = text.contains('\\');
    let unescaped = unescape_js_string(text);
    (!is_escaped || !unescaped.text().contains('\u{fffd}')).then_some(unescaped)
}

/// Returns the only argument of a call, or `None` if there are more or if it is a spread.
fn single_argument(arguments: &JsCallArguments) -> Option<AnyJsExpression> {
    let arguments = arguments.args();
    if arguments.len() != 1 {
        return None;
    }
    match arguments.first()?.ok()? {
        AnyJsCallArgument::AnyJsExpression(argument) => Some(argument),
        AnyJsCallArgument::JsSpread(_) => None,
    }
}

/// Returns `true` if `arrow` has exactly one parameter, which is not a rest parameter.
///
/// A `forEach()` callback with more parameters receives the index and the array, which are
/// different for a `Set`.
fn has_single_parameter(arrow: &JsArrowFunctionExpression) -> bool {
    match arrow.parameters() {
        Ok(AnyJsArrowFunctionParameters::AnyJsBinding(_)) => true,
        Ok(AnyJsArrowFunctionParameters::JsParameters(parameters)) => {
            let items = parameters.items();
            items.len() == 1
                && matches!(
                    items.first(),
                    Some(Ok(AnyJsParameter::AnyJsFormalParameter(_)))
                )
        }
        Err(_) => false,
    }
}

/// Returns `true` if `member` is called or is the operand of `delete`, as in `array.length()` or
/// `delete array.length`.
fn is_called_or_deleted(member: &JsStaticMemberExpression) -> bool {
    AnyJsExpression::from(member.clone())
        .outer_expression()
        .is_some_and(|outer| {
            outer.parent::<JsCallExpression>().is_some()
                || outer
                    .parent::<JsUnaryExpression>()
                    .is_some_and(|unary| unary.operator() == Ok(JsUnaryOperator::Delete))
        })
}

/// Returns `true` if `call` is inside a loop or a function that is itself inside the scope
/// where the array is declared, so the call can run more than once.
fn runs_repeatedly(call: &JsCallExpression, declarator: &JsVariableDeclarator) -> bool {
    let Some(declaration) = declarator.declaration() else {
        return false;
    };
    let declaration_range = declaration.range();
    for ancestor in call.syntax().ancestors().skip(1) {
        if ancestor
            .text_trimmed_range()
            .contains_range(declaration_range)
        {
            return false;
        }
        if REPEATING_KINDS.matches(ancestor.kind()) {
            return true;
        }
    }
    false
}

/// Returns the `Set` type that replaces an array type annotation, or `None` if the annotation
/// isn't a plain array type, or if replacing it would remove comments.
fn set_type_from_array_type(ty: &AnyTsType, model: &SemanticModel) -> Option<AnyTsType> {
    let (name, item_type) = match ty.clone().omit_parentheses() {
        // `T[]`
        AnyTsType::TsArrayType(array) => ("Set", array.element_type().ok()?),
        // `readonly T[]`
        AnyTsType::TsTypeOperatorType(operator) => {
            if operator.operator_token().ok()?.kind() != T![readonly] {
                return None;
            }
            let AnyTsType::TsArrayType(array) = operator.ty().ok()? else {
                return None;
            };
            ("ReadonlySet", array.element_type().ok()?)
        }
        // `Array<T>` and `ReadonlyArray<T>`
        AnyTsType::TsReferenceType(reference) => {
            let AnyTsName::JsReferenceIdentifier(name) = reference.name().ok()? else {
                return None;
            };
            if model.binding(&name).is_some() {
                return None;
            }
            let name = match name.value_token().ok()?.text_trimmed() {
                "Array" => "Set",
                "ReadonlyArray" => "ReadonlySet",
                _ => return None,
            };
            let arguments = reference.type_arguments()?.ts_type_argument_list();
            if arguments.len() != 1 {
                return None;
            }
            (name, arguments.first()?.ok()?)
        }
        _ => return None,
    };

    let item_type = item_type.omit_parentheses();
    if has_comments_outside(ty, item_type.range()) {
        return None;
    }

    Some(
        make::ts_reference_type(AnyTsName::JsReferenceIdentifier(
            make::js_reference_identifier(make::ident(name)),
        ))
        .with_type_arguments(make::ts_type_arguments(
            make::token(T![<]),
            make::ts_type_argument_list([item_type.trim_trivia()?], []),
            make::token(T![>]),
        ))
        .build()
        .into(),
    )
}

/// Returns `true` if `ty` contains a comment outside of `kept_range`, so replacing `ty` would
/// remove it.
fn has_comments_outside(ty: &AnyTsType, kept_range: TextRange) -> bool {
    let range = ty.range();
    ty.syntax()
        .descendants_tokens(Direction::Next)
        .flat_map(|token| {
            token
                .leading_trivia()
                .pieces()
                .chain(token.trailing_trivia().pieces())
        })
        .any(|piece| {
            piece.is_comments()
                && range.contains_range(piece.text_range())
                && !kept_range.contains_range(piece.text_range())
        })
}

/// Methods that return a new array.
///
/// `Iterator` objects have some of these methods too, but they don't have `includes()`.
const ARRAY_RETURNING_METHODS: &[&str] = &[
    "copyWithin",
    "fill",
    "filter",
    "flat",
    "flatMap",
    "map",
    "reverse",
    "sort",
    "splice",
    "split",
    "toArray",
    "toReversed",
    "toSorted",
    "toSpliced",
    "with",
];

/// The lists in which a spread goes over the items of an iterable: array literals and the
/// arguments of calls and `new` expressions.
const SPREAD_LIST_KINDS: SyntaxKindSet<JsLanguage> =
    JsArrayElementList::KIND_SET.union(JsCallArgumentList::KIND_SET);

/// The nodes whose content can run more than once: loops, function bodies, and function
/// parameters, whose default values run on every call.
const REPEATING_KINDS: SyntaxKindSet<JsLanguage> = JsForStatement::KIND_SET
    .union(JsForInStatement::KIND_SET)
    .union(JsForOfStatement::KIND_SET)
    .union(JsWhileStatement::KIND_SET)
    .union(JsDoWhileStatement::KIND_SET)
    .union(JsFunctionBody::KIND_SET)
    .union(JsFormalParameter::KIND_SET)
    .union(JsRestParameter::KIND_SET)
    .union(JsArrowFunctionExpression::KIND_SET);

#[cfg(test)]
mod tests {
    use super::ARRAY_RETURNING_METHODS;

    #[test]
    fn array_returning_methods_are_sorted() {
        for pair in ARRAY_RETURNING_METHODS.windows(2) {
            assert!(
                pair[0] < pair[1],
                "{} must come before {}",
                pair[1],
                pair[0]
            );
        }
    }
}
