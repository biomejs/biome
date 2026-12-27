// ...

    /// Returns the guard that a runtime test of `operand`, whose subject is
    /// `subject`, applies to the object that holds the tested property, as
    /// `s.kind === "c"` applies to `s`. The tested property is `subject`
    /// itself when `subject` is a named property. When `operand` names a
    /// `const` that holds a property, the tested property is the held one, so
    /// `k === "c"` also applies to `s` after `const k = s.kind`. See
    /// [`Self::held_property`] for the declarations that hold a property. The
    /// object must be a subject other than `this` that a test may narrow.
    ///
    /// Returns `None` unless `subject` is a property, other than a private
    /// one, of a subject other than `this` that a test may narrow. Also
    /// returns `None` for a call to a type-guard function, because TypeScript
    /// never narrows `s` through `isC(s.kind)`. Only the object that holds the
    /// property narrows, so `o.a.kind` narrows `o.a` but not `o`.
    fn property_guard(
        &mut self,
        operand: &AnyJsExpression,
        subject: FlowSubjectId,
        test: FlowTest,
        positive: bool,
    ) -> Option<FlowGuard> {
        if matches!(test, FlowTest::Predicate(_)) {
            return None;
        }
        let (object, key, optional_chain, aliased) =
            match self.subjects.as_slice().get(subject as usize)? {
                FlowSubject::Member {
                    object,
                    key: key @ PropertyKey::Name(_),
                } => (
                    *object,
                    key.clone(),
                    is_optional_chain(operand),
                    self.aliases > 0,
                ),
                FlowSubject::Binding(_) => {
                    let (object, key, optional_chain) = self.held_property(operand)?;
                    (object, key, optional_chain, true)
                }
                FlowSubject::This | FlowSubject::Member { .. } => return None,
            };
        if matches!(
            self.subjects.as_slice().get(object as usize)?,
            FlowSubject::This
        ) || !self.may_test(object)
        {
            return None;
        }
        self.parents.push(object);
        Some(FlowGuard::Property {
            object,
            key,
            test,
            positive,
            optional_chain,
            aliased,
        })
    }

    /// Returns the object and the key of the property that `operand` holds
    /// when `operand` names a `const` that holds a property of a subject, as
    /// `k` holds `s.kind` after `const k = s.kind`. The returned flag tells
    /// whether the `const` reads the property through an optional chain.
    ///
    /// The accepted declarations match those through which TypeScript narrows
    /// the object of a discriminant, except where noted below. The `const` is
    /// not exported and has no type annotation, as for an aliased condition,
    /// and it is declared in one of these ways:
    ///
    /// - Its initializer is a member access whose object is a subject, as in
    ///   `const k = s.kind`, `s?.kind`, `s["kind"]`, or `t[0]`.
    /// - It is a property or an element of a destructuring pattern that the
    ///   declarator binds directly, without a default, as in
    ///   `const { kind } = s`, `const { kind: k } = s`, or `const [k] = t`,
    ///   and the declarator's initializer is a subject, as `s` or `w.s` is.
    ///   Such a `const` never reads its property through an optional chain.
    ///
    /// A rest element holds nothing. TypeScript takes `ok` in
    /// `const { ...ok } = r` as `r.ok`, although `ok` holds an object.
    ///
    /// Parentheses around the initializer don't matter. `s!.kind`, `s!`, and
    /// `s as S` are not subjects, so they hold nothing, although TypeScript
    /// accepts `s!.kind`. A chain that starts at a parenthesized optional
    /// chain, such as `(s?.a)?.kind`, holds nothing either, because a test of
    /// such a chain narrows nothing. See [`chain_receivers`]. For a pattern,
    /// the path of the property is added to the subject table, so that
    /// collection can find writes to it.
    fn held_property(
        &mut self,
        operand: &AnyJsExpression,
    ) -> Option<(FlowSubjectId, PropertyKey, bool)> {
        let AnyJsExpression::JsIdentifierExpression(identifier) = operand else {
            return None;
        };
        let binding = self.model.binding(&identifier.name().ok()?)?;
        // As for aliased conditions, TypeScript holds nothing in an
        // `export const`, and Biome also skips a `const` exported by a
        // specifier, which TypeScript accepts.
        if binding.is_exported() {
            return None;
        }
        let (declarator, key) = match binding.tree().declaration()? {
            AnyJsBindingDeclaration::JsVariableDeclarator(declarator) => (declarator, None),
            AnyJsBindingDeclaration::JsObjectBindingPatternShorthandProperty(property) => {
                if property.init().is_some() {
                    return None;
                }
                let key = identifier_key(&binding.tree().name_token().ok()?)?;
                (pattern_declarator(property.syntax())?, Some(key))
            }
            AnyJsBindingDeclaration::JsObjectBindingPatternProperty(property) => {
                if property.init().is_some() {
                    return None;
                }
                let key = member_name_key(&property.member().ok()?)?;
                (pattern_declarator(property.syntax())?, Some(key))
            }
            AnyJsBindingDeclaration::JsArrayBindingPatternElement(element) => {
                if element.init().is_some() {
                    return None;
                }
                // Holes count, so `k` holds `t[1]` in `const [, k] = t`.
                let mut siblings = element.syntax().parent()?.children();
                let mut index = 0;
                loop {
                    self.remaining = self.remaining.checked_sub(1)?;
                    if siblings.next()? == *element.syntax() {
                        break;
                    }
                    index += 1;
                }
                let key = PropertyKey::Name(Text::from(index.to_string()));
                (pattern_declarator(element.syntax())?, Some(key))
            }
            _ => return None,
        };
        let initializer = omit_parentheses(const_initializer(&declarator)?, &mut self.remaining)?;
        chain_receivers(&initializer, &mut self.remaining)?;
        match key {
            None => {
                if !matches!(
                    initializer,
                    AnyJsExpression::JsStaticMemberExpression(_)
                        | AnyJsExpression::JsComputedMemberExpression(_)
                ) {
                    return None;
                }
                let subject = subject_of(&initializer, self.model, self.subjects)?;
                let FlowSubject::Member {
                    object,
                    key: key @ PropertyKey::Name(_),
                } = self.subjects.as_slice().get(subject as usize)?
                else {
                    return None;
                };
                Some((*object, key.clone(), is_optional_chain(&initializer)))
            }
            Some(key) => {
                if !has_subject_shape(&initializer)? {
                    return None;
                }
                let object = subject_of(&initializer, self.model, self.subjects)?;
                self.subjects.intern(FlowSubject::Member {
                    object,
                    key: key.clone(),
                })?;
                Some((object, key, false))
            }
        }
    }

// ...

/// Returns the initializer of `declarator` when it declares a `const` without
/// a type annotation, which TypeScript requires of an aliased condition and of
/// a `const` that holds a property.
fn const_initializer(declarator: &JsVariableDeclarator) -> Option<AnyJsExpression> {
    if declarator.variable_annotation().is_some()
        || declarator.declaration()?.variable_kind().ok()? != JsVariableKind::Const
    {
        return None;
    }
    declarator.initializer()?.expression().ok()
}

/// Returns the variable declarator that binds the pattern containing
/// `element`, a property or an element of an object or array binding pattern.
///
/// Returns `None` when that pattern is nested in another pattern or belongs to
/// a parameter.
fn pattern_declarator(element: &JsSyntaxNode) -> Option<JsVariableDeclarator> {
    // An element's parent is its list, inside the pattern.
    JsVariableDeclarator::cast(element.grand_parent()?.parent()?)
}

/// Returns whether `expression` is part of an optional chain, as `s?.kind`
/// and `w?.s.kind` are.
fn is_optional_chain(expression: &AnyJsExpression) -> bool {
    AnyJsOptionalChainExpression::cast_ref(expression.syntax())
        .is_some_and(|chain| chain.is_optional_chain())
}

// ...

/// Returns the receivers of `operand` when it is part of an optional chain:
/// the objects and callees that the chain evaluates before `operand`,
/// outermost first, down to the object of its innermost `?.`. They are `o.f`
/// and `o` in `o?.f()`, and `a.b?.c` and `a.b`, but not `a`, in `a.b?.c.d`.
/// The chain gives `undefined` when one of them is nullish. An expression
/// outside an optional chain has none.
///
/// Parentheses end a chain, so `(o)?.v` has the receiver `(o)`, and
/// `(o?.v).w` is not part of an optional chain.
///
/// Returns `None` when the chain starts at a parenthesized optional chain, as
/// `(o?.v)?.w` and `(o?.v).w` do, and when the walk runs out of work or meets
/// missing syntax. A test of such an operand narrows nothing. TypeScript
/// narrows `o.v` there, and the paths that extend it, but not `o`, so its
/// reads through `o?.v` add `undefined` back from `o`. A read in Biome keeps
/// the narrowed type of its path, so narrowing `o.v` alone would leave that
/// `undefined` out. When the test is the truthiness of a condition,
/// TypeScript narrows `o` as well, and Biome is deliberately wider.
fn chain_receivers(
    operand: &AnyJsExpression,
    remaining: &mut usize,
) -> Option<Vec<AnyJsExpression>> {
    let mut receivers = Vec::new();
    // The number of receivers down to the object of the innermost `?.`.
    let mut in_chain = 0;
    let mut expression = operand.clone();
    while let Some(link) = AnyJsOptionalChainExpression::cast_ref(expression.syntax()) {
        *remaining = remaining.checked_sub(1)?;
        let object = link.object().ok()?;
        receivers.push(object.clone());
        if link.is_optional() {
            in_chain = receivers.len();
        }
        expression = object;
    }
    if matches!(expression, AnyJsExpression::JsParenthesizedExpression(_))
        && omit_parentheses(expression, remaining)?.is_optional_chain()
    {
        return None;
    }
    receivers.truncate(in_chain);
    Some(receivers)
}

fn omit_parentheses(
    mut expression: AnyJsExpression,
    remaining: &mut usize,
) -> Option<AnyJsExpression> {
    while let AnyJsExpression::JsParenthesizedExpression(parenthesized) = expression {
        *remaining = remaining.checked_sub(1)?;
        parenthesized.l_paren_token().ok()?;
        parenthesized.r_paren_token().ok()?;
        expression = parenthesized.expression().ok()?;
    }
    let kind = expression.syntax().kind();
    (!kind.is_bogus() && !kind.is_metavariable()).then_some(expression)
}

// ...
