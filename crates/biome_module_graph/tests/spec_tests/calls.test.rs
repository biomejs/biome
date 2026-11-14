use super::*;

#[test]
fn test_infer_module_types_selects_call_overloads_by_parameter_types_on_build() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            export function reader(value: string): string;
            export function reader(value: number): number;
            export function reader(left: number, right: number): boolean;
            export function reader(..._args: [string] | [number] | [number, number]) {
                return undefined as string | number | boolean;
            }

            export const textual = reader("value");
            export const numeric = reader(1);
            export const args = [1, 2] as const;
            export const spread = reader(...args);
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let index_module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, index_module).expect("types must be inferred");

    let textual_ty = inferred_binding_ty_by_name(&db, index_module, inferred, "textual")
        .expect("textual binding type must be inferred");
    let textual_ty = inferred.resolve_type(&db, textual_ty);
    assert!(
        is_inferred_string(&db, textual_ty),
        "textual must be string, got {}",
        format_inferred_type(&db, textual_ty)
    );

    let numeric_ty = inferred_binding_ty_by_name(&db, index_module, inferred, "numeric")
        .expect("numeric binding type must be inferred");
    let numeric_ty = inferred.resolve_type(&db, numeric_ty);
    assert!(
        is_inferred_number(&db, numeric_ty),
        "numeric must be number, got {}",
        format_inferred_type(&db, numeric_ty)
    );

    let spread_ty = inferred_binding_ty_by_name(&db, index_module, inferred, "spread")
        .expect("spread binding type must be inferred");
    let spread_ty = inferred.resolve_type(&db, spread_ty);
    assert!(
        is_inferred_boolean(&db, spread_ty),
        "spread must be boolean, got {}",
        format_inferred_type(&db, spread_ty)
    );

    assert_inferred_type_snapshot(
        "test_infer_module_types_selects_call_overloads_by_parameter_types_on_build",
        &db,
        &fs,
    );
}

#[test]
fn test_infer_module_types_selects_call_overloads_by_nominal_class_parameters_on_build() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            export class Foo {}
            export class Bar {}

            export function select(value: Foo): string;
            export function select(value: Bar): number;
            export function select(_value: Foo | Bar): string | number {
                return undefined as string | number;
            }

            export const selected = select(new Bar());
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let index_module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, index_module).expect("types must be inferred");

    let selected_ty = inferred_binding_ty_by_name(&db, index_module, inferred, "selected")
        .expect("selected binding type must be inferred");
    assert!(is_inferred_number(
        &db,
        inferred.resolve_type(&db, selected_ty)
    ));

    assert_inferred_type_snapshot(
        "test_infer_module_types_selects_call_overloads_by_nominal_class_parameters_on_build",
        &db,
        &fs,
    );
}

#[test]
fn test_infer_module_types_selects_call_overloads_for_subclass_arguments_on_build() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            export class Base {}
            export class Derived extends Base {}
            export class Other {}

            export function select(value: Other): number;
            export function select(value: Base): string;
            export function select(_value: Other | Base): string | number {
                return undefined as string | number;
            }

            export const selected = select(new Derived());
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let index_module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, index_module).expect("types must be inferred");

    let selected_ty = inferred_binding_ty_by_name(&db, index_module, inferred, "selected")
        .expect("selected binding type must be inferred");
    assert!(is_inferred_string(
        &db,
        inferred.resolve_type(&db, selected_ty)
    ));

    assert_inferred_type_snapshot(
        "test_infer_module_types_selects_call_overloads_for_subclass_arguments_on_build",
        &db,
        &fs,
    );
}

#[test]
fn test_infer_module_types_selects_call_overloads_for_array_and_optional_tuple_spreads_on_build() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            export function readArray(value: string): string;
            export function readArray(left: number, right: number): boolean;
            export function readArray(..._args: [string] | [number, number]) {
                return undefined as string | boolean;
            }

            export const numbers: number[] = [1, 2];
            export const arraySpread = readArray(...numbers);

            export function readTuple(value: string): string;
            export function readTuple(value: string, count: number): number;
            export function readTuple(..._args: [string, number?]) {
                return undefined as string | number;
            }

            export const optionalTuple: [string, number?] = ["value"];
            export const optionalTupleSpread = readTuple(...optionalTuple);
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let index_module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, index_module).expect("types must be inferred");

    let array_spread_ty = inferred_binding_ty_by_name(&db, index_module, inferred, "arraySpread")
        .expect("arraySpread binding type must be inferred");
    assert!(is_inferred_boolean(
        &db,
        inferred.resolve_type(&db, array_spread_ty)
    ));

    let optional_tuple_spread_ty =
        inferred_binding_ty_by_name(&db, index_module, inferred, "optionalTupleSpread")
            .expect("optionalTupleSpread binding type must be inferred");
    let optional_tuple_spread_ty = inferred.resolve_type(&db, optional_tuple_spread_ty);
    assert!(
        is_inferred_string(&db, optional_tuple_spread_ty),
        "optionalTupleSpread must be string, got {}",
        format_inferred_type(&db, optional_tuple_spread_ty)
    );

    assert_inferred_type_snapshot(
        "test_infer_module_types_selects_call_overloads_for_array_and_optional_tuple_spreads_on_build",
        &db,
        &fs,
    );
}

#[test]
fn test_infer_call_expression_type_resolves_imported_default_function_return_type() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/base.ts".into(),
        r#"
            export default function(): string {
                return "value";
            }
        "#,
    );
    fs.insert(
        "/src/index.ts".into(),
        r#"
            import readValue from "./base.ts";

            export const value = readValue();
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/base.ts", "/src/index.ts"], true);
    let index_module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, index_module).expect("types must be inferred");
    let read_value_ty = inferred_binding_ty_by_name(&db, index_module, inferred, "readValue")
        .expect("readValue binding type must be inferred");
    let call_ty = infer_call_expression_type(
        &db,
        index_module,
        inferred.resolve_type(&db, read_value_ty),
        Vec::new(),
    );

    assert!(is_inferred_string(&db, call_ty));
}

#[test]
fn test_infer_call_expression_type_resolves_annotated_function_return_type() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            export const readValue: () => string = () => "value";
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let index_module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, index_module).expect("types must be inferred");
    let read_value_ty = inferred_binding_ty_by_name(&db, index_module, inferred, "readValue")
        .expect("readValue binding type must be inferred");
    let call_ty = infer_call_expression_type(
        &db,
        index_module,
        inferred.resolve_type(&db, read_value_ty),
        Vec::new(),
    );

    assert!(is_inferred_string(&db, call_ty));
}

#[test]
fn class_call_signatures_select_declared_returns() {
    use biome_js_type_info::interned_types::{ClassParents, InternedClass};

    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
        interface Signatures {
            (): string;
            (value: number): boolean;
            new(): number;
        }
    "#,
    );
    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db.module_for_path(Utf8Path::new("/src/index.ts")).unwrap();
    let inferred = infer_module_types(&db, module).unwrap();
    let signatures = inferred
        .types
        .iter()
        .find_map(|ty| match ty {
            InferredTypeData::Interface(interface)
                if interface.name(&db).text() == "Signatures" =>
            {
                Some(interface.members(&db).clone())
            }
            _ => None,
        })
        .expect("expected controlled signatures");
    let class = |members, is_builtin| {
        InferredTypeData::Class(InternedClass::new(
            &db,
            Box::default(),
            ClassParents::default(),
            Box::default(),
            members,
            Some(Text::from("Callable")),
            is_builtin,
            None,
            0,
        ))
    };
    // The call signatures of a built-in class, such as the call signature of
    // `Symbol`, belong to its constructor value.
    let callable = class(signatures.clone(), true);
    assert!(is_inferred_string(
        &db,
        infer_call_expression_type(&db, module, callable, Vec::new())
    ));
    assert!(is_inferred_boolean(
        &db,
        infer_call_expression_type(&db, module, callable, vec![InferredTypeData::Number])
    ));
    let instance = InferredTypeData::instance_of(&db, callable, Box::default());
    assert_eq!(
        infer_call_expression_type(&db, module, instance, Vec::new()),
        InferredTypeData::Unknown
    );
    let constructor_only = class(
        signatures
            .iter()
            .filter(|member| !member.kind.is_call_signature())
            .cloned()
            .collect(),
        true,
    );
    assert_eq!(
        infer_call_expression_type(&db, module, constructor_only, Vec::new()),
        InferredTypeData::Unknown
    );

    // The call signatures of another class come from the interfaces merged
    // into it and belong to its instances.
    let merged = class(signatures, false);
    assert_eq!(
        infer_call_expression_type(&db, module, merged, Vec::new()),
        InferredTypeData::Unknown
    );
    let instance = InferredTypeData::instance_of(&db, merged, Box::default());
    assert!(is_inferred_string(
        &db,
        infer_call_expression_type(&db, module, instance, Vec::new())
    ));
    assert!(is_inferred_boolean(
        &db,
        infer_call_expression_type(&db, module, instance, vec![InferredTypeData::Number])
    ));
}

// TypeScript 7.0.2 (`tsc --strict`) types `promise` as `Promise<void>` and
// `text` as `string`, accepts `e()` and `s()`, and reports `G()` (TS2348) and
// `h()` (TS2349) as errors. An interface merged into a class that isn't built
// in gives its call signatures, and those of the types it extends, to the
// instances of the class and of its subclasses.
#[test]
fn merged_interfaces_give_call_signatures_to_class_instances() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
        interface Fn { (): number }
        class G { g = 1 }
        interface G { (): Promise<void>; (value: number): string }
        class E { e = 1 }
        interface E extends Fn {}
        class H { h = 1 }
        class S extends G {}
        declare const g: G;
        declare const e: E;
        declare const h: H;
        declare const s: S;
        const promise = g();
        const text = g(1);
        const fromClass = G();
        "#,
    );
    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db.module_for_path(Utf8Path::new("/src/index.ts")).unwrap();
    let inferred = infer_module_types(&db, module).unwrap();
    let ty = |name| {
        let ty = inferred_binding_ty_by_name(&db, module, inferred, name)
            .unwrap_or_else(|| panic!("{name} type must be inferred"));
        normalize_type(&db, module, ty)
    };

    assert!(is_inferred_promise_instance(&db, ty("promise")));
    assert!(is_inferred_string(&db, ty("text")));
    assert_eq!(ty("fromClass"), InferredTypeData::Unknown);
    assert_eq!(InferredType::new(&db, ty("g")).is_callable(), Some(true));
    assert_eq!(InferredType::new(&db, ty("e")).is_callable(), Some(true));
    assert_eq!(InferredType::new(&db, ty("h")).is_callable(), Some(false));
    assert_eq!(InferredType::new(&db, ty("s")).is_callable(), Some(true));
}

#[test]
fn test_infer_call_expression_type_resolves_callable_interface_return_type() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            export interface Reader {
                (): string;
            }
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let index_module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, index_module).expect("types must be inferred");
    let reader_ty = inferred
        .types
        .iter()
        .copied()
        .find(|ty| {
            matches!(
                ty,
                InferredTypeData::Interface(interface)
                    if interface.name(&db).text() == "Reader"
                        && interface
                            .members(&db)
                            .iter()
                            .any(|member| member.kind.is_call_signature())
            )
        })
        .expect("Reader interface type must be inferred");
    let call_ty = infer_call_expression_type(&db, index_module, reader_ty, Vec::new());

    assert!(is_inferred_string(&db, call_ty));
}

#[test]
fn test_infer_call_expression_type_selects_callable_interface_overload_by_arity() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            export interface Reader {
                (): string;
                (value: number): number;
            }
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let index_module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, index_module).expect("types must be inferred");
    let reader_ty = inferred
        .types
        .iter()
        .copied()
        .find(|ty| {
            matches!(
                ty,
                InferredTypeData::Interface(interface)
                    if interface.name(&db).text() == "Reader"
                        && interface
                            .members(&db)
                            .iter()
                            .filter(|member| member.kind.is_call_signature())
                            .count()
                            == 2
            )
        })
        .expect("Reader interface type must be inferred");

    let zero_arg_ty = infer_call_expression_type(&db, index_module, reader_ty, Vec::new());
    assert!(is_inferred_string(&db, zero_arg_ty));

    let one_arg_ty = infer_call_expression_type(
        &db,
        index_module,
        reader_ty,
        Vec::from([InferredTypeData::Number]),
    );
    assert!(is_inferred_number(&db, one_arg_ty));
    assert_inferred_type_snapshot(
        "test_infer_call_expression_type_selects_callable_interface_overload_by_arity",
        &db,
        &fs,
    );
}

#[test]
fn test_infer_call_expression_type_selects_callable_interface_overload_with_optional_parameter_by_arity()
 {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            export interface Reader {
                (): string;
                (value?: number): number;
            }
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let index_module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, index_module).expect("types must be inferred");
    let reader_ty = inferred
        .types
        .iter()
        .copied()
        .find(|ty| {
            matches!(
                ty,
                InferredTypeData::Interface(interface)
                    if interface.name(&db).text() == "Reader"
                        && interface
                            .members(&db)
                            .iter()
                            .filter(|member| member.kind.is_call_signature())
                            .count()
                            == 2
            )
        })
        .expect("Reader interface type must be inferred");

    let zero_arg_ty = infer_call_expression_type(&db, index_module, reader_ty, Vec::new());
    assert!(is_inferred_string(&db, zero_arg_ty));

    let one_arg_ty = infer_call_expression_type(
        &db,
        index_module,
        reader_ty,
        Vec::from([InferredTypeData::Number]),
    );
    assert!(is_inferred_number(&db, one_arg_ty));
    assert_inferred_type_snapshot(
        "test_infer_call_expression_type_selects_callable_interface_overload_with_optional_parameter_by_arity",
        &db,
        &fs,
    );
}

#[test]
fn test_infer_call_expression_type_selects_callable_interface_overload_with_rest_parameter_by_arity()
 {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            export interface Reader {
                (): string;
                (...values: number[]): number;
            }
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let index_module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, index_module).expect("types must be inferred");
    let reader_ty = inferred
        .types
        .iter()
        .copied()
        .find(|ty| {
            matches!(
                ty,
                InferredTypeData::Interface(interface)
                    if interface.name(&db).text() == "Reader"
                        && interface
                            .members(&db)
                            .iter()
                            .filter(|member| member.kind.is_call_signature())
                            .count()
                            == 2
            )
        })
        .expect("Reader interface type must be inferred");

    let zero_arg_ty = infer_call_expression_type(&db, index_module, reader_ty, Vec::new());
    assert!(is_inferred_string(&db, zero_arg_ty));

    let many_arg_ty = infer_call_expression_type(
        &db,
        index_module,
        reader_ty,
        Vec::from([InferredTypeData::Number, InferredTypeData::Number]),
    );
    assert!(is_inferred_number(&db, many_arg_ty));
    assert_inferred_type_snapshot(
        "test_infer_call_expression_type_selects_callable_interface_overload_with_rest_parameter_by_arity",
        &db,
        &fs,
    );
}

#[test]
fn test_infer_call_expression_type_resolves_callable_object_return_type() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            export type Reader = {
                (): string;
            };
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let index_module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, index_module).expect("types must be inferred");
    let reader_ty = inferred
        .types
        .iter()
        .copied()
        .find(|ty| {
            matches!(
                ty,
                InferredTypeData::Object(object)
                    if object
                        .members(&db)
                        .iter()
                        .any(|member| member.kind.is_call_signature())
            )
        })
        .expect("Reader object type must be inferred");
    let call_ty = infer_call_expression_type(&db, index_module, reader_ty, Vec::new());

    assert!(is_inferred_string(&db, call_ty));
}

#[test]
fn test_infer_call_expression_type_selects_callable_object_overload_by_arity() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            export type Reader = {
                (): string;
                (value: number): number;
            };
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let index_module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, index_module).expect("types must be inferred");
    let reader_ty = inferred
        .types
        .iter()
        .copied()
        .find(|ty| {
            matches!(
                ty,
                InferredTypeData::Object(object)
                    if object
                        .members(&db)
                        .iter()
                        .filter(|member| member.kind.is_call_signature())
                        .count()
                        == 2
            )
        })
        .expect("Reader object type must be inferred");

    let zero_arg_ty = infer_call_expression_type(&db, index_module, reader_ty, Vec::new());
    assert!(is_inferred_string(&db, zero_arg_ty));

    let one_arg_ty = infer_call_expression_type(
        &db,
        index_module,
        reader_ty,
        Vec::from([InferredTypeData::Number]),
    );
    assert!(is_inferred_number(&db, one_arg_ty));
    assert_inferred_type_snapshot(
        "test_infer_call_expression_type_selects_callable_object_overload_by_arity",
        &db,
        &fs,
    );
}

#[test]
fn test_infer_call_expression_type_selects_function_declaration_overload_by_callback_return_type() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            export function bestEffort<T>(cb: () => Promise<T>): Promise<T | undefined>;
            export function bestEffort<T>(cb: () => T): T | undefined;
            export function bestEffort<T>(cb: (() => T) | (() => Promise<T>)) {
                return cb();
            }

            export function readPromise(): Promise<string> {
                return Promise.resolve("value");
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
    let best_effort_ty = inferred_overload_ty_by_name(&db, index_module, inferred, "bestEffort")
        .expect("bestEffort overload type must be inferred");
    let read_promise_ty = inferred_binding_ty_by_name(&db, index_module, inferred, "readPromise")
        .expect("readPromise binding type must be inferred");
    let read_string_ty = inferred_binding_ty_by_name(&db, index_module, inferred, "readString")
        .expect("readString binding type must be inferred");

    let promise_result_ty = infer_call_expression_type(
        &db,
        index_module,
        best_effort_ty,
        Vec::from([inferred.resolve_type(&db, read_promise_ty)]),
    );
    assert!(
        promise_result_ty.is_promise_instance(&db),
        "promise callback overload must return a Promise, got {promise_result_ty:?}",
    );
    let InferredTypeData::InstanceOf(instance) = promise_result_ty else {
        panic!("promise callback overload must return a Promise instance");
    };
    assert!(
        instance
            .type_parameters(&db)
            .iter()
            .any(|ty| contains_inferred_string(&db, *ty)),
        "promise callback overload must substitute the callback return type"
    );

    let sync_result_ty = infer_call_expression_type(
        &db,
        index_module,
        best_effort_ty,
        Vec::from([inferred.resolve_type(&db, read_string_ty)]),
    );
    assert_ne!(sync_result_ty, InferredTypeData::Unknown);
    assert!(
        !sync_result_ty.is_promise_instance(&db),
        "sync callback overload must not return a Promise, got {sync_result_ty:?}",
    );
    assert_inferred_type_snapshot(
        "test_infer_call_expression_type_selects_function_declaration_overload_by_callback_return_type",
        &db,
        &fs,
    );
}

#[test]
fn test_infer_call_expression_type_selects_imported_function_declaration_overload_by_callback_return_type()
 {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/functions.ts".into(),
        r#"
            export function bestEffort<T>(cb: () => Promise<T>): Promise<T | undefined>;
            export function bestEffort<T>(cb: () => T): T | undefined;
            export function bestEffort<T>(cb: (() => T) | (() => Promise<T>)) {
                return cb();
            }
        "#,
    );
    fs.insert(
        "/src/index.ts".into(),
        r#"
            import { bestEffort } from "./functions.ts";

            export function readPromise(): Promise<string> {
                return Promise.resolve("value");
            }

            export function readString(): string {
                return "value";
            }
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/functions.ts", "/src/index.ts"], true);
    let index_module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, index_module).expect("types must be inferred");
    let best_effort_ty = inferred_binding_ty_by_name(&db, index_module, inferred, "bestEffort")
        .expect("bestEffort import type must be inferred");
    let read_promise_ty = inferred_binding_ty_by_name(&db, index_module, inferred, "readPromise")
        .expect("readPromise binding type must be inferred");
    let read_string_ty = inferred_binding_ty_by_name(&db, index_module, inferred, "readString")
        .expect("readString binding type must be inferred");
    let best_effort_ty = inferred.resolve_type(&db, best_effort_ty);

    let promise_result_ty = infer_call_expression_type(
        &db,
        index_module,
        best_effort_ty,
        Vec::from([inferred.resolve_type(&db, read_promise_ty)]),
    );
    assert!(
        promise_result_ty.is_promise_instance(&db),
        "promise callback overload must return a Promise, got {promise_result_ty:?}",
    );
    let InferredTypeData::InstanceOf(instance) = promise_result_ty else {
        panic!("promise callback overload must return a Promise instance");
    };
    assert!(
        instance
            .type_parameters(&db)
            .iter()
            .any(|ty| contains_inferred_string(&db, *ty)),
        "promise callback overload must substitute the callback return type"
    );

    let sync_result_ty = infer_call_expression_type(
        &db,
        index_module,
        best_effort_ty,
        Vec::from([inferred.resolve_type(&db, read_string_ty)]),
    );
    assert_ne!(sync_result_ty, InferredTypeData::Unknown);
    assert!(
        !sync_result_ty.is_promise_instance(&db),
        "sync callback overload must not return a Promise, got {sync_result_ty:?}",
    );
    assert_inferred_type_snapshot(
        "test_infer_call_expression_type_selects_imported_function_declaration_overload_by_callback_return_type",
        &db,
        &fs,
    );
}

#[test]
fn test_infer_module_types_calls_generic_function_type_aliases() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            type Factory<T> = () => Promise<T>;
            declare const makeString: Factory<string>;
            export const result = makeString();
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, module).expect("types must be inferred");
    let result_ty = inferred_binding_ty_by_name(&db, module, inferred, "result")
        .expect("result type must be inferred");

    let result_ty = inferred.resolve_type(&db, result_ty);
    assert!(
        is_inferred_promise_with_type_parameter(&db, result_ty, |ty| is_inferred_string(&db, ty)),
        "generic alias must return Promise<string>, got {}",
        format_inferred_type(&db, result_ty)
    );
}

#[test]
fn test_infer_module_types_calls_imported_generic_function_type_aliases() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/factory.ts".into(),
        r#"
            type Factory<T> = () => Promise<T>;
            export declare const makeString: Factory<string>;
        "#,
    );
    fs.insert(
        "/src/index.ts".into(),
        r#"
            import { makeString } from "./factory";
            export const result = makeString();
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/factory.ts", "/src/index.ts"], true);
    let module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, module).expect("types must be inferred");
    let result_ty = inferred_binding_ty_by_name(&db, module, inferred, "result")
        .expect("result type must be inferred");
    let result_ty = inferred.resolve_type(&db, result_ty);

    assert!(is_inferred_promise_with_type_parameter(
        &db,
        result_ty,
        |ty| is_inferred_string(&db, ty)
    ));
    assert_inferred_type_snapshot(
        "test_infer_module_types_calls_imported_generic_function_type_aliases",
        &db,
        &fs,
    );
}

#[test]
fn test_infer_module_types_calls_nested_generic_callable_aliases() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            interface Callable<T> {
                (value: T): T;
            }

            type First<T> = Callable<T>;
            type Second<T> = First<T>;
            declare const call: Second<string>;
            export const result = call("value");
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, module).expect("types must be inferred");
    let result_ty = inferred_binding_ty_by_name(&db, module, inferred, "result")
        .expect("result type must be inferred");

    let result_ty = inferred.resolve_type(&db, result_ty);
    assert!(
        is_inferred_string(&db, result_ty),
        "nested generic alias must return string, got {}",
        format_inferred_type(&db, result_ty)
    );
}

#[test]
fn test_infer_call_expression_type_preserves_shadowed_nested_function_generic() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            export function makeIdentity<T>(value: T): <T>(value: T) => T {
                return value => value;
            }

            const identity = makeIdentity(1);
            export const result = identity("value");
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, module).expect("types must be inferred");
    let result_ty = inferred_binding_ty_by_name(&db, module, inferred, "result")
        .expect("result type must be inferred");

    assert!(is_inferred_string_literal(
        &db,
        inferred.resolve_type(&db, result_ty),
        "value"
    ));
}

#[test]
fn test_infer_call_expression_type_resolves_union_function_return_type() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            export function readString(): string {
                return "value";
            }

            export function readNumber(): number {
                return 1;
            }
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let index_module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, index_module).expect("types must be inferred");
    let read_string_ty = inferred_binding_ty_by_name(&db, index_module, inferred, "readString")
        .expect("readString binding type must be inferred");
    let read_number_ty = inferred_binding_ty_by_name(&db, index_module, inferred, "readNumber")
        .expect("readNumber binding type must be inferred");
    let callee_ty = InferredTypeData::Union(InferredUnion::new(
        &db,
        Vec::from([
            inferred.resolve_type(&db, read_string_ty),
            inferred.resolve_type(&db, read_number_ty),
        ])
        .into_boxed_slice(),
    ));
    let call_ty = infer_call_expression_type(&db, index_module, callee_ty, Vec::new());
    let InferredTypeData::Union(union) = call_ty else {
        panic!("union function call must return a union, got {call_ty:?} from {callee_ty:?}");
    };

    assert!(
        union
            .types(&db)
            .iter()
            .any(|ty| is_inferred_string(&db, *ty))
    );
    assert!(
        union
            .types(&db)
            .iter()
            .any(|ty| is_inferred_number(&db, *ty))
    );
    assert_inferred_type_snapshot(
        "test_infer_call_expression_type_resolves_union_function_return_type",
        &db,
        &fs,
    );
}

#[test]
fn test_call_and_new_expressions_apply_explicit_type_arguments() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
            export declare function make<T>(): T;
            export declare class Box<T> {
                value: T;
            }
            export const made = make<string>();
            export const boxed = new Box<number>();
        "#,
    );

    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db
        .module_for_path(Utf8Path::new("/src/index.ts"))
        .expect("module must exist");
    let inferred = infer_module_types(&db, module).expect("types must be inferred");

    let made = inferred_binding_ty_by_name(&db, module, inferred, "made")
        .map(|ty| inferred.resolve_type(&db, ty))
        .expect("made binding type must be inferred");
    assert!(
        is_inferred_string(&db, made),
        "explicit type argument must instantiate the return type, got {made:?}"
    );

    let boxed = inferred_binding_ty_by_name(&db, module, inferred, "boxed")
        .map(|ty| inferred.resolve_type(&db, ty))
        .expect("boxed binding type must be inferred");
    let value = find_value_member_type(&db, boxed, "value")
        .map(|ty| inferred.resolve_type(&db, ty))
        .expect("value member must be inferred");
    assert!(
        is_inferred_number(&db, value),
        "explicit type argument must instantiate the class, got {value:?}"
    );
}

#[test]
fn test_const_generic_arguments() {
    let fs = MemoryFileSystem::default();
    fs.insert(
        "/src/index.ts".into(),
        r#"
        import { imported } from "./helper";
        export const fromImport = imported({ name: "value" });
        declare const receiver: { method<const T>(value: T): T };
        export const fromMethod = receiver.method({ name: "value" });
        declare function keep<const T>(value: T): T;
        declare function ordinary<T>(value: T): T;
        const existing = { name: "value" };
        export const inline = keep({ name: "value", nested: ["a", "b"] });
        export const named = keep(existing);
        export const normal = ordinary(existing);
        export const item = inline.name;
        declare function mutable<const T extends string[]>(value: T): T;
        declare function readonly<const T extends readonly string[]>(value: T): T;
        export const fallback = mutable(["a", "b"]);
        declare function unionConstraint<const T extends string[] | undefined>(value: T): T;
        declare function nestedConstraint<const T extends { nested: string[] }>(value: T): T;
        export const unionFallback = unionConstraint(["a"]);
        export const unionExpected = undefined as string[] | undefined;
        export const nestedFallback = nestedConstraint({ nested: ["a"] });
        export const nestedExpected = undefined as { nested: string[] };
        export const constrained = readonly(["a", "b"]);
        const array: string[] = ["a", "b"];
        export const existingArray = keep(array);
        export const ordinaryArray = ordinary(array);
        export const tuple = keep(["a", "b"]);
        export const negative = keep(-1);
        export const negativeBigint = keep(-1n);
        declare function bigint<const T extends bigint>(value: T): T;
        export const constrainedNegativeBigint = bigint(-1n);
        declare function bigintObject<const T extends { value: bigint }>(value: T): T;
        export const constrainedNegativeObject = bigintObject({ value: -1n }).value;
        export const negatedAssertion = keep(-(-1 as const));
        export const ordinaryNegatedAssertion = ordinary(-(-1 as const));
        export const negatedBigintAssertion = keep(-(-1n as const));
        export const ordinaryNegatedBigintAssertion = ordinary(-(-1n as const));
        export const negatedTypedAssertion = keep(-(1 as 1));
        export const ordinaryNegatedTypedAssertion = ordinary(-(1 as 1));
        declare function sideEffect(): void;
        export const commaOperand = keep(-(sideEffect(), 1));
        export const ordinaryCommaOperand = ordinary(-(sideEffect(), 1));
        export const parenthesizedOperand = keep(-(1));
        export const ordinaryParenthesizedOperand = ordinary(-(1));
        export const negativeObject = keep({ number: -1, bigint: -1n });
        export const nestedNegative = negativeObject.number;
        export const nestedNegativeBigint = negativeObject.bigint;
        export const expectedNegative = -1 as const;
        export const expectedNegativeBigint = -1n as const;
        export const asserted = keep(["a"] as [string]);
        export const angleAsserted = keep(<[string]>["a"]);
        export const ordinaryAsserted = ordinary(["a"] as [string]);
        export const nestedAsserted = keep({ nested: ["a"] as [string] });
        export const assertedMember = nestedAsserted.nested;
        export const assertedObject = keep({ name: "value" } as { name: string });
        export const ordinaryAssertedObject = ordinary({ name: "value" } as { name: string });
        declare function rest<const T extends readonly unknown[]>(...values: T): T;
        export const collected = rest("a", "b");
        export const empty = rest();
        class Box<const T> { constructor(public value: T) {} }
        export const boxed = new Box({ name: "value" }).value;
    "#,
    );
    fs.insert(
        "/src/helper.ts".into(),
        "export function imported<const T>(value: T): T { return value; }",
    );
    let db = build_js_test_module_db(&fs, &["/src/index.ts", "/src/helper.ts"], true);
    let module = db.module_for_path(Utf8Path::new("/src/index.ts")).unwrap();
    let inferred = infer_module_types(&db, module).unwrap();
    let binding = |name| {
        inferred.resolve_type(
            &db,
            inferred_binding_ty_by_name(&db, module, inferred, name).unwrap(),
        )
    };
    assert!(is_inferred_string_literal(&db, binding("item"), "value"));
    assert_eq!(binding("fromImport"), binding("fromMethod"));
    let InferredTypeData::Object(imported) = binding("fromImport") else {
        panic!("expected imported call result")
    };
    assert!(
        imported
            .members(&db)
            .iter()
            .all(|member| member.kind.is_const_asserted())
    );
    let InferredTypeData::Object(inline) = binding("inline") else {
        panic!("expected inline object")
    };
    assert!(
        inline
            .members(&db)
            .iter()
            .all(|member| member.kind.is_const_asserted())
    );
    let InferredTypeData::Object(named) = binding("named") else {
        panic!("expected named object")
    };
    assert!(
        named
            .members(&db)
            .iter()
            .all(|member| !member.kind.is_const_asserted())
    );
    assert_eq!(binding("named"), binding("normal"));
    assert_eq!(binding("boxed"), binding("fromImport"));
    assert_eq!(binding("commaOperand"), binding("ordinaryCommaOperand"));
    assert_eq!(
        binding("parenthesizedOperand"),
        binding("ordinaryParenthesizedOperand")
    );
    assert_eq!(
        binding("negatedAssertion"),
        binding("ordinaryNegatedAssertion")
    );
    assert_eq!(
        binding("negatedBigintAssertion"),
        binding("ordinaryNegatedBigintAssertion")
    );
    assert_eq!(
        binding("negatedTypedAssertion"),
        binding("ordinaryNegatedTypedAssertion")
    );
    for name in ["negative", "nestedNegative"] {
        assert_eq!(binding(name), binding("expectedNegative"));
    }
    for name in [
        "negativeBigint",
        "nestedNegativeBigint",
        "constrainedNegativeBigint",
        "constrainedNegativeObject",
    ] {
        assert_eq!(binding(name), binding("expectedNegativeBigint"));
    }
    for name in ["asserted", "angleAsserted", "assertedMember"] {
        assert_eq!(binding(name), binding("ordinaryAsserted"));
    }
    assert_eq!(binding("assertedObject"), binding("ordinaryAssertedObject"));
    assert!(matches!(
        binding("tuple"),
        InferredTypeData::TypeOperator(_)
    ));
    assert_eq!(binding("tuple"), binding("constrained"));
    assert_eq!(binding("tuple"), binding("collected"));
    let InferredTypeData::TypeOperator(empty) = binding("empty") else {
        panic!("expected readonly tuple")
    };
    let InferredTypeData::Tuple(empty) = empty.ty(&db) else {
        panic!("expected tuple")
    };
    assert!(empty.elements(&db).is_empty());
    assert_eq!(binding("fallback"), binding("ordinaryArray"));
    assert_eq!(binding("unionFallback"), binding("unionExpected"));
    assert_eq!(binding("nestedFallback"), binding("nestedExpected"));
    assert_eq!(binding("existingArray"), binding("ordinaryArray"));
}
