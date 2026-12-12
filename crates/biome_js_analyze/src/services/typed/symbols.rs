//! End-to-end symbol lookups against the workspace module graph.
use super::*;
use biome_js_syntax::{
    JsExpressionStatement, JsMethodClassMember, JsNamedImportSpecifier, JsPropertyClassMember,
    JsVariableDeclarator,
};
use biome_js_type_info::interned_types::TypeData;
use biome_module_graph::{ExpressionTypeInput, infer_expression_type};
use biome_rowan::WalkEvent;
use camino::Utf8Path;

fn location(expr: &AnyJsExpression) -> AnyJsSymbolLocation {
    AnyJsSymbolLocation::unwrap_cast(expr.syntax().clone())
}

#[test]
fn symbol_locations_exclude_unrelated_syntax() {
    use biome_js_syntax::JsSyntaxKind;

    for kind in [
        JsSyntaxKind::JS_CALL_EXPRESSION,
        JsSyntaxKind::JS_NUMBER_LITERAL_EXPRESSION,
        JsSyntaxKind::JS_EXPRESSION_STATEMENT,
    ] {
        assert!(!AnyJsSymbolLocation::can_cast(kind));
    }
}

#[test]
fn references_aliases_and_inherited_members() {
    let path = Utf8Path::new("tests/symbols/main.ts")
        .canonicalize_utf8()
        .unwrap();
    let db = biome_test_utils::module_graph_for_test_file(&path, &Default::default());
    let module = db.module_for_path(&path).unwrap();
    let info = module.kind(&db).as_js_module_info().unwrap();
    let ctx = TypedService {
        module: Some(TypedModule::new(db.rc_module_db(), module)),
        model: Some((*info.semantic_model).clone()),
        caller: TypeInferenceCaller::new("test", "symbol"),
    };
    let root = info.semantic_model.root();
    let expressions: Vec<_> = root
        .syntax()
        .preorder_of_kinds(JsExpressionStatement::KIND_SET)
        .filter_map(|event| {
            let WalkEvent::Enter(node) = event else {
                return None;
            };
            JsExpressionStatement::cast(node)?.expression().ok()
        })
        .collect();
    let [
        left,
        right,
        repeat,
        renamed,
        original,
        method,
        arrow,
        base,
        distinct,
        ambiguous,
    ] = expressions.as_slice()
    else {
        panic!("{expressions:?}")
    };

    assert!(
        ctx.type_of_expression(left)
            .unwrap()
            .is_same_primitive_type_as(ctx.type_of_expression(right).unwrap())
    );
    let local = ctx.symbol_at_location(&location(left)).unwrap();
    let reference = repeat
        .as_js_identifier_expression()
        .unwrap()
        .name()
        .unwrap();
    assert!(local == ctx.symbol_at_location(&reference.into()).unwrap());
    assert!(local != ctx.symbol_at_location(&location(right)).unwrap());
    let declarator =
        JsVariableDeclarator::cast(local.declarations().next().unwrap().syntax()).unwrap();
    assert_eq!(declarator.syntax().text_trimmed(), "left: number = 1");

    let alias = ctx.symbol_at_location(&location(renamed)).unwrap();
    assert!(alias.is_alias());
    assert!(JsNamedImportSpecifier::can_cast(
        alias.declarations().next().unwrap().syntax().kind()
    ));
    let target = alias.target().unwrap();
    let reexport = alias.immediate_target().unwrap();
    assert_eq!(
        reexport
            .declarations()
            .next()
            .unwrap()
            .syntax()
            .text_trimmed(),
        "original as exposed"
    );
    assert_eq!(reexport.immediate_target().unwrap(), target);
    assert!(alias != target);
    assert!(
        target
            == ctx
                .symbol_at_location(&location(original))
                .unwrap()
                .target()
                .unwrap()
    );
    assert!(!target.is_alias());
    let site = target.declarations().next().unwrap();
    assert_eq!(site.module().path(&db), &path.with_file_name("base.ts"));
    assert_eq!(site.syntax().text_trimmed(), "original: number = 1");

    let inferred =
        |range| infer_expression_type(&db, ExpressionTypeInput::new(&db, module, range)).unwrap();
    let TypeData::Function(method_type) = inferred(method.range()) else {
        panic!()
    };
    let TypeData::Function(arrow_type) = inferred(arrow.range()) else {
        panic!()
    };
    assert_eq!(method_type.parameters(&db), arrow_type.parameters(&db));
    assert_eq!(method_type.return_type(&db), arrow_type.return_type(&db));
    assert_eq!(inferred(method.range()), inferred(distinct.range()));
    for access in [method, arrow, ambiguous] {
        let ty = ctx.type_of_expression(access).unwrap();
        assert_eq!(ty.is_callable(), Some(true));
        assert!(ty.function_returns_void());
    }
    let inherited = ctx.symbol_at_location(&location(method)).unwrap();
    assert!(inherited == ctx.symbol_at_location(&location(base)).unwrap());
    assert!(inherited != ctx.symbol_at_location(&location(distinct)).unwrap());
    let receiver = method
        .as_js_static_member_expression()
        .unwrap()
        .object()
        .unwrap();
    let ty = ctx.type_at_location(&receiver).unwrap();
    assert!(Some(&inherited) == ty.property("m").unwrap().symbol());
    assert!(ty.property("missing").is_none());
    let site = inherited.declarations().next().unwrap();
    assert_eq!(site.module().path(&db), &path.with_file_name("base.ts"));
    assert!(JsMethodClassMember::can_cast(site.syntax().kind()));
    assert_eq!(site.syntax().text_trimmed(), "m(): void {}");
    let field = ctx.symbol_at_location(&location(arrow)).unwrap();
    assert!(field != inherited);
    let field = JsPropertyClassMember::cast(field.declarations().next().unwrap().syntax()).unwrap();
    assert!(
        field
            .value()
            .unwrap()
            .expression()
            .unwrap()
            .as_js_arrow_function_expression()
            .is_some()
    );
    assert!(ctx.symbol_at_location(&location(ambiguous)).is_none());
    let union = ambiguous
        .as_js_static_member_expression()
        .unwrap()
        .object()
        .unwrap();
    let property = ctx.type_at_location(&union).unwrap().property("m").unwrap();
    assert_eq!(property.candidates().len(), 2);
    assert!(property.symbol().is_none());
}

fn with_fixture(file: &str, test: impl FnOnce(&TypedService, &[AnyJsExpression])) {
    let path = Utf8Path::new("tests/symbols")
        .join(file)
        .canonicalize_utf8()
        .unwrap();
    let db = biome_test_utils::module_graph_for_test_file(&path, &Default::default());
    let module = db.module_for_path(&path).unwrap();
    let info = module.kind(&db).as_js_module_info().unwrap();
    let ctx = TypedService {
        module: Some(TypedModule::new(db.rc_module_db(), module)),
        model: Some((*info.semantic_model).clone()),
        caller: TypeInferenceCaller::new("test", "symbol"),
    };
    let expressions: Vec<_> = info
        .semantic_model
        .root()
        .syntax()
        .preorder_of_kinds(JsExpressionStatement::KIND_SET)
        .filter_map(|event| {
            let WalkEvent::Enter(node) = event else {
                return None;
            };
            JsExpressionStatement::cast(node)?.expression().ok()
        })
        .collect();
    test(&ctx, &expressions);
}

#[test]
fn nested_generic_properties() {
    with_fixture("nested.ts", |ctx, expressions| {
        let [text, count, wrap, ..] = expressions else {
            panic!()
        };
        let text = ctx.type_at_location(text).unwrap().return_type().unwrap();
        let count = ctx.type_at_location(count).unwrap().return_type().unwrap();
        let wrapper = ctx.type_at_location(wrap).unwrap().return_type().unwrap();
        let interface = text.symbol().unwrap();
        assert_eq!(interface, count.symbol().unwrap());
        assert!(biome_js_syntax::TsInterfaceDeclaration::can_cast(
            interface.declarations().next().unwrap().kind()
        ));
        let string = text.property("value").unwrap();
        let number = count.property("value").unwrap();
        assert!(string.ty().inferred().is_string_or_string_literal());
        assert!(number.ty().inferred().is_number_or_number_literal());
        assert_eq!(string.symbol().unwrap(), number.symbol().unwrap());
        let site = number.symbol().unwrap().declarations().next().unwrap();
        assert_eq!(site.syntax().text_trimmed(), "value: T;");
        assert!(
            site.syntax()
                .text_with_trivia()
                .to_string()
                .contains("Payload")
        );
        let nested = wrapper
            .property("payload")
            .unwrap()
            .ty()
            .property("value")
            .unwrap();
        assert_eq!(nested.symbol().unwrap(), number.symbol().unwrap());
        assert!(nested.ty().inferred().is_number_or_number_literal());
        let method = text.property("read").unwrap();
        assert!(
            method
                .ty()
                .return_type()
                .unwrap()
                .inferred()
                .is_string_or_string_literal()
        );

        let reference = ctx
            .model()
            .unwrap()
            .root()
            .syntax()
            .preorder_of_kinds(JsReferenceIdentifier::KIND_SET)
            .find_map(|event| {
                let WalkEvent::Enter(node) = event else {
                    return None;
                };
                let reference = JsReferenceIdentifier::cast(node)?;
                (reference.name().ok()?.text() == "Box").then_some(reference)
            })
            .unwrap();
        let ty = TsReferenceType::cast(reference.syntax().parent().unwrap()).unwrap();
        let alias = ctx.symbol_at_location(&reference.into()).unwrap();
        assert_eq!(ctx.symbol_at_location(&ty.into()).unwrap(), alias);
        assert_eq!(
            interface
                .declared_type()
                .unwrap()
                .property("value")
                .unwrap()
                .symbol(),
            string.symbol()
        );
        let intermediate = alias.immediate_target().unwrap();
        assert!(intermediate.is_alias());
        assert_eq!(
            intermediate
                .declarations()
                .next()
                .unwrap()
                .syntax()
                .text_trimmed(),
            "type Box as RenamedBox"
        );
        assert_eq!(intermediate.immediate_target().unwrap(), interface);
        assert_eq!(alias.target().unwrap(), interface);
    });
}

#[test]
fn member_selection_and_declaration_sites() {
    with_fixture("nested.ts", |ctx, expressions| {
        let [
            _,
            _,
            _,
            imported,
            a,
            b,
            inherited,
            overridden,
            class,
            getter,
            overloads,
            promise,
            methods,
            partial,
            cycle,
        ] = expressions
        else {
            panic!()
        };
        let lookup = |expr: &AnyJsExpression| {
            ctx.symbol_at_location(&location(expr))
                .unwrap_or_else(|| panic!("{expr}"))
        };
        let site = |expr| lookup(expr).declarations().next().unwrap().syntax();
        assert_eq!(site(imported).text_trimmed(), "answer: 42");
        assert_ne!(lookup(a), lookup(b));
        assert_ne!(site(a).text_trimmed_range(), site(b).text_trimmed_range());
        assert_eq!(site(a).text_trimmed(), "n: 1");
        assert_eq!(site(b).text_trimmed(), "n: 1");
        assert_eq!(site(inherited).text_trimmed(), "m(): void {}");
        assert_eq!(site(overridden).text_trimmed(), "m(): void { return; }");
        assert_ne!(lookup(inherited), lookup(overridden));
        assert_ne!(lookup(class), lookup(inherited));
        assert_eq!(site(class).text_trimmed(), "static m(): void {}");
        assert_eq!(
            site(getter).text_trimmed(),
            "get size(): number { return 42; }"
        );
        let property = |expr: &AnyJsExpression| {
            let access = expr.as_js_static_member_expression().unwrap();
            ctx.type_at_location(&access.object().unwrap())
                .unwrap()
                .property(
                    access
                        .member()
                        .unwrap()
                        .as_js_name()
                        .unwrap()
                        .value_token()
                        .unwrap()
                        .text_trimmed(),
                )
                .unwrap()
        };
        assert!(
            property(getter)
                .ty()
                .inferred()
                .is_number_or_number_literal()
        );
        let overloaded = lookup(overloads).target().unwrap();
        assert_eq!(overloaded.declarations().count(), 3);
        assert!(
            ctx.type_at_location(overloads)
                .unwrap()
                .return_type()
                .is_none()
        );
        assert_eq!(lookup(methods).declarations().count(), 2);
        let synthetic = property(promise);
        assert!(synthetic.symbol().is_none());
        assert!(synthetic.is_incomplete());
        assert!(synthetic.candidates().is_empty());
        assert!(ctx.symbol_at_location(&location(partial)).is_none());
        assert!(ctx.symbol_at_location(&location(cycle)).is_none());
    });
}

#[test]
fn declarations_remain_distinct_after_structural_sharing() {
    with_fixture("ownership.ts", |ctx, expressions| {
        let [
            local,
            both,
            a,
            b,
            bracket,
            cell,
            spread,
            outer,
            first,
            second,
        ] = expressions
        else {
            panic!()
        };
        let alias = ctx.symbol_at_location(&location(local)).unwrap();
        let export = alias.immediate_target().unwrap();
        assert_eq!(
            export
                .declarations()
                .next()
                .unwrap()
                .syntax()
                .text_trimmed(),
            "source as original"
        );
        let import = export.immediate_target().unwrap();
        assert_eq!(
            import
                .declarations()
                .next()
                .unwrap()
                .syntax()
                .text_trimmed(),
            "original as source"
        );
        assert_eq!(alias.target().unwrap(), import.target().unwrap());
        let a = ctx.symbol_at_location(&location(a)).unwrap();
        let b = ctx.symbol_at_location(&location(b)).unwrap();
        assert_ne!(a, b);
        assert_eq!(ctx.symbol_at_location(&location(bracket)).unwrap(), a);
        assert!(ctx.symbol_at_location(&location(both)).is_none());
        let receiver = both
            .as_js_static_member_expression()
            .unwrap()
            .object()
            .unwrap();
        let property = ctx
            .type_at_location(&receiver)
            .unwrap()
            .property("same")
            .unwrap();
        assert_eq!(property.candidates().len(), 2);
        assert!(property.candidates().contains(&a));
        assert!(property.candidates().contains(&b));
        let slot = ctx.symbol_at_location(&location(cell)).unwrap();
        assert_eq!(
            slot.declarations().next().unwrap().syntax().text_trimmed(),
            "slot: T"
        );
        assert!(ctx.symbol_at_location(&location(spread)).is_none());
        let value = ctx
            .type_at_location(outer)
            .unwrap()
            .property("inner")
            .unwrap()
            .ty()
            .property("value")
            .unwrap();
        assert_eq!(
            value
                .symbol()
                .unwrap()
                .declarations()
                .next()
                .unwrap()
                .syntax()
                .text_trimmed(),
            "value: 1"
        );
        let first = ctx.symbol_at_location(&location(first)).unwrap();
        let second = ctx.symbol_at_location(&location(second)).unwrap();
        assert_ne!(first, second);
        assert_ne!(
            first.declarations().next().unwrap().range_with_trivia(),
            second.declarations().next().unwrap().range_with_trivia()
        );
    });
}

#[test]
fn getter_signatures_and_escaped_keys() {
    with_fixture("keys.ts", |ctx, expressions| {
        let [receiver, dot, escaped] = expressions else {
            panic!()
        };
        let size = ctx
            .type_at_location(receiver)
            .unwrap()
            .property("size")
            .unwrap();
        assert!(size.ty().inferred().is_number_or_number_literal());
        assert_eq!(
            size.symbol()
                .unwrap()
                .declarations()
                .next()
                .unwrap()
                .syntax()
                .text_trimmed(),
            "get size(): number"
        );
        let member = dot
            .as_js_static_member_expression()
            .unwrap()
            .member()
            .unwrap();
        let name = member.as_js_name().unwrap().clone();
        let symbol = ctx.symbol_at_location(&location(dot)).unwrap();
        assert_eq!(ctx.symbol_at_location(&name.into()).unwrap(), symbol);
        assert_eq!(ctx.symbol_at_location(&location(escaped)).unwrap(), symbol);
    });
}

#[test]
fn projected_and_direct_receiver_types_agree() {
    with_fixture("receivers.ts", |ctx, expressions| {
        let [box_expr, inner, ..] = expressions else {
            panic!()
        };
        let projected = ctx
            .type_at_location(box_expr)
            .unwrap()
            .property("inner")
            .unwrap()
            .ty()
            .property("value")
            .unwrap();
        let direct = ctx
            .type_at_location(inner)
            .unwrap()
            .property("value")
            .unwrap();
        assert_eq!(direct.symbol().unwrap(), projected.symbol().unwrap());
        assert!(direct.ty().inferred().is_number_or_number_literal());
        assert!(projected.ty().inferred().is_number_or_number_literal());
    });
}

#[test]
fn call_signatures_preserve_the_instantiated_return() {
    with_fixture("receivers.ts", |ctx, expressions| {
        let [_, _, factory, anonymous, ..] = expressions else {
            panic!()
        };
        for (expr, expected) in [(factory, "value: T;"), (anonymous, "value: number")] {
            let value = ctx
                .type_at_location(expr)
                .unwrap()
                .return_type()
                .unwrap()
                .property("value")
                .unwrap();
            assert!(value.ty().inferred().is_number_or_number_literal());
            assert_eq!(
                value
                    .symbol()
                    .unwrap()
                    .declarations()
                    .next()
                    .unwrap()
                    .syntax()
                    .text_trimmed(),
                expected
            );
        }
    });
}

#[test]
fn ambient_getters_override_inherited_fields() {
    with_fixture("receivers.ts", |ctx, expressions| {
        let [_, _, _, _, getter, ..] = expressions else {
            panic!()
        };
        let symbol = ctx.symbol_at_location(&location(getter)).unwrap();
        assert_eq!(
            symbol
                .declarations()
                .next()
                .unwrap()
                .syntax()
                .text_trimmed(),
            "get size(): number;"
        );
    });
}

#[test]
fn static_this_resolves_on_the_class() {
    with_fixture("receivers.ts", |ctx, expressions| {
        let [.., this, class] = expressions else {
            panic!()
        };
        assert_eq!(
            ctx.symbol_at_location(&location(this)).unwrap(),
            ctx.symbol_at_location(&location(class)).unwrap()
        );
    });
}

#[test]
fn saved_receivers_preserve_substitutions() {
    with_fixture("captures.ts", |ctx, expressions| {
        let [inner, saved, ..] = expressions else {
            panic!()
        };
        let direct = ctx
            .type_at_location(inner)
            .unwrap()
            .property("value")
            .unwrap();
        for receiver in [
            ctx.type_at_location(saved).unwrap(),
            ctx.symbol_at_location(&location(saved))
                .unwrap()
                .declared_type()
                .unwrap(),
        ] {
            let property = receiver.property("value").unwrap();
            assert_eq!(property.symbol().unwrap(), direct.symbol().unwrap());
            assert!(property.ty().inferred().is_number_or_number_literal());
        }
    });
}

#[test]
fn optional_receivers_preserve_substitutions() {
    with_fixture("captures.ts", |ctx, expressions| {
        let [_, _, optional, ..] = expressions else {
            panic!()
        };
        let value = ctx
            .type_at_location(optional)
            .unwrap()
            .property("value")
            .unwrap();
        assert!(value.ty().inferred().is_number_or_number_literal());
        assert!(value.is_incomplete());
    });
}

#[test]
fn private_fields_are_not_public_keys() {
    with_fixture("captures.ts", |ctx, expressions| {
        let [.., collision, private] = expressions else {
            panic!()
        };
        assert!(ctx.symbol_at_location(&location(collision)).is_none());
        assert!(ctx.symbol_at_location(&location(private)).is_none());
    });
}
