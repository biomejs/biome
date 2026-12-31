use super::{InferredType, MAX_TYPE_VARIANT_STEPS};
use crate::interned_types::{Literal, TypeData};
use biome_js_syntax::{
    AnyTsName, AnyTsType, T,
    numbers::{canonicalize_js_bigint_literal, parse_js_number_with_single_rounding},
};
use biome_rowan::AstSeparatedList;

impl<'db> InferredType<'db> {
    /// Returns the default on a single call signature, ignoring `null` and
    /// `undefined` variants that optional calls skip.
    pub fn call_type_parameter_default(self, index: usize) -> Option<Self> {
        let mut variants = self
            .data
            .union_iterator(self.db)
            .filter(|ty| !matches!(ty, TypeData::Null | TypeData::Undefined));
        let variant = variants.next()?;
        if variants.next().is_some() {
            return None;
        }
        // A base interface can add overloads to the local signature.
        let callable = Self::new(self.db, variant).callable_type_with(|data| match data {
            TypeData::Interface(interface) if !interface.extends(self.db).is_empty() => {
                TypeData::Unknown
            }
            _ => data,
        })?;
        let function = callable.callable_function(self.db)?;
        self.parameter_default(function.type_parameters(self.db).get(index)?)
    }

    /// Returns the default at a zero-based type parameter index on a class,
    /// interface, or generic type alias.
    pub fn type_parameter_default(self, index: usize) -> Option<Self> {
        let parameters = match self.data.expand_canonical_global(self.db) {
            TypeData::Class(class) => class.type_parameters(self.db),
            TypeData::Interface(interface) => interface.type_parameters(self.db),
            // Generic type aliases store their parameters on the instance.
            TypeData::InstanceOf(instance) => instance.type_parameters(self.db),
            _ => return None,
        };
        self.parameter_default(parameters.get(index)?)
    }

    /// Returns the default on a class or a single construct signature.
    pub fn constructor_type_parameter_default(self, index: usize) -> Option<Self> {
        let data = match self.data {
            TypeData::InstanceOf(instance) => instance.ty(self.db),
            data => data,
        };
        let parameters = match data.expand_canonical_global(self.db) {
            TypeData::Class(class) if data == self.data => class.type_parameters(self.db),
            TypeData::Constructor(constructor) => constructor.type_parameters(self.db),
            data => {
                let members = match data {
                    TypeData::Object(object) => object.members(self.db),
                    TypeData::Interface(interface) if interface.extends(self.db).is_empty() => {
                        interface.members(self.db)
                    }
                    _ => return None,
                };
                let mut constructors = members.iter().filter(|member| member.kind.is_constructor());
                let TypeData::Constructor(constructor) = constructors.next()?.ty else {
                    return None;
                };
                if constructors.next().is_some() {
                    return None;
                }
                constructor.type_parameters(self.db)
            }
        };
        self.parameter_default(parameters.get(index)?)
    }

    fn parameter_default(self, parameter: &TypeData<'db>) -> Option<Self> {
        let TypeData::Generic(generic) = parameter else {
            return None;
        };
        let default = Self::new(self.db, generic.default(self.db)?);
        default.is_inferred().then_some(default)
    }

    /// Checks an explicit type argument against this type. Unresolved names and
    /// unsupported type expressions never count as a match.
    pub fn matches_type_argument(
        self,
        argument: &AnyTsType,
        mut resolve: impl FnMut(&AnyTsName) -> Option<Self>,
    ) -> bool {
        let mut pending = Vec::new();
        let mut initial = Some((self.data, argument.clone()));
        for _ in 0..MAX_TYPE_VARIANT_STEPS {
            let Some((expected, argument)) = initial.take().or_else(|| pending.pop()) else {
                return true;
            };
            match (expected, argument.omit_parentheses()) {
                (TypeData::Union(union), AnyTsType::TsUnionType(argument)) => {
                    let types = union.types(self.db);
                    let arguments = argument.types();
                    if types.len() != arguments.len()
                        || types.len() > MAX_TYPE_VARIANT_STEPS - pending.len()
                    {
                        return false;
                    }
                    // Match each simple member only once, regardless of order.
                    // Leave nested types in source order for the work list.
                    let mut remaining = types.to_vec();
                    let mut nested = Vec::new();
                    let mut budget = MAX_TYPE_VARIANT_STEPS;
                    for argument in arguments {
                        let Ok(argument) = argument else {
                            return false;
                        };
                        let argument = argument.omit_parentheses();
                        let Some(rest) = budget.checked_sub(remaining.len()) else {
                            return false;
                        };
                        budget = rest;
                        if let Some(index) = remaining
                            .iter()
                            .position(|ty| Self::new(self.db, *ty).matches_simple_type(&argument))
                        {
                            remaining.remove(index);
                        } else {
                            nested.push(argument);
                        }
                    }
                    pending.extend(remaining.into_iter().zip(nested));
                }
                (TypeData::InstanceOf(instance), AnyTsType::TsArrayType(array)) => {
                    let [element] = instance.type_parameters(self.db).as_ref() else {
                        return false;
                    };
                    let Ok(argument) = array.element_type() else {
                        return false;
                    };
                    if !instance.ty(self.db).is_array_class(self.db) {
                        return false;
                    }
                    pending.push((*element, argument));
                }
                (_, AnyTsType::TsReferenceType(reference)) => {
                    let Some(target) = reference.name().ok().as_ref().and_then(&mut resolve) else {
                        return false;
                    };
                    if !target.has_comparable_identity() {
                        return false;
                    }
                    let arguments = reference
                        .type_arguments()
                        .map(|args| args.ts_type_argument_list());
                    if arguments.is_none() && target.data == expected {
                        continue;
                    }
                    let TypeData::InstanceOf(instance) = expected else {
                        return false;
                    };
                    let parameters = instance.type_parameters(self.db);
                    if instance.ty(self.db).expand_canonical_global(self.db)
                        != target.data.expand_canonical_global(self.db)
                        || parameters.len() != arguments.as_ref().map_or(0, AstSeparatedList::len)
                        || parameters.len() > MAX_TYPE_VARIANT_STEPS - pending.len()
                    {
                        return false;
                    }
                    if let Some(arguments) = arguments {
                        for (parameter, argument) in parameters.iter().zip(arguments) {
                            let Ok(argument) = argument else {
                                return false;
                            };
                            pending.push((*parameter, argument));
                        }
                    }
                }
                (_, argument) if Self::new(self.db, expected).matches_simple_type(&argument) => {}
                _ => return false,
            }
        }
        pending.is_empty()
    }

    // Local class and interface names can be shadowed, and object shapes
    // can lose modifiers such as `readonly`, even inside another alias.
    fn has_comparable_identity(self) -> bool {
        match self.data {
            TypeData::InstanceOf(instance) => {
                let arguments = instance.type_parameters(self.db);
                matches!(instance.ty(self.db), TypeData::GlobalType(_))
                    && arguments.len() <= MAX_TYPE_VARIANT_STEPS
                    && arguments
                        .iter()
                        .all(|ty| Self::new(self.db, *ty).is_comparable_primitive())
            }
            TypeData::GlobalType(_)
            | TypeData::AnyKeyword
            | TypeData::NeverKeyword
            | TypeData::ObjectKeyword
            | TypeData::UnknownKeyword => true,
            _ => self.is_comparable_primitive(),
        }
    }

    // Template literal types retain the source spelling of substitutions,
    // which can refer to different bindings in different scopes.
    fn is_comparable_primitive(self) -> bool {
        self.is_primitive()
            && !matches!(self.data, TypeData::Literal(literal)
                if matches!(literal.literal(self.db), Literal::Template(_)))
    }

    fn matches_simple_type(self, argument: &AnyTsType) -> bool {
        match (self.data, argument) {
            (TypeData::AnyKeyword, AnyTsType::TsAnyType(_))
            | (TypeData::BigInt, AnyTsType::TsBigintType(_))
            | (TypeData::Boolean, AnyTsType::TsBooleanType(_))
            | (TypeData::NeverKeyword, AnyTsType::TsNeverType(_))
            | (TypeData::Null, AnyTsType::TsNullLiteralType(_))
            | (TypeData::Number, AnyTsType::TsNumberType(_))
            | (TypeData::ObjectKeyword, AnyTsType::TsNonPrimitiveType(_))
            | (TypeData::String, AnyTsType::TsStringType(_))
            | (TypeData::Symbol, AnyTsType::TsSymbolType(_))
            | (TypeData::Undefined, AnyTsType::TsUndefinedType(_))
            | (TypeData::UnknownKeyword, AnyTsType::TsUnknownType(_))
            | (TypeData::VoidKeyword, AnyTsType::TsVoidType(_)) => true,
            (_, AnyTsType::TsStringLiteralType(value)) => value
                .inner_string_text()
                .is_ok_and(|text| self.data.is_string_literal_key(self.db, text.text())),
            (_, AnyTsType::TsBooleanLiteralType(value)) => value.literal().is_ok_and(|token| {
                self.data
                    .is_boolean_literal(self.db, token.kind() == T![true])
            }),
            (TypeData::Literal(literal), AnyTsType::TsNumberLiteralType(value)) => {
                let Literal::Number(number) = literal.literal(self.db) else {
                    return false;
                };
                let expected = match number.as_str().strip_prefix('-') {
                    Some(raw) => parse_js_number_with_single_rounding(raw).map(|n| -n),
                    None => parse_js_number_with_single_rounding(number.as_str()),
                };
                value
                    .literal_token()
                    .ok()
                    .and_then(|token| parse_js_number_with_single_rounding(token.text_trimmed()))
                    .is_some_and(|n| {
                        expected == Some(if value.minus_token().is_some() { -n } else { n })
                    })
            }
            (TypeData::Literal(literal), AnyTsType::TsBigintLiteralType(value)) => {
                let Literal::BigInt(bigint) = literal.literal(self.db) else {
                    return false;
                };
                let Some(expected) = canonicalize_js_bigint_literal(bigint.text()) else {
                    return false;
                };
                value.literal_token().is_ok_and(|token| {
                    let Some(actual) = canonicalize_js_bigint_literal(token.text_trimmed()) else {
                        return false;
                    };
                    if value.minus_token().is_some() && actual != "0n" {
                        expected.strip_prefix('-') == Some(actual.as_ref())
                    } else {
                        actual == expected
                    }
                })
            }
            _ => false,
        }
    }
}
