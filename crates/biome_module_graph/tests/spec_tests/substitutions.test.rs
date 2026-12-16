use super::*;

#[test]
fn test_infer_module_types_substitutes_generic_members_through_lookup_traversal() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            interface InterfaceBase<T> {
                value: T;
            }

            interface InterfaceBox<T> extends InterfaceBase<T> {}

            class ClassBase<T> {
                value: T;
            }

            class ClassBox<T> extends ClassBase<T> {}

            interface UnionBox<T> {
                value: T;
            }

            export function readInterfaceBox(
                value: InterfaceBox<number>,
            ): InterfaceBox<number> {
                return value;
            }

            export function readClassBox(value: ClassBox<string>): ClassBox<string> {
                return value;
            }

            export function readUnionBox(
                value: UnionBox<string> | UnionBox<number>,
            ): UnionBox<string> | UnionBox<number> {
                return value;
            }
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let index_module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, index_module).expect("types must be inferred");

    let interface_box_ty =
        inferred_function_return_ty_by_name(&db, index_module, inferred, "readInterfaceBox")
            .expect("readInterfaceBox return type must be inferred");
    let interface_value_ty = inferred
        .find_member_type(&db, interface_box_ty, "value")
        .expect("InterfaceBox<number>.value must be inferred through extends");
    assert!(is_inferred_number(&db, interface_value_ty));

    let class_box_ty =
        inferred_function_return_ty_by_name(&db, index_module, inferred, "readClassBox")
            .expect("readClassBox return type must be inferred");
    let class_value_ty = inferred
        .find_member_type(&db, class_box_ty, "value")
        .expect("ClassBox<string>.value must be inferred through extends");
    assert!(is_inferred_string(&db, class_value_ty));

    let union_box_ty =
        inferred_function_return_ty_by_name(&db, index_module, inferred, "readUnionBox")
            .expect("readUnionBox return type must be inferred");
    let union_value_ty = inferred
        .find_member_type(&db, union_box_ty, "value")
        .expect("UnionBox<string> | UnionBox<number> value must be inferred");
    assert!(contains_inferred_string(&db, union_value_ty));
    assert!(contains_inferred_number(&db, union_value_ty));
}

#[test]
fn test_infer_module_types_collects_members_from_an_imported_generic_union() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/types.ts".into(),
        r#"
            export namespace Types {
                export type Result<T> =
                    | { success: true; data: T }
                    | { success: false; error: string };
            }

            export default Types;
        "#,
    );
    fs.insert(
        "/src/index.ts".into(),
        r#"
            import type Types from "./types";

            declare function parse(): Types.Result<string>;
            export const success = parse().success;
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/types.ts", "/src/index.ts"], true);
    let index_module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, index_module).expect("types must be inferred");
    let success_ty = inferred_binding_ty_by_name(&db, index_module, inferred, "success")
        .expect("success binding type must be inferred");
    let success_ty = normalize_type(&db, index_module, success_ty);

    assert_eq!(
        success_ty,
        InferredTypeData::Boolean,
        "success must include both boolean variants, got {}",
        format_inferred_type(&db, success_ty)
    );
}

#[test]
fn test_infer_call_expression_type_substitutes_direct_generic_return_type() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            export function identity<T>(value: T): T {
                return value;
            }
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let index_module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, index_module).expect("types must be inferred");
    let identity_ty = inferred_binding_ty_by_name(&db, index_module, inferred, "identity")
        .expect("identity binding type must be inferred");
    let call_ty = infer_call_expression_type(
        &db,
        index_module,
        inferred.resolve_type(&db, identity_ty),
        Vec::from([InferredTypeData::Number]),
    );

    assert!(is_inferred_number(&db, call_ty));
}

#[test]
fn test_infer_call_expression_type_substitutes_chained_generic_defaults() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            export declare function fallback<T = string, U = T>(): U;
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let index_module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, index_module).expect("types must be inferred");
    let fallback_ty = inferred_binding_ty_by_name(&db, index_module, inferred, "fallback")
        .expect("fallback binding type must be inferred");
    let call_ty = infer_call_expression_type(
        &db,
        index_module,
        inferred.resolve_type(&db, fallback_ty),
        Vec::new(),
    );

    assert!(
        is_inferred_string(&db, call_ty),
        "expected the chained defaults to resolve to string, got {}",
        format_inferred_type(&db, call_ty)
    );
    assert_inferred_type_snapshot(
        "test_infer_call_expression_type_substitutes_chained_generic_defaults",
        &db,
        &fs,
    );
}

#[test]
fn test_infer_call_expression_type_substitutes_chained_generic_default_from_argument() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            export declare function pick<T = string, U = T>(value: T): U;
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let index_module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, index_module).expect("types must be inferred");
    let pick_ty = inferred_binding_ty_by_name(&db, index_module, inferred, "pick")
        .expect("pick binding type must be inferred");
    let call_ty = infer_call_expression_type(
        &db,
        index_module,
        inferred.resolve_type(&db, pick_ty),
        Vec::from([InferredTypeData::Number]),
    );

    assert!(
        is_inferred_number(&db, call_ty),
        "expected the default to follow the bound argument, got {}",
        format_inferred_type(&db, call_ty)
    );
    assert_inferred_type_snapshot(
        "test_infer_call_expression_type_substitutes_chained_generic_default_from_argument",
        &db,
        &fs,
    );
}

#[test]
fn test_infer_call_expression_type_deduplicates_substituted_union_return_type() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            export function maybeString<T>(value: T): T | string {
                return value;
            }
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let index_module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, index_module).expect("types must be inferred");
    let maybe_string_ty = inferred_binding_ty_by_name(&db, index_module, inferred, "maybeString")
        .expect("maybeString binding type must be inferred");
    let call_ty = infer_call_expression_type(
        &db,
        index_module,
        inferred.resolve_type(&db, maybe_string_ty),
        Vec::from([InferredTypeData::String]),
    );

    assert!(is_inferred_string(&db, call_ty));
    assert_inferred_type_snapshot(
        "test_infer_call_expression_type_deduplicates_substituted_union_return_type",
        &db,
        &fs,
    );
}

#[test]
fn test_infer_call_expression_type_substitutes_callback_generic_return_type() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            export function run<T>(cb: () => T): T {
                return cb();
            }

            export function readString(): string {
                return "value";
            }
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let index_module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, index_module).expect("types must be inferred");
    let run_ty = inferred_binding_ty_by_name(&db, index_module, inferred, "run")
        .expect("run binding type must be inferred");
    let read_string_ty = inferred_binding_ty_by_name(&db, index_module, inferred, "readString")
        .expect("readString binding type must be inferred");
    let call_ty = infer_call_expression_type(
        &db,
        index_module,
        inferred.resolve_type(&db, run_ty),
        Vec::from([inferred.resolve_type(&db, read_string_ty)]),
    );

    assert!(is_inferred_string(&db, call_ty));
}

#[test]
fn test_infer_call_expression_type_substitutes_nested_generic_return_type() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            export function wrap<T>(value: T): Promise<T> {
                return Promise.resolve(value);
            }
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let index_module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, index_module).expect("types must be inferred");
    let wrap_ty = inferred_binding_ty_by_name(&db, index_module, inferred, "wrap")
        .expect("wrap binding type must be inferred");
    let call_ty = infer_call_expression_type(
        &db,
        index_module,
        inferred.resolve_type(&db, wrap_ty),
        Vec::from([InferredTypeData::Number]),
    );
    let InferredTypeData::InstanceOf(instance) = call_ty else {
        panic!("wrap must return a Promise instance, got {call_ty:?}");
    };

    assert!(call_ty.is_promise_instance(&db));
    assert!(
        instance
            .type_parameters(&db)
            .iter()
            .any(|ty| is_inferred_number(&db, *ty))
    );
    assert_inferred_type_snapshot(
        "test_infer_call_expression_type_substitutes_nested_generic_return_type",
        &db,
        &fs,
    );
}

#[test]
fn test_infer_call_expression_type_substitutes_generic_in_function_return_type() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            export function wrap<T>(value: T): () => T {
                return () => value;
            }
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, module).expect("types must be inferred");
    let wrap_ty = inferred_binding_ty_by_name(&db, module, inferred, "wrap")
        .expect("wrap binding type must be inferred");
    let call_ty = infer_call_expression_type(
        &db,
        module,
        inferred.resolve_type(&db, wrap_ty),
        Vec::from([InferredTypeData::Number]),
    );
    let InferredTypeData::Function(function) = call_ty else {
        panic!("wrap must return a function, got {call_ty:?}");
    };
    let InferredReturnType::Type(return_ty) = function.return_type(&db) else {
        panic!("nested function return type must be inferred");
    };

    assert!(is_inferred_number(&db, *return_ty));
}

#[test]
fn test_infer_call_expression_type_substitutes_multiple_generics_inside_union_return_type() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            export function pair<T, U>(left: T, right: U): Promise<T | U> {
                return Promise.resolve(left as T | U);
            }
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let index_module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, index_module).expect("types must be inferred");
    let pair_ty = inferred_binding_ty_by_name(&db, index_module, inferred, "pair")
        .expect("pair binding type must be inferred");
    let call_ty = infer_call_expression_type(
        &db,
        index_module,
        inferred.resolve_type(&db, pair_ty),
        Vec::from([InferredTypeData::String, InferredTypeData::Number]),
    );

    assert!(is_inferred_promise_with_type_parameter(
        &db,
        call_ty,
        |ty| { contains_inferred_string(&db, ty) && contains_inferred_number(&db, ty) }
    ));
    assert_inferred_type_snapshot(
        "test_infer_call_expression_type_substitutes_multiple_generics_inside_union_return_type",
        &db,
        &fs,
    );
}

#[test]
fn test_infer_call_expression_type_substitutes_generic_inside_intersection_return_type() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            type WithName = {
                name: string;
            };

            export function withName<T>(value: T): T & WithName {
                return value as T & WithName;
            }

            export function readValue(): { value: number } {
                return { value: 1 };
            }
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let index_module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, index_module).expect("types must be inferred");
    let with_name_ty = inferred_binding_ty_by_name(&db, index_module, inferred, "withName")
        .expect("withName binding type must be inferred");
    let read_value_ty =
        inferred_function_return_ty_by_name(&db, index_module, inferred, "readValue")
            .expect("readValue return type must be inferred");
    let call_ty = infer_call_expression_type(
        &db,
        index_module,
        inferred.resolve_type(&db, with_name_ty),
        Vec::from([read_value_ty]),
    );
    let InferredTypeData::Object(object) = call_ty else {
        panic!("withName call must return a normalized object, got {call_ty:?}");
    };
    assert_eq!(object.members(&db).len(), 2);

    let name_ty = inferred
        .find_member_type(&db, call_ty, "name")
        .expect("normalized call return must expose WithName.name");
    assert!(is_inferred_string(&db, name_ty));

    let value_ty = inferred
        .find_member_type(&db, call_ty, "value")
        .expect("normalized call return must expose readValue.value");
    assert!(is_inferred_number(&db, value_ty));
    assert_inferred_type_snapshot(
        "test_infer_call_expression_type_substitutes_generic_inside_intersection_return_type",
        &db,
        &fs,
    );
}

#[test]
fn test_member_lookup_reuses_recursive_generic_instantiations() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            type Recursive<T, Recurse extends boolean = true> = Recurse extends true
                ? Recursive<T, false> | { value: T }
                : { value: T };
            export declare function read(): Recursive<string> | Recursive<number>;
        "#,
    );
    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db.module_for_path(Utf8Path::new("/src/index.ts")).unwrap();
    let inferred = infer_module_types(&db, module).unwrap();
    let ty = inferred_function_return_ty_by_name(&db, module, inferred, "read").unwrap();
    let value = inferred.find_member_type(&db, ty, "value").unwrap();
    assert!(contains_inferred_string(&db, value), "got {value:?}");
    assert!(contains_inferred_number(&db, value), "got {value:?}");
    assert_ne!(value, InferredTypeData::Unknown);
}

#[test]
fn test_member_lookup_preserves_recursive_argument_swaps() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            type Recursive<T, U> = T extends string
                ? { value: T } | Recursive<U, T>
                : { value: T };
            export declare function read(): Recursive<string, number>;
        "#,
    );
    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db.module_for_path(Utf8Path::new("/src/index.ts")).unwrap();
    let inferred = infer_module_types(&db, module).unwrap();
    let ty = inferred_function_return_ty_by_name(&db, module, inferred, "read").unwrap();
    let value = inferred.find_member_type(&db, ty, "value").unwrap();
    assert!(contains_inferred_string(&db, value), "got {value:?}");
    assert!(contains_inferred_number(&db, value), "got {value:?}");
    assert_ne!(value, InferredTypeData::Unknown);
}

#[test]
fn test_member_lookup_selects_conditional_branch_lazily() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            type Pick<T> = T extends { kind: "text" } ? { value: string } : { value: number };
            interface Text { kind: "text"; body: string; size: number }
            interface Count { kind: "count"; total: number }
            export declare function readText(): Pick<Text>;
            export declare function readCount(): Pick<Count>;
            export declare function readEither(): Pick<Text | Count>;
        "#,
    );
    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db.module_for_path(Utf8Path::new("/src/index.ts")).unwrap();
    let inferred = infer_module_types(&db, module).unwrap();

    for (function, has_string, has_number) in [
        ("readText", true, false),
        ("readCount", false, true),
        ("readEither", true, true),
    ] {
        let ty = inferred_function_return_ty_by_name(&db, module, inferred, function).unwrap();
        let value = inferred.find_member_type(&db, ty, "value").unwrap();
        assert_eq!(
            contains_inferred_string(&db, value),
            has_string,
            "{function}"
        );
        assert_eq!(
            contains_inferred_number(&db, value),
            has_number,
            "{function}"
        );
    }
}

#[test]
fn test_member_lookup_distributes_conditional_over_boolean() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            type Flagged<T> = T extends true ? { value: string } : { value: number };
            export declare function readTrue(): Flagged<true>;
            export declare function readFalse(): Flagged<false>;
            export declare function readBoolean(): Flagged<boolean>;
        "#,
    );
    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db.module_for_path(Utf8Path::new("/src/index.ts")).unwrap();
    let inferred = infer_module_types(&db, module).unwrap();

    for (function, has_string, has_number) in [
        ("readTrue", true, false),
        ("readFalse", false, true),
        ("readBoolean", true, true),
    ] {
        let ty = inferred_function_return_ty_by_name(&db, module, inferred, function).unwrap();
        let value = inferred.find_member_type(&db, ty, "value").unwrap();
        assert_eq!(
            contains_inferred_string(&db, value),
            has_string,
            "{function}"
        );
        assert_eq!(
            contains_inferred_number(&db, value),
            has_number,
            "{function}"
        );
    }
}

#[test]
fn test_member_lookup_selects_conditional_branch_by_interface_key() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            interface Tables { a: { id: string }; b: { id: string } }
            interface Builder<DB, TB extends keyof DB, O> {
                join<TE extends string>(table: TE): Joined<DB, TB, O, TE>;
                execute(): Promise<O[]>;
            }
            type Joined<DB, TB extends keyof DB, O, TE extends string> = TE extends keyof DB
                ? Builder<DB, TB | TE, O>
                : { missing: TE };
            declare const builder: Builder<Tables, "a", number>;
            export const known = builder.join("b");
            export const chained = builder.join("b").join("a");
            export const missing = builder.join("c");
        "#,
    );
    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db.module_for_path(Utf8Path::new("/src/index.ts")).unwrap();
    let inferred = infer_module_types(&db, module).unwrap();

    for (binding, has_execute, has_missing) in [
        ("known", true, false),
        ("chained", true, false),
        ("missing", false, true),
    ] {
        let ty = inferred_binding_ty_by_name(&db, module, inferred, binding).unwrap();
        for (member, expected) in [("execute", has_execute), ("missing", has_missing)] {
            let found = inferred
                .find_member_type(&db, ty, member)
                .is_some_and(|ty| ty != InferredTypeData::Unknown);
            assert_eq!(found, expected, "{binding}.{member}");
        }
    }
}

#[test]
fn test_member_lookup_applies_inherited_bindings_once() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            interface Base<V> { value: V }
            interface Outer<T, U> extends Base<T> {}
            export declare function read<U>(): Outer<U, string>;
        "#,
    );
    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db.module_for_path(Utf8Path::new("/src/index.ts")).unwrap();
    let inferred = infer_module_types(&db, module).unwrap();
    let function = inferred_binding_ty_by_name(&db, module, inferred, "read").unwrap();
    let InferredTypeData::Function(function) = inferred.resolve_type(&db, function) else {
        panic!("expected a function");
    };
    let ty = inferred_function_return_ty_by_name(&db, module, inferred, "read").unwrap();
    let value = inferred.find_member_type(&db, ty, "value").unwrap();
    assert_eq!(
        normalize_type(&db, module, value),
        InferredTypeData::instance_of(&db, function.type_parameters(&db)[0], Box::default(),)
    );
}

#[test]
fn test_member_lookup_substitutes_before_evaluating_indexed_access() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            type Box<T extends unknown[]> = { value: T[number] } | { value: number };
            declare const box: Box<string[]>;
            export const value = box.value;
        "#,
    );
    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db.module_for_path(Utf8Path::new("/src/index.ts")).unwrap();
    let inferred = infer_module_types(&db, module).unwrap();
    let value = inferred_binding_ty_by_name(&db, module, inferred, "value").unwrap();
    let value = normalize_type(&db, module, value);
    assert!(contains_inferred_string(&db, value), "got {value:?}");
    assert!(contains_inferred_number(&db, value), "got {value:?}");
}

#[test]
fn test_member_lookup_rebinds_same_named_inherited_parameters() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            interface Base<T> { value: T }
            interface Derived<T> extends Base<null> { own: T }
            declare const derived: Derived<number>;
            export const inherited = derived.value;
            export const own = derived.own;
        "#,
    );
    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db.module_for_path(Utf8Path::new("/src/index.ts")).unwrap();
    let inferred = infer_module_types(&db, module).unwrap();
    let inherited = inferred_binding_ty_by_name(&db, module, inferred, "inherited").unwrap();
    assert_eq!(
        normalize_type(&db, module, inherited),
        InferredTypeData::Null
    );
    let own = inferred_binding_ty_by_name(&db, module, inferred, "own").unwrap();
    assert_eq!(normalize_type(&db, module, own), InferredTypeData::Number);
}

#[test]
fn test_infer_module_types_reads_members_of_distinct_mapped_type_instances() {
    // Module inference reuses mapped types evaluated during member lookup.
    // Reads on instances with different type arguments must not share results.
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            type Mapped<T> = { [K in keyof T]: T[K] };
            declare function make<T>(value: T): Mapped<T>;
            const first = make({ A: 1, B: "b" });
            const second = make({ A: true });
            export const firstA = first.A;
            export const firstB = first.B;
            export const firstAAgain = first.A;
            export const secondA = second.A;
            export const secondB = second.B;
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, module).expect("types must be inferred");

    for (name, expected) in [
        ("firstA", "number: 1"),
        ("firstB", "string: b"),
        ("firstAAgain", "number: 1"),
        ("secondA", "bool: true"),
        ("secondB", "unknown"),
    ] {
        let ty = inferred_binding_ty_by_name(&db, module, inferred, name)
            .expect("binding type must be inferred");
        assert_eq!(format_inferred_type(&db, ty), expected, "{name}");
    }
}

#[test]
fn test_infer_module_types_skips_mapped_types_with_literal_indexed_keys() {
    // Indexing with a literal is not evaluated, so these mapped types have no
    // members to find, whatever their type arguments are.
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            type ByElement<T> = { [K in T[0]]: number };
            type ByColumns<T> = { [K in keyof T["columns"]]: number };
            declare function byElement<T>(value: T): ByElement<T>;
            declare function byColumns<T>(value: T): ByColumns<T>;
            export const element = byElement(["A"] as const).A;
            export const column = byColumns({ columns: { A: 1 } }).A;
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, module).expect("types must be inferred");

    for name in ["element", "column"] {
        let ty = inferred_binding_ty_by_name(&db, module, inferred, name)
            .expect("binding type must be inferred");
        assert_eq!(format_inferred_type(&db, ty), "unknown", "{name}");
    }
}

#[test]
fn test_infer_module_types_substitutes_mapped_type_alias_arguments() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            type Source = { A: number; B: string };
            type Mapped<T> = { [K in keyof T]: T[K] };
            type Boxed<T> = { [K in keyof T]: { value: T[K] } };

            export function readMapped(value: Mapped<Source>) {
                return value.B;
            }

            export function readBoxed(value: Boxed<Source>) {
                return value.A.value;
            }

            declare function produce<T>(value: T): Mapped<T>;
            export const produced = produce({ A: 1 }).A;
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, module).expect("types must be inferred");

    let mapped_ty = inferred_function_return_ty_by_name(&db, module, inferred, "readMapped")
        .expect("readMapped return type must be inferred");
    assert!(
        is_inferred_string(&db, mapped_ty),
        "{}",
        format_inferred_type(&db, mapped_ty)
    );

    let boxed_ty = inferred_function_return_ty_by_name(&db, module, inferred, "readBoxed")
        .expect("readBoxed return type must be inferred");
    assert!(
        is_inferred_number(&db, boxed_ty),
        "{}",
        format_inferred_type(&db, boxed_ty)
    );

    let produced_ty = inferred_binding_ty_by_name(&db, module, inferred, "produced")
        .expect("produced binding type must be inferred");
    let produced_ty = normalize_type(&db, module, produced_ty);
    assert!(
        is_inferred_number(&db, produced_ty),
        "{}",
        format_inferred_type(&db, produced_ty)
    );
}

#[test]
fn test_infer_call_expression_type_substitutes_inline_mapped_return_type() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            declare function nullable<T>(value: T): { [K in keyof T]: T[K] | null };
            declare function optional<T>(value: T): { [K in keyof T]?: T[K] };
            type Source = { A: number; B: string };
            declare const source: Source;
            export const nullableA = nullable(source).A;
            export const optionalB = optional(source).B;
            export const literalA = nullable({ A: true }).A;
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, module).expect("types must be inferred");

    let nullable_a = inferred_binding_ty_by_name(&db, module, inferred, "nullableA")
        .expect("nullableA binding type must be inferred");
    let nullable_a = normalize_type(&db, module, nullable_a);
    assert!(
        contains_inferred_number(&db, nullable_a),
        "{}",
        format_inferred_type(&db, nullable_a)
    );
    assert!(
        contains_inferred_null(&db, nullable_a),
        "{}",
        format_inferred_type(&db, nullable_a)
    );

    let optional_b = inferred_binding_ty_by_name(&db, module, inferred, "optionalB")
        .expect("optionalB binding type must be inferred");
    let optional_b = normalize_type(&db, module, optional_b);
    assert!(
        contains_inferred_string(&db, optional_b),
        "{}",
        format_inferred_type(&db, optional_b)
    );
    assert!(
        contains_inferred_undefined(&db, optional_b),
        "{}",
        format_inferred_type(&db, optional_b)
    );

    let literal_a = inferred_binding_ty_by_name(&db, module, inferred, "literalA")
        .expect("literalA binding type must be inferred");
    let literal_a = normalize_type(&db, module, literal_a);
    assert!(
        contains_inferred_boolean(&db, literal_a),
        "{}",
        format_inferred_type(&db, literal_a)
    );
    assert!(
        contains_inferred_null(&db, literal_a),
        "{}",
        format_inferred_type(&db, literal_a)
    );
}

#[test]
fn test_class_method_type_parameters_resolve_in_method_scope() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            interface Tables {
                payments: string;
            }

            declare class DeclaredQuery<DB> {
                pick<TE extends keyof DB>(from: TE): TE;
            }

            class Query<DB> {
                pick<TE extends keyof DB>(from: TE): TE {
                    return from;
                }
            }

            declare const declared: DeclaredQuery<Tables>;
            declare const query: Query<Tables>;
            export const declaredPicked = declared.pick("payments");
            export const picked = query.pick("payments");
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let index_module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, index_module).expect("types must be inferred");

    for name in ["declaredPicked", "picked"] {
        let ty = inferred_binding_ty_by_name(&db, index_module, inferred, name)
            .expect("binding type must be inferred");
        let ty = inferred.resolve_type(&db, ty);
        assert!(
            is_inferred_string_literal(&db, ty, "payments"),
            "{name} must be \"payments\", got {}",
            format_inferred_type(&db, ty)
        );
    }
}

#[test]
fn test_class_method_type_parameter_shadows_class_type_parameter() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            declare class DeclaredFactory<T> {
                create<T = string>(): T;
                outer(): T;
            }

            class Factory<T> {
                create<T = string>(): T {
                    return undefined as T;
                }
                outer(): T {
                    return undefined as T;
                }
            }

            declare const declared: DeclaredFactory<number>;
            declare const factory: Factory<number>;
            export const declaredExplicit = declared.create<boolean>();
            export const declaredDefaulted = declared.create();
            export const declaredOuter = declared.outer();
            export const explicit = factory.create<boolean>();
            export const defaulted = factory.create();
            export const outer = factory.outer();
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let index_module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, index_module).expect("types must be inferred");
    let binding_ty = |name: &str| {
        let ty = inferred_binding_ty_by_name(&db, index_module, inferred, name)
            .expect("binding type must be inferred");
        inferred.resolve_type(&db, ty)
    };

    for name in ["declaredExplicit", "explicit"] {
        let ty = binding_ty(name);
        assert!(
            is_inferred_boolean(&db, ty),
            "{name} must be boolean, got {}",
            format_inferred_type(&db, ty)
        );
    }
    for name in ["declaredDefaulted", "defaulted"] {
        let ty = binding_ty(name);
        assert!(
            is_inferred_string(&db, ty),
            "{name} must be string, got {}",
            format_inferred_type(&db, ty)
        );
    }
    for name in ["declaredOuter", "outer"] {
        let ty = binding_ty(name);
        assert!(
            is_inferred_number(&db, ty),
            "{name} must be number, got {}",
            format_inferred_type(&db, ty)
        );
    }
}

#[test]
fn test_generic_class_method_computed_name_resolves_in_class_scope() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            const key = "run";

            declare class DeclaredRunner {
                [key]<T>(key: T): T;
            }

            class Runner {
                [key]<T>(key: T): T {
                    return key;
                }
            }

            declare const declared: DeclaredRunner;
            declare const runner: Runner;
            export const declaredRan = declared.run(1);
            export const ran = runner.run(1);
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let index_module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, index_module).expect("types must be inferred");

    for name in ["declaredRan", "ran"] {
        let ty = inferred_binding_ty_by_name(&db, index_module, inferred, name)
            .expect("binding type must be inferred");
        let ty = inferred.resolve_type(&db, ty);
        assert!(
            is_inferred_number(&db, ty),
            "{name} must be number, got {}",
            format_inferred_type(&db, ty)
        );
    }
}

#[test]
fn test_infer_generic_optional_nullable_callback_with_promise_like_return() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            interface Details {
                details: string;
            }

            declare class Task<T> extends Promise<T> {
                catch<TResult = never>(
                    onrejected?: ((reason: unknown) => TResult | PromiseLike<TResult>) | null,
                ): Task<T | TResult>;
            }

            declare function prime(): Task<Details>;
            declare function plain(): Promise<Details>;
            declare function fallbackPromiseLike(): PromiseLike<string>;

            export async function run() {
                const taskSync = await prime().catch(() => null);
                const taskAsync = await prime().catch(async () => null);
                const taskPromiseLike = await prime().catch(() => fallbackPromiseLike());
                const plainSync = await plain().catch(() => null);
                const plainPromiseLike = await plain().catch(() => fallbackPromiseLike());
                const taskOmitted = await prime().catch();
                const taskNullArg = await prime().catch(null);
                const taskUndefinedArg = await prime().catch(undefined);
                return {
                    taskSync,
                    taskAsync,
                    taskPromiseLike,
                    plainSync,
                    plainPromiseLike,
                    taskOmitted,
                    taskNullArg,
                    taskUndefinedArg,
                };
            }
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, module).expect("types must be inferred");
    let binding_ty = |name: &str| {
        let ty = inferred_binding_ty_by_name(&db, module, inferred, name)
            .unwrap_or_else(|| panic!("{name} binding type must be inferred"));
        normalize_type(&db, module, ty)
    };

    for name in ["taskSync", "taskAsync", "plainSync"] {
        let ty = binding_ty(name);
        assert!(
            contains_inferred_null(&db, ty),
            "{name} must include null, got {}",
            format_inferred_type(&db, ty)
        );
        assert!(
            inferred.find_member_type(&db, ty, "details").is_some(),
            "{name} must preserve Details, got {}",
            format_inferred_type(&db, ty)
        );
    }

    for name in ["taskPromiseLike", "plainPromiseLike"] {
        let ty = binding_ty(name);
        assert!(
            contains_inferred_string(&db, ty),
            "{name} must unwrap PromiseLike<string>, got {}",
            format_inferred_type(&db, ty)
        );
        assert!(
            inferred.find_member_type(&db, ty, "details").is_some(),
            "{name} must preserve Details, got {}",
            format_inferred_type(&db, ty)
        );
    }

    for name in ["taskOmitted", "taskNullArg", "taskUndefinedArg"] {
        let ty = binding_ty(name);
        assert!(
            !contains_inferred_null(&db, ty),
            "{name} must fall back to never without null, got {}",
            format_inferred_type(&db, ty)
        );
        assert!(
            !contains_inferred_undefined(&db, ty),
            "{name} must fall back to never without undefined, got {}",
            format_inferred_type(&db, ty)
        );
        assert!(
            inferred.find_member_type(&db, ty, "details").is_some(),
            "{name} must remain Details, got {}",
            format_inferred_type(&db, ty)
        );
    }
}

#[test]
fn test_infer_generic_nullable_callback_edge_cases() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            type Handler<T> = () => T | PromiseLike<T>;
            type Loop = Loop | null;

            declare function withAlias<T = never>(cb?: Handler<T> | null): T;
            declare function withChainedDefault<T = never, U = T>(
                cb?: ((reason: unknown) => T | PromiseLike<T>) | null,
            ): U;
            declare function withMixed<T = never>(cb: string | (() => T)): T;
            declare function withMultipleCallables<T = never>(
                cb: (() => T) | ((x: number) => T),
            ): T;
            declare function withLoop<T = never>(cb: Loop): T;

            declare class OverloadedTask<T> extends Promise<T> {
                catch<TResult = never>(
                    onrejected?: ((reason: unknown) => TResult | PromiseLike<TResult>) | null,
                ): OverloadedTask<T | TResult>;
                catch<TResult = never>(
                    tag: string,
                    onrejected?: ((reason: unknown) => TResult | PromiseLike<TResult>) | null,
                ): OverloadedTask<T | TResult>;
            }
            declare function overloadedPrime(): OverloadedTask<number>;

            export const aliasSync = withAlias(() => 42);
            export const aliasAsync = withAlias(async () => "ok");
            export const aliasNull = withAlias(null);
            export const chainedInferred = withChainedDefault(() => null);
            export const chainedDefault = withChainedDefault();
            export const mixedFallback = withMixed(() => 42);
            export const multipleFallback = withMultipleCallables(() => 42);
            export const loopFallback = withLoop(null);

            export async function runOverloaded() {
                const overloadedAsync = await overloadedPrime().catch(async () => null);
                return overloadedAsync;
            }
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, module).expect("types must be inferred");
    let binding_ty = |name: &str| {
        let ty = inferred_binding_ty_by_name(&db, module, inferred, name)
            .unwrap_or_else(|| panic!("{name} binding type must be inferred"));
        normalize_type(&db, module, ty)
    };

    assert!(
        is_inferred_number_literal(&db, binding_ty("aliasSync"), "42"),
        "aliasSync got {}",
        format_inferred_type(&db, binding_ty("aliasSync"))
    );
    assert!(
        is_inferred_string_literal(&db, binding_ty("aliasAsync"), "ok"),
        "aliasAsync got {}",
        format_inferred_type(&db, binding_ty("aliasAsync"))
    );
    assert_eq!(binding_ty("aliasNull"), InferredTypeData::NeverKeyword);
    assert_eq!(binding_ty("chainedInferred"), InferredTypeData::Null);
    assert_eq!(binding_ty("chainedDefault"), InferredTypeData::NeverKeyword);
    assert_eq!(binding_ty("mixedFallback"), InferredTypeData::NeverKeyword);
    assert_eq!(
        binding_ty("multipleFallback"),
        InferredTypeData::NeverKeyword
    );
    assert_eq!(binding_ty("loopFallback"), InferredTypeData::NeverKeyword);

    let overloaded_async = binding_ty("overloadedAsync");
    assert!(
        contains_inferred_number(&db, overloaded_async),
        "overloadedAsync must include number, got {}",
        format_inferred_type(&db, overloaded_async)
    );
    assert!(
        contains_inferred_null(&db, overloaded_async),
        "overloadedAsync must include null, got {}",
        format_inferred_type(&db, overloaded_async)
    );
}

#[test]
fn test_overload_selection_checks_mixed_sync_or_promise_like_return_compatibility() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            declare function pick(cb: () => string | PromiseLike<number>): "first";
            declare function pick(cb: () => Promise<boolean>): "second";

            declare function wrap<T>(cb: () => T | PromiseLike<T>): T;
            declare function wrap<T>(tag: string, cb: () => T | PromiseLike<T>): T;

            declare function returnsPromiseBoolean(): Promise<boolean>;
            declare function returnsPromiseLikeNumber(): PromiseLike<number>;
            declare function returnsStringOrPromiseNumber(): string | Promise<number>;

            export const selectedPromiseBoolean = pick(() => returnsPromiseBoolean());
            export const selectedAsyncBoolean = pick(async () => true);
            export const selectedSyncString = pick(() => "ok");
            export const selectedAsyncNumber = pick(async () => 42);
            export const selectedPromiseLikeNumber = pick(() => returnsPromiseLikeNumber());
            export const selectedMixedValid = pick(() => returnsStringOrPromiseNumber());

            export const wrappedPromise = wrap(() => returnsPromiseBoolean());
            export const wrappedPromiseLike = wrap(() => returnsPromiseLikeNumber());
            export const wrappedSync = wrap(() => "hello");
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, module).expect("types must be inferred");
    let binding_ty = |name: &str| {
        let ty = inferred_binding_ty_by_name(&db, module, inferred, name)
            .unwrap_or_else(|| panic!("{name} binding type must be inferred"));
        normalize_type(&db, module, ty)
    };

    for name in ["selectedPromiseBoolean", "selectedAsyncBoolean"] {
        let ty = binding_ty(name);
        assert!(
            is_inferred_string_literal(&db, ty, "second"),
            "{name} must select the second overload, got {}",
            format_inferred_type(&db, ty)
        );
    }

    for name in [
        "selectedSyncString",
        "selectedAsyncNumber",
        "selectedPromiseLikeNumber",
        "selectedMixedValid",
    ] {
        let ty = binding_ty(name);
        assert!(
            is_inferred_string_literal(&db, ty, "first"),
            "{name} must select the first overload, got {}",
            format_inferred_type(&db, ty)
        );
    }

    let wrapped_promise = binding_ty("wrappedPromise");
    assert!(
        is_inferred_boolean(&db, wrapped_promise),
        "wrappedPromise must infer boolean, got {}",
        format_inferred_type(&db, wrapped_promise)
    );
    let wrapped_promise_like = binding_ty("wrappedPromiseLike");
    assert!(
        is_inferred_number(&db, wrapped_promise_like),
        "wrappedPromiseLike must infer number, got {}",
        format_inferred_type(&db, wrapped_promise_like)
    );
    let wrapped_sync = binding_ty("wrappedSync");
    assert!(
        is_inferred_string_literal(&db, wrapped_sync, "hello"),
        "wrappedSync must infer \"hello\", got {}",
        format_inferred_type(&db, wrapped_sync)
    );
}

#[test]
fn test_overload_selection_recognizes_all_promise_like_return_unions() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            type AnyPromise<T> = Promise<T> | PromiseLike<T>;
            type Cyclic = Cyclic | Cyclic;

            declare function selectFromUnionArg(cb: () => PromiseLike<number>): "promise";
            declare function selectFromUnionArg(cb: () => number): "sync";

            declare function selectFromUnionParam(
                cb: () => Promise<number> | PromiseLike<number>,
            ): "promise";
            declare function selectFromUnionParam(cb: () => number): "sync";

            declare function returnsPromise(): Promise<number>;
            declare function returnsPromiseLike(): PromiseLike<number>;
            declare function returnsEitherPromise(): Promise<number> | PromiseLike<number>;
            declare function returnsAliasedPromise(): AnyPromise<number>;
            declare function returnsNumber(): number;
            declare function returnsCyclic(): Cyclic;

            export const argUnionToPromiseLike = selectFromUnionArg(() => returnsEitherPromise());
            export const argAliasUnionToPromiseLike = selectFromUnionArg(() =>
                returnsAliasedPromise(),
            );
            export const argSyncToPromiseLike = selectFromUnionArg(() => returnsNumber());

            export const paramUnionFromPromise = selectFromUnionParam(() => returnsPromise());
            export const paramUnionFromPromiseLike = selectFromUnionParam(() =>
                returnsPromiseLike(),
            );
            export const paramUnionFromEither = selectFromUnionParam(() => returnsEitherPromise());
            export const paramUnionFromSync = selectFromUnionParam(() => returnsNumber());
            export const paramUnionFromCyclic = selectFromUnionParam(() => returnsCyclic());
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, module).expect("types must be inferred");
    let binding_ty = |name: &str| {
        let ty = inferred_binding_ty_by_name(&db, module, inferred, name)
            .unwrap_or_else(|| panic!("{name} binding type must be inferred"));
        normalize_type(&db, module, ty)
    };

    for name in [
        "argUnionToPromiseLike",
        "argAliasUnionToPromiseLike",
        "paramUnionFromPromise",
        "paramUnionFromPromiseLike",
        "paramUnionFromEither",
        "paramUnionFromCyclic",
    ] {
        let ty = binding_ty(name);
        assert!(
            is_inferred_string_literal(&db, ty, "promise"),
            "{name} must select the promise overload, got {}",
            format_inferred_type(&db, ty)
        );
    }

    for name in ["argSyncToPromiseLike", "paramUnionFromSync"] {
        let ty = binding_ty(name);
        assert!(
            is_inferred_string_literal(&db, ty, "sync"),
            "{name} must select the sync overload, got {}",
            format_inferred_type(&db, ty)
        );
    }
}

#[test]
fn test_generic_class_constructor_infers_promise_and_promise_like_callback_return() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            declare class DeclaredBox<T> {
                value: T;
                constructor(producer: () => T | PromiseLike<T>);
            }

            class RuntimeBox<T> {
                value: T;
                constructor(producer?: (() => T | PromiseLike<T>) | null) {
                    this.value = undefined as T;
                }
            }

            declare function returnsPromiseString(): Promise<string>;
            declare function returnsPromiseLikeNumber(): PromiseLike<number>;

            export const declaredFromPromise = new DeclaredBox(() => returnsPromiseString()).value;
            export const declaredFromAsync = new DeclaredBox(async () => "ok").value;
            export const declaredFromPromiseLike = new DeclaredBox(() =>
                returnsPromiseLikeNumber(),
            ).value;
            export const declaredFromSync = new DeclaredBox(() => true).value;

            export const runtimeFromPromise = new RuntimeBox(() => returnsPromiseString()).value;
            export const runtimeFromPromiseLike = new RuntimeBox(() =>
                returnsPromiseLikeNumber(),
            ).value;
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, module).expect("types must be inferred");
    let binding_ty = |name: &str| {
        let ty = inferred_binding_ty_by_name(&db, module, inferred, name)
            .unwrap_or_else(|| panic!("{name} binding type must be inferred"));
        normalize_type(&db, module, ty)
    };

    for name in ["declaredFromPromise", "runtimeFromPromise"] {
        let ty = binding_ty(name);
        assert!(
            is_inferred_string(&db, ty),
            "{name} must infer string, got {}",
            format_inferred_type(&db, ty)
        );
    }

    let declared_from_async = binding_ty("declaredFromAsync");
    assert!(
        is_inferred_string_literal(&db, declared_from_async, "ok"),
        "declaredFromAsync must infer \"ok\", got {}",
        format_inferred_type(&db, declared_from_async)
    );

    for name in ["declaredFromPromiseLike", "runtimeFromPromiseLike"] {
        let ty = binding_ty(name);
        assert!(
            is_inferred_number(&db, ty),
            "{name} must infer number, got {}",
            format_inferred_type(&db, ty)
        );
    }

    let declared_from_sync = binding_ty("declaredFromSync");
    assert!(
        is_inferred_boolean(&db, declared_from_sync),
        "declaredFromSync must infer boolean, got {}",
        format_inferred_type(&db, declared_from_sync)
    );
}

#[test]
fn test_overload_selection_checks_promise_directionality_payload_unknown_and_sync_members() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            declare function selectSyncMember(
                cb: () => { then: number } | PromiseLike<number>,
            ): "first";
            declare function selectSyncMember(cb: () => Promise<boolean>): "second";

            declare function selectDirection(cb: () => Promise<number>): "promise";
            declare function selectDirection(cb: () => PromiseLike<number>): "promiseLike";

            declare function selectMixedDirection(cb: () => string | Promise<number>): "promise";
            declare function selectMixedDirection(cb: () => PromiseLike<number>): "promiseLike";

            declare function selectUnknown(cb: () => unknown): "unknown";
            declare function selectUnknown(cb: () => void): "void";

            declare function selectConcrete(cb: () => string): "string";
            declare function selectConcrete(cb: () => PromiseLike<number>): "promiseLike";

            declare function selectPayload(cb: () => PromiseLike<number>): "number";
            declare function selectPayload(cb: () => Promise<boolean>): "boolean";

            declare function returnsPromiseNumber(): Promise<number>;
            declare function returnsPromiseBoolean(): Promise<boolean>;
            declare function returnsPromiseLikeNumber(): PromiseLike<number>;

            export const syncMemberMismatch = selectSyncMember(() => returnsPromiseBoolean());
            export const dirPromise = selectDirection(() => returnsPromiseNumber());
            export const dirPromiseLike = selectDirection(() => returnsPromiseLikeNumber());
            export const mixedDirPromise = selectMixedDirection(() => returnsPromiseNumber());
            export const mixedDirPromiseLike = selectMixedDirection(() =>
                returnsPromiseLikeNumber(),
            );
            export const unknownFromPromiseLike = selectUnknown(() => returnsPromiseLikeNumber());
            export const unknownFromPromise = selectUnknown(() => returnsPromiseNumber());
            export const concreteRejectsPromiseLike = selectConcrete(() =>
                returnsPromiseLikeNumber(),
            );
            export const payloadMismatch = selectPayload(() => returnsPromiseBoolean());
            export const payloadCompatible = selectPayload(() => returnsPromiseNumber());
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, module).expect("types must be inferred");
    let binding_ty = |name: &str| {
        let ty = inferred_binding_ty_by_name(&db, module, inferred, name)
            .unwrap_or_else(|| panic!("{name} binding type must be inferred"));
        normalize_type(&db, module, ty)
    };

    for (name, expected) in [
        ("syncMemberMismatch", "second"),
        ("dirPromise", "promise"),
        ("dirPromiseLike", "promiseLike"),
        ("mixedDirPromise", "promise"),
        ("mixedDirPromiseLike", "promiseLike"),
        ("unknownFromPromiseLike", "unknown"),
        ("unknownFromPromise", "unknown"),
        ("concreteRejectsPromiseLike", "promiseLike"),
        ("payloadMismatch", "boolean"),
        ("payloadCompatible", "number"),
    ] {
        let ty = binding_ty(name);
        assert!(
            is_inferred_string_literal(&db, ty, expected),
            "{name} must select \"{expected}\", got {}",
            format_inferred_type(&db, ty)
        );
    }
}

#[test]
fn test_local_promise_like_without_then_is_not_classified_as_promise_like() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            interface PromiseLike<T> {
                value: T;
            }
            interface LocalThenable<T> extends PromiseLike<T> {
                tag: string;
            }

            declare function selectLocal(cb: () => PromiseLike<number>): "local";
            declare function selectLocal(cb: () => Promise<number>): "promise";

            declare function selectBuiltinPromise(cb: () => Promise<number>): "promise";
            declare function selectBuiltinPromise(cb: () => LocalThenable<number>): "localThenable";

            declare function returnsPromiseNumber(): Promise<number>;
            declare function returnsLocalPromiseLike(): PromiseLike<number>;
            declare function returnsLocalThenable(): LocalThenable<number>;

            export const selectedPromise = selectLocal(() => returnsPromiseNumber());
            export const selectedLocal = selectLocal(() => returnsLocalPromiseLike());
            export const selectedLocalThenable = selectBuiltinPromise(() => returnsLocalThenable());
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, module).expect("types must be inferred");
    let binding_ty = |name: &str| {
        let ty = inferred_binding_ty_by_name(&db, module, inferred, name)
            .unwrap_or_else(|| panic!("{name} binding type must be inferred"));
        normalize_type(&db, module, ty)
    };

    assert!(
        is_inferred_string_literal(&db, binding_ty("selectedPromise"), "promise"),
        "selectedPromise must select \"promise\", got {}",
        format_inferred_type(&db, binding_ty("selectedPromise"))
    );
    assert!(
        is_inferred_string_literal(&db, binding_ty("selectedLocal"), "local"),
        "selectedLocal must select \"local\", got {}",
        format_inferred_type(&db, binding_ty("selectedLocal"))
    );
    assert!(
        is_inferred_string_literal(&db, binding_ty("selectedLocalThenable"), "localThenable"),
        "selectedLocalThenable must select \"localThenable\", got {}",
        format_inferred_type(&db, binding_ty("selectedLocalThenable"))
    );
}

#[test]
fn test_infer_payload_from_union_of_promise_like_callback_returns() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            declare function wrap<T = never>(cb: () => T | PromiseLike<T>): T;

            declare class Box<T> {
                value: T;
                constructor(cb: () => T | PromiseLike<T>);
            }

            declare function returnsEitherPromise(): Promise<number> | PromiseLike<number>;
            declare function returnsMixedPromiseUnion(): Promise<number> | PromiseLike<string>;
            declare function returnsSyncOrPromise(): boolean | Promise<number>;

            export const fromEitherPromise = wrap(() => returnsEitherPromise());
            export const fromMixedPromiseUnion = wrap(() => returnsMixedPromiseUnion());
            export const fromSyncOrPromise = wrap(() => returnsSyncOrPromise());
            export const constructorFromEitherPromise = new Box(() => returnsEitherPromise()).value;
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, module).expect("types must be inferred");
    let binding_ty = |name: &str| {
        let ty = inferred_binding_ty_by_name(&db, module, inferred, name)
            .unwrap_or_else(|| panic!("{name} binding type must be inferred"));
        normalize_type(&db, module, ty)
    };

    for name in ["fromEitherPromise", "constructorFromEitherPromise"] {
        let ty = binding_ty(name);
        assert!(
            is_inferred_number(&db, ty),
            "{name} must infer number, got {}",
            format_inferred_type(&db, ty)
        );
    }

    let mixed_promise_union = binding_ty("fromMixedPromiseUnion");
    assert!(
        contains_inferred_number(&db, mixed_promise_union)
            && contains_inferred_string(&db, mixed_promise_union),
        "fromMixedPromiseUnion must infer number | string, got {}",
        format_inferred_type(&db, mixed_promise_union)
    );

    let sync_or_promise = binding_ty("fromSyncOrPromise");
    assert!(
        contains_inferred_boolean(&db, sync_or_promise)
            && contains_inferred_number(&db, sync_or_promise),
        "fromSyncOrPromise must infer boolean | number, got {}",
        format_inferred_type(&db, sync_or_promise)
    );
}

#[test]
fn test_overload_selection_accepts_promise_subclasses_any_and_never_callbacks() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            interface Task<T> extends Promise<T> {
                cancel(): void;
            }
            interface Thenable<T> extends PromiseLike<T> {
                tag: string;
            }
            declare class CustomPromise<T> extends Promise<T> {
                extra: boolean;
            }

            declare function selectPromise(cb: () => Promise<number>): "promise";
            declare function selectPromise(cb: () => PromiseLike<number>): "promiseLike";
            declare function selectPromise(cb: () => string): "string";

            declare function selectPayload(cb: () => Promise<number>): "number";
            declare function selectPayload(cb: () => Promise<boolean>): "boolean";

            declare function selectAnyOrNever(cb: () => Promise<number>): "promise";
            declare function selectAnyOrNever(cb: () => string): "string";

            declare function returnsTaskNumber(): Task<number>;
            declare function returnsTaskBoolean(): Task<boolean>;
            declare function returnsCustomPromiseNumber(): CustomPromise<number>;
            declare function returnsThenableNumber(): Thenable<number>;
            declare function returnsAny(): any;
            declare function returnsNever(): never;
            declare function returnsString(): string;

            export const taskToPromise = selectPromise(() => returnsTaskNumber());
            export const customPromiseToPromise = selectPromise(() => returnsCustomPromiseNumber());
            export const thenableToPromiseLike = selectPromise(() => returnsThenableNumber());
            export const taskPayloadMismatch = selectPayload(() => returnsTaskBoolean());
            export const anyCallback = selectAnyOrNever(() => returnsAny());
            export const neverCallback = selectAnyOrNever(() => returnsNever());
            export const stringCallback = selectAnyOrNever(() => returnsString());
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, module).expect("types must be inferred");
    let binding_ty = |name: &str| {
        let ty = inferred_binding_ty_by_name(&db, module, inferred, name)
            .unwrap_or_else(|| panic!("{name} binding type must be inferred"));
        normalize_type(&db, module, ty)
    };

    for (name, expected) in [
        ("taskToPromise", "promise"),
        ("customPromiseToPromise", "promise"),
        ("thenableToPromiseLike", "promiseLike"),
        ("taskPayloadMismatch", "boolean"),
        ("anyCallback", "promise"),
        ("neverCallback", "promise"),
        ("stringCallback", "string"),
    ] {
        let ty = binding_ty(name);
        assert!(
            is_inferred_string_literal(&db, ty, expected),
            "{name} must select \"{expected}\", got {}",
            format_inferred_type(&db, ty)
        );
    }
}

#[test]
fn test_structural_thenable_and_large_union_overload_selection() {
    let wide_union = (0..64)
        .map(|i| format!("\"k{i}\""))
        .collect::<Vec<_>>()
        .join(" | ");
    let source = format!(
        r#"
            interface StructuralThenable {{
                then: PromiseLike<number>["then"];
            }}
            interface NotAThenable {{
                then: number;
            }}

            declare function selectPromiseLike(cb: () => PromiseLike<number>): "promiseLike";
            declare function selectPromiseLike(cb: () => unknown): "fallback";

            declare function selectFullPromise(cb: () => Promise<number>): "promise";
            declare function selectFullPromise(cb: () => unknown): "fallback";

            declare function selectWideUnion(cb: () => PromiseLike<number> | {wide_union}): "wide";
            declare function selectWideUnion(cb: () => unknown): "fallback";

            declare function returnsStructuralThenable(): StructuralThenable;
            declare function returnsNotAThenable(): NotAThenable;
            declare function returnsPromiseLikeNumber(): PromiseLike<number>;

            export const structuralMatchesPromiseLike = selectPromiseLike(() => returnsStructuralThenable());
            export const invalidThenRejected = selectPromiseLike(() => returnsNotAThenable());
            export const structuralRejectedByFullPromise = selectFullPromise(() => returnsStructuralThenable());
            export const wideUnionKeepsFirstOverload = selectWideUnion(() => returnsPromiseLikeNumber());
        "#
    );

    let fs = MemoryFileSystem::default();
    fs.insert("/src/index.ts".into(), source);

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, module).expect("types must be inferred");
    let binding_ty = |name: &str| {
        let ty = inferred_binding_ty_by_name(&db, module, inferred, name)
            .unwrap_or_else(|| panic!("{name} binding type must be inferred"));
        normalize_type(&db, module, ty)
    };

    for (name, expected) in [
        ("structuralMatchesPromiseLike", "promiseLike"),
        ("invalidThenRejected", "fallback"),
        ("structuralRejectedByFullPromise", "fallback"),
        ("wideUnionKeepsFirstOverload", "wide"),
    ] {
        let ty = binding_ty(name);
        assert!(
            is_inferred_string_literal(&db, ty, expected),
            "{name} must select \"{expected}\", got {}",
            format_inferred_type(&db, ty)
        );
    }
}

#[test]
fn test_mixed_generic_return_and_constructor_inference_budget_exhaustion() {
    let wide_params = (0..64)
        .map(|i| format!("P{i}"))
        .collect::<Vec<_>>()
        .join(", ");
    let wide_args = (0..64).map(|_| "number").collect::<Vec<_>>().join(", ");
    let source = format!(
        r#"
            interface Wide<{wide_params}> {{
                tag: P0;
            }}

            declare function wrap<T = never>(cb: () => PromiseLike<T> | string): T;
            declare function returnsPromiseLikeOrString(): PromiseLike<number> | string;

            declare class SingleBox<T> {{
                value: T;
                constructor(cb: () => T | PromiseLike<T>);
            }}

            declare class PairContainer<A, B> {{
                first: A;
                second: B;
                constructor(first: A, cb: () => PromiseLike<B> | string);
            }}

            declare function returnsPromiseNumber(): Promise<number>;
            declare function returnsWidePromiseOrString(): PromiseLike<Wide<{wide_args}>> | string;

            export const mixedGeneric = wrap(() => returnsPromiseLikeOrString());
            export const singleBoxValue = new SingleBox(() => returnsPromiseNumber()).value;
            export const pairFirst = new PairContainer(1, () => returnsWidePromiseOrString()).first;
        "#
    );

    let fs = MemoryFileSystem::default();
    fs.insert("/src/index.ts".into(), source);

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, module).expect("types must be inferred");
    let binding_ty = |name: &str| {
        let ty = inferred_binding_ty_by_name(&db, module, inferred, name)
            .unwrap_or_else(|| panic!("{name} binding type must be inferred"));
        normalize_type(&db, module, ty)
    };

    for name in ["mixedGeneric", "singleBoxValue", "pairFirst"] {
        let ty = binding_ty(name);
        assert!(
            contains_inferred_number(&db, ty),
            "{name} must infer number, got {}",
            format_inferred_type(&db, ty)
        );
    }
}
