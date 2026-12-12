use super::*;
use biome_module_graph::type_inference::{
    SemanticTypeRequest, SymbolRequest, TypeInferenceCaller, execute_type_inference_request,
};

const CALLER: TypeInferenceCaller = TypeInferenceCaller::new("test", "symbol");

#[test]
fn property_uses_current_syntax_and_reuses_inference() {
    let fs = MemoryFileSystem::default();
    let main = "import { A } from './a'; const obj = new A(); obj.m;";
    fs.insert("/main.ts".into(), main);
    fs.insert("/a.ts".into(), "export class A { m(): void {} }");
    fs.insert("/other.ts".into(), "export const x = 1;");
    let mut db = build_js_test_module_db(&fs, &["/main.ts", "/a.ts", "/other.ts"], true);
    let module = db.modules[Utf8Path::new("/main.ts")];
    let start = u32::try_from(main.rfind("obj").unwrap()).unwrap();
    let receiver = TextRange::at(start.into(), 3.into());

    for (edit, expected, cold, reselect) in [
        (None, "m(): void {}", true, true),
        (None, "m(): void {}", false, false),
        (
            Some(("/other.ts", "export const x = 2;")),
            "m(): void {}",
            false,
            false,
        ),
        (
            Some(("/a.ts", "export class A { m(): void { return; } }")),
            "m(): void { return; }",
            true,
            false,
        ),
        (
            Some(("/a.ts", "export class A { m = (): void => {}; }")),
            "m = (): void => {};",
            true,
            true,
        ),
    ] {
        if let Some((path, source)) = edit {
            fs.insert(path.into(), source);
            let kind = resolve_js_module_kind_for_test(&fs, path, true);
            salsa::Setter::to(db.modules[Utf8Path::new(path)].set_kind(&mut db), kind);
        }
        db.clear_salsa_events();
        let symbol =
            execute_type_inference_request(&db, CALLER, SemanticTypeRequest::new(module, receiver))
                .unwrap();
        let property = symbol.property("m").unwrap();
        let site = property.symbol().unwrap().declarations().next().unwrap();
        assert_eq!(site.module(), db.modules[Utf8Path::new("/a.ts")]);
        assert_eq!(site.syntax().text_trimmed(), expected);
        let events = db.take_salsa_events();
        let executions = |name| function_query_will_execute_count_by_name(&db, name, &events);
        assert_eq!(executions("infer_module_types"), 0);
        assert_eq!(
            executions("select_property"),
            usize::from(reselect),
            "{edit:?}"
        );
        assert_eq!(executions("resolved_export_origin"), usize::from(cold));
        assert_eq!(
            executions("infer_semantic_expression_type"),
            usize::from(cold)
        );
    }
}

#[test]
fn unresolved_aliases_keep_their_local_declaration() {
    let fs = MemoryFileSystem::default();
    fs.insert("/a.ts".into(), "export const x = 1;");
    fs.insert("/b.ts".into(), "export const x = 1;");
    fs.insert(
        "/both.ts".into(),
        "export * from './a'; export * from './b';",
    );
    fs.insert(
        "/partial.ts".into(),
        "export * from './a'; export * from './missing';",
    );
    fs.insert("/cycle.ts".into(), "export { y } from './cycle';");
    fs.insert(
        "/main.ts".into(),
        "import { x } from './both'; import { y } from './cycle'; import { z } from './missing'; import { x as partial } from './partial';",
    );
    let db = build_js_test_module_db(
        &fs,
        &[
            "/a.ts",
            "/b.ts",
            "/both.ts",
            "/partial.ts",
            "/cycle.ts",
            "/main.ts",
        ],
        true,
    );
    let module = db.modules[Utf8Path::new("/main.ts")];
    for name in ["x", "y", "z", "partial"] {
        let range = binding_range_by_name(&db, module, name);
        let alias = execute_type_inference_request(
            &db,
            CALLER,
            SymbolRequest::new_binding(module, range, range),
        )
        .unwrap();
        assert!(alias.is_alias());
        assert!(alias.target().is_none(), "{name}");
    }
}

#[test]
fn alias_resolution_is_lazy() {
    let fs = MemoryFileSystem::default();
    fs.insert("/a.ts".into(), "export const x = 1;");
    fs.insert("/main.ts".into(), "import { x } from './a';");
    let db = build_js_test_module_db(&fs, &["/a.ts", "/main.ts"], true);
    let module = db.modules[Utf8Path::new("/main.ts")];
    let range = binding_range_by_name(&db, module, "x");
    db.clear_salsa_events();
    let alias = execute_type_inference_request(
        &db,
        CALLER,
        SymbolRequest::new_binding(module, range, range),
    )
    .unwrap();
    assert_eq!(
        function_query_will_execute_count_by_name(
            &db,
            "resolved_export_origin",
            &db.take_salsa_events()
        ),
        0
    );
    assert!(alias.target().is_some());
    let events = db.take_salsa_events();
    assert_eq!(
        function_query_will_execute_count_by_name(&db, "resolved_export_origin", &events),
        1
    );
}

#[test]
#[ignore = "manual timing comparison"]
fn declaration_cost() {
    use biome_module_graph::{ExpressionTypeInput, infer_expression_type};
    use std::hint::black_box;
    use std::time::Instant;
    fn measure<T>(label: &str, count: u32, mut operation: impl FnMut() -> T) {
        let mut samples = [0; 11];
        for sample in &mut samples {
            let start = Instant::now();
            for _ in 0..count {
                black_box(operation());
            }
            *sample = start.elapsed().as_nanos() / u128::from(count);
        }
        samples.sort_unstable();
        eprintln!("{label} median {} ns", samples[5]);
    }
    let fs = MemoryFileSystem::default();
    let main = "import { Derived } from './derived'; const obj = new Derived(); obj.m;";
    fs.insert("/main.ts".into(), main);
    fs.insert(
        "/derived.ts".into(),
        "import { Base } from './base'; export class Derived extends Base {}",
    );
    fs.insert("/base.ts".into(), "export class Base { m(): void {} }");
    let source = (0..100)
        .map(|i| format!("class C{i} {{ m(): void {{}} }} const obj{i} = {{ x: {i} }};\n"))
        .collect::<String>();
    fs.insert("/many.ts".into(), source);
    measure("collect 100 classes and literals", 3, || {
        resolve_js_module_kind_for_test(&fs, "/many.ts", true)
    });
    let db = build_js_test_module_db(&fs, &["/main.ts", "/derived.ts", "/base.ts"], true);
    let module = db.modules[Utf8Path::new("/main.ts")];
    let start = u32::try_from(main.rfind("obj").unwrap()).unwrap();
    let receiver = TextRange::at(start.into(), 3.into());
    let access = TextRange::at(start.into(), 5.into());
    measure("cached expression", 1000, || {
        infer_expression_type(&db, ExpressionTypeInput::new(&db, module, access)).unwrap()
    });
    measure("receiver and inherited member", 1000, || {
        let ty =
            infer_expression_type(&db, ExpressionTypeInput::new(&db, module, receiver)).unwrap();
        find_value_member_type(&db, ty, "m").unwrap()
    });
    let binding = binding_range_by_name(&db, module, "Derived");
    let alias = || {
        execute_type_inference_request(
            &db,
            CALLER,
            SymbolRequest::new_binding(module, binding, binding),
        )
        .unwrap()
    };
    let property = || {
        execute_type_inference_request(&db, CALLER, SemanticTypeRequest::new(module, receiver))
            .unwrap()
            .property("m")
            .unwrap()
    };
    // Both projections start from the same expression. The typed property
    // query can also reuse the selection across different source expressions.
    measure("alias", 1000, alias);
    measure("alias and target", 1000, || alias().target().unwrap());
    measure("receiver and inherited property", 1000, property);
    measure("receiver, property and syntax", 1000, || {
        property()
            .symbol()
            .unwrap()
            .declarations()
            .next()
            .unwrap()
            .syntax()
    });
    fs.insert("/box.ts".into(), "export interface Box<T> { value: T; }");
    let nested = "import { Box } from './box'; declare function get(): Box<number>; get;";
    fs.insert("/nested.ts".into(), nested);
    let db = build_js_test_module_db(&fs, &["/nested.ts", "/box.ts"], true);
    let module = db.modules[Utf8Path::new("/nested.ts")];
    let start = u32::try_from(nested.rfind("get").unwrap()).unwrap();
    let range = TextRange::at(start.into(), 3.into());
    measure(
        "return type, instantiated property and syntax",
        1000,
        || {
            let function = execute_type_inference_request(
                &db,
                CALLER,
                SemanticTypeRequest::new(module, range),
            )
            .unwrap();
            let property = function.return_type().unwrap().property("value").unwrap();
            (
                property.ty().inferred(),
                property
                    .symbol()
                    .unwrap()
                    .declarations()
                    .next()
                    .unwrap()
                    .syntax(),
            )
        },
    );
}

#[test]
fn nested_property_dependencies_are_selective() {
    let fs = MemoryFileSystem::default();
    let main = "import { get } from './factory'; get;";
    fs.insert("/main.ts".into(), main);
    fs.insert(
        "/factory.ts".into(),
        "import { Box } from './box'; export declare function get(): Box<number>;",
    );
    fs.insert("/box.ts".into(), "export interface Box<T> { value: T; }");
    fs.insert("/other.ts".into(), "export const x = 1;");
    let mut db = build_js_test_module_db(
        &fs,
        &["/main.ts", "/factory.ts", "/box.ts", "/other.ts"],
        true,
    );
    let module = db.modules[Utf8Path::new("/main.ts")];
    let start = u32::try_from(main.rfind("get").unwrap()).unwrap();
    let range = TextRange::at(start.into(), 3.into());
    for (edit, expected, cold, changed) in [
        (None, "value: T;", true, true),
        (None, "value: T;", false, false),
        (
            Some(("/other.ts", "export const x = 2;")),
            "value: T;",
            false,
            false,
        ),
        (
            Some(("/box.ts", "export interface Box<T> { value: string; }")),
            "value: string;",
            false,
            true,
        ),
        (
            Some((
                "/factory.ts",
                "import { Box } from './box'; export declare function get(): Box<boolean>;",
            )),
            "value: string;",
            true,
            true,
        ),
    ] {
        if let Some((path, source)) = edit {
            fs.insert(path.into(), source);
            let kind = resolve_js_module_kind_for_test(&fs, path, true);
            salsa::Setter::to(db.modules[Utf8Path::new(path)].set_kind(&mut db), kind);
        }
        db.clear_salsa_events();
        let ty =
            execute_type_inference_request(&db, CALLER, SemanticTypeRequest::new(module, range))
                .unwrap();
        let result = ty.return_type().unwrap().property("value").unwrap();
        let site = result.symbol().unwrap().declarations().next().unwrap();
        assert_eq!(site.syntax().text_trimmed(), expected);
        let events = db.take_salsa_events();
        let executions = |name| function_query_will_execute_count_by_name(&db, name, &events);
        assert_eq!(executions("infer_module_types"), 0);
        assert_eq!(
            executions("infer_semantic_import_type"),
            usize::from(changed),
            "import {edit:?}"
        );
        assert_eq!(
            executions("select_property"),
            usize::from(changed),
            "property {edit:?}"
        );
        assert_eq!(
            executions("infer_semantic_local_type"),
            usize::from(changed && (!cold || edit.is_none())),
            "local {edit:?}"
        );
    }
}

#[test]
fn equal_object_declarations_share_the_raw_body() {
    use biome_js_type_info::{RawTypeData, RawTypeId, TypeReference};
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/main.ts".into(),
        "const a = { x: 1 }; const b = { x: 1 }; const c = { x: 1 };",
    );
    let db = build_js_test_module_db(&fs, &["/main.ts"], true);
    let module = db.modules[Utf8Path::new("/main.ts")];
    let info = module.kind(&db).as_js_module_info().unwrap();
    let [a, b, c] = ["a", "b", "c"].map(|name| {
        let range = binding_range_by_name(&db, module, name);
        let TypeReference::Resolved(RawTypeId::Local(id)) = &info.raw_binding_types[&range] else {
            panic!()
        };
        *id
    });
    assert_ne!(b, c);
    let RawTypeData::Reference(TypeReference::Resolved(RawTypeId::Local(canonical))) =
        info.raw_types[a.index()]
    else {
        panic!()
    };
    assert!(matches!(
        info.raw_types[canonical.index()],
        RawTypeData::Object(_)
    ));
    for id in [b, c] {
        assert!(
            matches!(info.raw_types[id.index()], RawTypeData::Reference(TypeReference::Resolved(RawTypeId::Local(body))) if body == canonical)
        );
    }
}

#[test]
fn anonymous_return_does_not_borrow_a_named_declaration() {
    let fs = MemoryFileSystem::default();
    let source = "type A = { x: number }; declare function f(): { x: number }; f;";
    fs.insert("/main.ts".into(), source);
    let db = build_js_test_module_db(&fs, &["/main.ts"], true);
    let module = db.modules[Utf8Path::new("/main.ts")];
    let range = TextRange::at(
        u32::try_from(source.rfind('f').unwrap()).unwrap().into(),
        1.into(),
    );
    let ty = execute_type_inference_request(&db, CALLER, SemanticTypeRequest::new(module, range))
        .unwrap()
        .return_type()
        .unwrap();
    assert!(ty.symbol().is_none());
    let property = ty.property("x").unwrap();
    assert!(property.ty().inferred().is_number_or_number_literal());
    let site = property.symbol().unwrap().declarations().next().unwrap();
    assert_eq!(
        site.syntax().text_trimmed_range().start(),
        u32::try_from(source.rfind("x:").unwrap()).unwrap().into()
    );
}

#[test]
fn star_preserves_the_next_explicit_export() {
    let fs = MemoryFileSystem::default();
    fs.insert("/a.ts".into(), "export const x = 1;");
    fs.insert("/renamed.ts".into(), "export { x as y } from './a';");
    fs.insert("/barrel.ts".into(), "export * from './renamed';");
    fs.insert("/main.ts".into(), "import { y } from './barrel';");
    let db = build_js_test_module_db(
        &fs,
        &["/main.ts", "/a.ts", "/renamed.ts", "/barrel.ts"],
        true,
    );
    let module = db.modules[Utf8Path::new("/main.ts")];
    let range = binding_range_by_name(&db, module, "y");
    let alias = execute_type_inference_request(
        &db,
        CALLER,
        SymbolRequest::new_binding(module, range, range),
    )
    .unwrap();
    let named = alias.immediate_target().unwrap();
    assert_eq!(
        named.declarations().next().unwrap().syntax().text_trimmed(),
        "x as y"
    );
    assert_eq!(named.immediate_target().unwrap(), alias.target().unwrap());
}

#[test]
fn getters_keep_their_class_side() {
    let fs = MemoryFileSystem::default();
    let source = "class C { static get size(): string { return ''; } get size(): number { return 1; } } const c = new C(); C.size; c.size;";
    fs.insert("/main.ts".into(), source);
    let db = build_js_test_module_db(&fs, &["/main.ts"], true);
    let module = db.modules[Utf8Path::new("/main.ts")];
    for (access, expected) in [
        ("C.size", "static get size(): string { return ''; }"),
        ("c.size", "get size(): number { return 1; }"),
    ] {
        let start = u32::try_from(source.rfind(access).unwrap()).unwrap();
        let range = TextRange::at(start.into(), 1.into());
        let ty =
            execute_type_inference_request(&db, CALLER, SemanticTypeRequest::new(module, range))
                .unwrap();
        let property = ty.property("size").unwrap();
        assert_eq!(
            property
                .symbol()
                .unwrap()
                .declarations()
                .next()
                .unwrap()
                .syntax()
                .text_trimmed(),
            expected
        );
        assert_eq!(
            property.ty().inferred().is_string_or_string_literal(),
            access == "C.size"
        );
        assert_eq!(
            property.ty().inferred().is_number_or_number_literal(),
            access == "c.size"
        );
    }
}

#[test]
fn indeterminate_conditional_is_not_a_unique_source() {
    let fs = MemoryFileSystem::default();
    let source = "interface A { m: number } interface B { m: string } interface C { m: boolean } function f<T>(v: A | (T extends string ? B : C)) { v.m; }";
    fs.insert("/main.ts".into(), source);
    let db = build_js_test_module_db(&fs, &["/main.ts"], true);
    let module = db.modules[Utf8Path::new("/main.ts")];
    let range = TextRange::at(
        u32::try_from(source.rfind("v.m").unwrap()).unwrap().into(),
        1.into(),
    );
    let ty = execute_type_inference_request(&db, CALLER, SemanticTypeRequest::new(module, range))
        .unwrap();
    let property = ty.property("m").unwrap();
    assert!(property.symbol().is_none());
    assert!(property.is_incomplete());
}

#[test]
fn deep_const_transforms_repeated_objects() {
    use biome_module_graph::{ExpressionTypeInput, infer_expression_type};
    let fs = MemoryFileSystem::default();
    let source = "const a = { items: [1, 2] }; const b = { items: [1, 2] } as const; const c = { nested: { items: [1, 2] } } as const; b.items; c.nested.items;";
    fs.insert("/main.ts".into(), source);
    let db = build_js_test_module_db(&fs, &["/main.ts"], true);
    let module = db.modules[Utf8Path::new("/main.ts")];
    for access in ["b.items", "c.nested.items"] {
        let start = u32::try_from(source.rfind(access).unwrap()).unwrap();
        let range = TextRange::at(start.into(), u32::try_from(access.len()).unwrap().into());
        let ty = infer_expression_type(&db, ExpressionTypeInput::new(&db, module, range)).unwrap();
        let InferredTypeData::Tuple(tuple) = normalize_type(&db, module, ty) else {
            panic!("{ty:?}")
        };
        assert!(!tuple.is_inferred_array(&db));
        let receiver = TextRange::at(
            start.into(),
            u32::try_from(access.len() - 6).unwrap().into(),
        );
        let ty =
            execute_type_inference_request(&db, CALLER, SemanticTypeRequest::new(module, receiver))
                .unwrap();
        let property = ty.property("items").unwrap();
        let site = property.symbol().unwrap().declarations().next().unwrap();
        assert_eq!(site.syntax().text_trimmed(), "items: [1, 2]");
        let expected = if access == "b.items" {
            source.match_indices("items:").nth(1).unwrap().0
        } else {
            source.rfind("items:").unwrap()
        };
        assert_eq!(
            site.syntax().text_trimmed_range().start(),
            u32::try_from(expected).unwrap().into()
        );
    }
}

#[test]
fn overload_sites_identify_the_same_symbol() {
    let fs = MemoryFileSystem::default();
    let source = "declare function f(x: number): number; declare function f(x: string): string;";
    fs.insert("/main.ts".into(), source);
    let db = build_js_test_module_db(&fs, &["/main.ts"], true);
    let module = db.modules[Utf8Path::new("/main.ts")];
    let [first, last] = [source.find("f("), source.rfind("f(")].map(|start| {
        let range = TextRange::at(u32::try_from(start.unwrap()).unwrap().into(), 1.into());
        execute_type_inference_request(
            &db,
            CALLER,
            SymbolRequest::new_binding(module, range, range),
        )
        .unwrap()
    });
    assert_eq!(first, last);
    assert_eq!(first.declarations().count(), 2);
    assert!(first.declared_type().unwrap().return_type().is_none());
}

#[test]
fn parenthesized_object_alias_has_member_syntax() {
    let fs = MemoryFileSystem::default();
    let source = "type X = ({ m: number }); declare const x: X; x.m;";
    fs.insert("/main.ts".into(), source);
    let db = build_js_test_module_db(&fs, &["/main.ts"], true);
    let module = db.modules[Utf8Path::new("/main.ts")];
    let range = TextRange::at(
        u32::try_from(source.rfind("x.m").unwrap()).unwrap().into(),
        1.into(),
    );
    let ty = execute_type_inference_request(&db, CALLER, SemanticTypeRequest::new(module, range))
        .unwrap();
    let property = ty.property("m").unwrap();
    assert_eq!(
        property
            .symbol()
            .unwrap()
            .declarations()
            .next()
            .unwrap()
            .syntax()
            .text_trimmed(),
        "m: number"
    );
}

#[test]
fn const_conversion_preserves_the_original_property_symbol() {
    let fs = MemoryFileSystem::default();
    let source = "const obj = { key: 1 } as const; obj.key;";
    fs.insert("/main.ts".into(), source);
    let db = build_js_test_module_db(&fs, &["/main.ts"], true);
    let module = db.modules[Utf8Path::new("/main.ts")];
    let [original, converted] = ["{ key: 1 }", "obj"].map(|receiver| {
        let start = u32::try_from(source.rfind(receiver).unwrap()).unwrap();
        let range = TextRange::at(start.into(), u32::try_from(receiver.len()).unwrap().into());
        let ty =
            execute_type_inference_request(&db, CALLER, SemanticTypeRequest::new(module, range))
                .unwrap();
        ty.property("key").unwrap().symbol().unwrap().clone()
    });
    assert_eq!(original, converted);
}

#[test]
fn parameter_property_has_a_declaration() {
    let fs = MemoryFileSystem::default();
    let source = "class C { constructor(public x: number) {} } const obj = new C(2); obj.x;";
    fs.insert("/main.ts".into(), source);
    let db = build_js_test_module_db(&fs, &["/main.ts"], true);
    let module = db.modules[Utf8Path::new("/main.ts")];
    let start = u32::try_from(source.rfind("obj").unwrap()).unwrap();
    let range = TextRange::at(start.into(), 3.into());
    let ty = execute_type_inference_request(&db, CALLER, SemanticTypeRequest::new(module, range))
        .unwrap();
    let property = ty.property("x").unwrap();
    let site = property.symbol().unwrap().declarations().next().unwrap();
    assert_eq!(site.syntax().text_trimmed(), "public x: number");
}

#[test]
fn anonymous_member_shapes_capture_outer_type_arguments() {
    let fs = MemoryFileSystem::default();
    let source = "interface Box<T> { inner: { value: T }; read(): { value: T } } declare function get(): Box<number>; get;";
    fs.insert("/main.ts".into(), source);
    let db = build_js_test_module_db(&fs, &["/main.ts"], true);
    let module = db.modules[Utf8Path::new("/main.ts")];
    let range = TextRange::at(
        u32::try_from(source.rfind("get").unwrap()).unwrap().into(),
        3.into(),
    );
    let ty = execute_type_inference_request(&db, CALLER, SemanticTypeRequest::new(module, range))
        .unwrap()
        .return_type()
        .unwrap();
    for nested in [
        ty.property("inner").unwrap().ty(),
        ty.property("read").unwrap().ty().return_type().unwrap(),
    ] {
        let value = nested.property("value").unwrap();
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
            "value: T"
        );
    }
}
