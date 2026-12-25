mod utils;

use biome_js_semantic::ScopeId;
use biome_js_syntax::{JsArrowFunctionExpression, JsFormalParameter, TsTypeAliasDeclaration};
use biome_js_type_info::{RawTypeCollector, ReturnType, TypeData, TypeReference};
use biome_rowan::AstNode;

use utils::{
    TestTypeCollector, assert_type_data_snapshot, assert_typed_bindings_snapshot, get_expression,
    get_function_declaration, get_interface_declaration, get_variable_declaration, parse_ts,
};

#[test]
fn infer_type_of_identifier() {
    const CODE: &str = r#"foo"#;

    let root = parse_ts(CODE);
    let expr = get_expression(&root);
    let mut resolver = TestTypeCollector::default();
    let ty = TypeData::from_any_js_expression(&mut resolver, ScopeId::GLOBAL, &expr);
    assert_type_data_snapshot(CODE, &ty, &resolver, "infer_type_of_identifier");
}

#[test]
fn infer_type_of_indexed_access_preserves_operands() {
    const CODE: &str = "type Element = (typeof values)[Index];";
    let root = parse_ts(CODE);
    let declaration = root
        .syntax()
        .descendants()
        .find_map(TsTypeAliasDeclaration::cast)
        .unwrap();
    let mut collector = TestTypeCollector::default();
    let ty =
        TypeData::from_ts_type_alias_declaration(&mut collector, ScopeId::GLOBAL, &declaration)
            .unwrap();
    assert!(matches!(ty, TypeData::IndexedAccess(_)));
    assert_type_data_snapshot(
        CODE,
        &ty,
        &collector,
        "infer_type_of_indexed_access_preserves_operands",
    );
}

#[test]
fn infer_type_of_conditional_type_preserves_operands() {
    const CODE: &str = "type Unwrap<T> = T extends Promise<infer U extends string> ? [U] : [T] extends [string] ? 1 : 2;";
    let root = parse_ts(CODE);
    let declaration = root
        .syntax()
        .descendants()
        .find_map(TsTypeAliasDeclaration::cast)
        .unwrap();
    let mut collector = TestTypeCollector::default();
    let ty =
        TypeData::from_ts_type_alias_declaration(&mut collector, ScopeId::GLOBAL, &declaration)
            .unwrap();
    assert!(matches!(ty, TypeData::InstanceOf(_)));
    assert_type_data_snapshot(
        CODE,
        &ty,
        &collector,
        "infer_type_of_conditional_type_preserves_operands",
    );
}

#[test]
fn infer_type_of_object_member_expression() {
    const CODE: &str = r#"foo.bar"#;

    let root = parse_ts(CODE);
    let expr = get_expression(&root);
    let mut resolver = TestTypeCollector::default();
    let ty = TypeData::from_any_js_expression(&mut resolver, ScopeId::GLOBAL, &expr);
    assert_type_data_snapshot(
        CODE,
        &ty,
        &resolver,
        "infer_type_of_object_member_expression",
    );
}

#[test]
fn infer_type_of_regex() {
    const CODE: &str = r#"/ab+c/"#;

    let root = parse_ts(CODE);
    let expr = get_expression(&root);
    let mut resolver = TestTypeCollector::default();
    let ty = TypeData::from_any_js_expression(&mut resolver, ScopeId::GLOBAL, &expr);
    assert_type_data_snapshot(CODE, &ty, &resolver, "infer_type_of_regex");
}

#[test]
fn infer_type_of_regex_with_flags() {
    const CODE: &str = r#"/ab+c/gi"#;

    let root = parse_ts(CODE);
    let expr = get_expression(&root);
    let mut resolver = TestTypeCollector::default();
    let ty = TypeData::from_any_js_expression(&mut resolver, ScopeId::GLOBAL, &expr);
    assert_type_data_snapshot(CODE, &ty, &resolver, "infer_type_of_regex_with_flags");
}

#[test]
fn infer_type_of_template_literal() {
    const CODE: &str = r#"`foo`"#;

    let root = parse_ts(CODE);
    let expr = get_expression(&root);
    let mut resolver = TestTypeCollector::default();
    let ty = TypeData::from_any_js_expression(&mut resolver, ScopeId::GLOBAL, &expr);
    assert_type_data_snapshot(CODE, &ty, &resolver, "infer_type_of_template_literal");
}

#[test]
fn infer_type_of_empty_template_literal() {
    const CODE: &str = r#"``"#;

    let root = parse_ts(CODE);
    let expr = get_expression(&root);
    let mut resolver = TestTypeCollector::default();
    let ty = TypeData::from_any_js_expression(&mut resolver, ScopeId::GLOBAL, &expr);
    assert_type_data_snapshot(CODE, &ty, &resolver, "infer_type_of_empty_template_literal");
}

#[test]
fn infer_type_of_template_literal_with_substitution() {
    const CODE: &str = r#"`foo ${bar}`"#;

    let root = parse_ts(CODE);
    let expr = get_expression(&root);
    let mut resolver = TestTypeCollector::default();
    let ty = TypeData::from_any_js_expression(&mut resolver, ScopeId::GLOBAL, &expr);
    assert_type_data_snapshot(
        CODE,
        &ty,
        &resolver,
        "infer_type_of_template_literal_with_substitution",
    );
}

#[test]
fn infer_type_of_tagged_template_literal() {
    const CODE: &str = r#"tag`foo`"#;

    let root = parse_ts(CODE);
    let expr = get_expression(&root);
    let mut resolver = TestTypeCollector::default();
    let ty = TypeData::from_any_js_expression(&mut resolver, ScopeId::GLOBAL, &expr);
    assert_type_data_snapshot(
        CODE,
        &ty,
        &resolver,
        "infer_type_of_tagged_template_literal",
    );
}

#[test]
fn infer_type_of_typeof_expression() {
    const CODE: &str = r#"typeof foo"#;

    let root = parse_ts(CODE);
    let expr = get_expression(&root);
    let mut resolver = TestTypeCollector::default();
    let ty = TypeData::from_any_js_expression(&mut resolver, ScopeId::GLOBAL, &expr);
    assert_type_data_snapshot(CODE, &ty, &resolver, "infer_type_of_typeof_expression");
}

#[test]
fn infer_type_of_const_assertion() {
    const CODE: &str = r#""value" as const"#;

    let syntax_tree = parse_ts(CODE);
    let expression = get_expression(&syntax_tree);
    let mut resolver = TestTypeCollector::default();
    let expression_type =
        TypeData::from_any_js_expression(&mut resolver, ScopeId::GLOBAL, &expression);
    assert_eq!(expression_type.to_string(), "string: value");
}

#[test]
fn const_assertion_marks_object_property_as_const_asserted() {
    const CODE: &str =
        r#"({ value: "x" as const, nested: { flag: true as const }, paren: ("y" as const) })"#;

    let syntax_tree = parse_ts(CODE);
    let expression = get_expression(&syntax_tree);
    let mut resolver = TestTypeCollector::default();
    let expression_type =
        TypeData::from_any_js_expression(&mut resolver, ScopeId::GLOBAL, &expression);
    let TypeData::Object(object) = expression_type else {
        panic!("expected object type");
    };

    let value = object
        .members
        .iter()
        .find(|member| member.has_name("value"))
        .expect("value member");
    assert!(value.is_const_asserted());
    let value_type = resolver
        .get_by_reference(&value.ty)
        .expect("value type")
        .clone();
    assert_eq!(value_type.to_string(), "string: x");

    let nested = object
        .members
        .iter()
        .find(|member| member.has_name("nested"))
        .expect("nested member");
    assert!(!nested.is_const_asserted());
    let nested_type = resolver
        .get_by_reference(&nested.ty)
        .expect("nested type")
        .clone();
    let TypeData::Object(nested_object) = nested_type else {
        panic!("expected nested object type");
    };
    let flag = nested_object
        .members
        .iter()
        .find(|member| member.has_name("flag"))
        .expect("flag member");
    assert!(flag.is_const_asserted());
    let flag_type = resolver
        .get_by_reference(&flag.ty)
        .expect("flag type")
        .clone();
    assert_eq!(flag_type.to_string(), "bool: true");

    let parenthesized = object
        .members
        .iter()
        .find(|member| member.has_name("paren"))
        .expect("paren member");
    assert!(parenthesized.is_const_asserted());
}

#[test]
fn const_assertion_marks_nested_object_members_as_const_asserted() {
    const CODE: &str = r#"({ value: { inner: "x" } } as const)"#;

    let syntax_tree = parse_ts(CODE);
    let expression = get_expression(&syntax_tree);
    let mut resolver = TestTypeCollector::default();
    let expression_type =
        TypeData::from_any_js_expression(&mut resolver, ScopeId::GLOBAL, &expression);
    let TypeData::Object(object) = expression_type else {
        panic!("expected object type");
    };

    let value = object
        .members
        .iter()
        .find(|member| member.has_name("value"))
        .expect("value member");
    assert!(value.is_const_asserted());
    let value_type = resolver
        .get_by_reference(&value.ty)
        .expect("value type")
        .clone();
    let TypeData::Object(value_object) = value_type else {
        panic!("expected nested object type");
    };
    let inner = value_object
        .members
        .iter()
        .find(|member| member.has_name("inner"))
        .expect("inner member");
    assert!(inner.is_const_asserted());
}

#[test]
fn const_assertion_preserves_negative_number_literal() {
    const CODE: &str = r#"-1 as const"#;

    let syntax_tree = parse_ts(CODE);
    let expression = get_expression(&syntax_tree);
    let mut resolver = TestTypeCollector::default();
    let expression_type =
        TypeData::from_any_js_expression(&mut resolver, ScopeId::GLOBAL, &expression);
    assert_eq!(expression_type.to_string(), "number: -1");
}

#[test]
fn infer_asserts_this_return_type() {
    const CODE: &str = r#"function x(): asserts this {}"#;

    let root = parse_ts(CODE);
    let declaration = get_function_declaration(&root);
    let mut resolver = TestTypeCollector::default();
    let TypeData::Function(function) =
        TypeData::from_js_function_declaration(&mut resolver, ScopeId::GLOBAL, &declaration)
    else {
        panic!("expected function type");
    };
    let ReturnType::Asserts(assertion) = function.return_type else {
        panic!("expected assertion return type");
    };

    assert_eq!(assertion.parameter_name.text(), "this");
}

#[test]
fn const_assertion_depth_limit_degrades_to_unknown() {
    const LIMIT: usize = 50;

    for depth in [LIMIT - 1, LIMIT, LIMIT + 1] {
        let mut expression = String::from("\"leaf\"");
        for _ in 0..depth {
            expression = format!("{{ value: {expression} }}");
        }
        let code = format!("({expression} as const)");
        let syntax_tree = parse_ts(&code);
        let expression = get_expression(&syntax_tree);
        let mut resolver = TestTypeCollector::default();
        let mut ty = TypeData::from_any_js_expression(&mut resolver, ScopeId::GLOBAL, &expression);
        let mut complete = true;

        for _ in 0..depth {
            let TypeData::Object(object) = ty else {
                complete = false;
                break;
            };
            let value = object
                .members
                .iter()
                .find(|member| member.has_name("value"))
                .expect("nested value member");
            if value.ty == TypeReference::unknown() {
                complete = false;
                break;
            }
            ty = resolver
                .get_by_reference(&value.ty)
                .expect("nested value type")
                .clone();
        }

        assert_eq!(
            complete,
            depth < LIMIT,
            "unexpected result at depth {depth}"
        );
    }
}

#[test]
fn infer_type_of_promise_returning_function() {
    const CODE: &str = r#"function returnsPromise(): Promise<number> {
    return Promise.resolved(true);
}"#;

    let root = parse_ts(CODE);
    let decl = get_function_declaration(&root);
    let mut resolver = TestTypeCollector::default();
    let ty = TypeData::from_js_function_declaration(&mut resolver, ScopeId::GLOBAL, &decl);
    assert_type_data_snapshot(
        CODE,
        &ty,
        &resolver,
        "infer_type_of_promise_returning_function",
    );
}

#[test]
fn infer_type_of_async_function() {
    const CODE: &str = r#"async function returnsPromise(): Promise<string> {
	return "value";
}"#;

    let root = parse_ts(CODE);
    let decl = get_function_declaration(&root);
    let mut resolver = TestTypeCollector::default();
    let ty = TypeData::from_js_function_declaration(&mut resolver, ScopeId::GLOBAL, &decl);
    assert_type_data_snapshot(CODE, &ty, &resolver, "infer_type_of_async_function");
}

#[test]
fn infer_type_of_array() {
    const CODE: &str = r#"const array: Array<string> = [];"#;

    let root = parse_ts(CODE);
    let decl = get_variable_declaration(&root);
    let mut resolver = TestTypeCollector::default();
    let bindings = TypeData::typed_bindings_from_js_variable_declaration(
        &mut resolver,
        ScopeId::GLOBAL,
        &decl,
    );
    assert_typed_bindings_snapshot(CODE, &bindings, &resolver, "infer_type_of_array");
}

#[test]
fn infer_type_of_destructured_array_element() {
    const CODE: &str = r#"const [a]: Array<string> = [];"#;

    let root = parse_ts(CODE);
    let decl = get_variable_declaration(&root);
    let mut resolver = TestTypeCollector::default();
    let bindings = TypeData::typed_bindings_from_js_variable_declaration(
        &mut resolver,
        ScopeId::GLOBAL,
        &decl,
    );
    assert_typed_bindings_snapshot(
        CODE,
        &bindings,
        &resolver,
        "infer_type_of_destructured_array_element",
    );
}

#[test]
fn infer_type_of_function_with_destructured_arguments() {
    const CODE: &str = r#"function destruct({ a, b }: { a: number, b: string }, [first, ...rest]: Array<boolean>) {}"#;

    let root = parse_ts(CODE);
    let decl = get_function_declaration(&root);
    let mut resolver = TestTypeCollector::default();
    let ty = TypeData::from_js_function_declaration(&mut resolver, ScopeId::GLOBAL, &decl);
    assert_type_data_snapshot(
        CODE,
        &ty,
        &resolver,
        "infer_type_of_function_with_destructured_arguments",
    );
}

#[test]
fn infer_type_of_literal() {
    const CODE: &str = r#"const a = 123.45;"#;

    let root = parse_ts(CODE);
    let decl = get_variable_declaration(&root);
    let mut resolver = TestTypeCollector::default();
    let bindings = TypeData::typed_bindings_from_js_variable_declaration(
        &mut resolver,
        ScopeId::GLOBAL,
        &decl,
    );
    assert_typed_bindings_snapshot(CODE, &bindings, &resolver, "infer_type_of_literal");
}

#[test]
fn infer_type_of_binary_expression_eq() {
    const CODE: &str = r#"const a = 1 === 1"#;

    let root = parse_ts(CODE);
    let decl = get_variable_declaration(&root);
    let mut resolver = TestTypeCollector::default();
    let bindings = TypeData::typed_bindings_from_js_variable_declaration(
        &mut resolver,
        ScopeId::GLOBAL,
        &decl,
    );
    assert_typed_bindings_snapshot(
        CODE,
        &bindings,
        &resolver,
        "infer_type_of_binary_expression_eq",
    );
}

#[test]
fn infer_type_of_binary_expression_ne() {
    const CODE: &str = r#"const a = 0 !== 1"#;

    let root = parse_ts(CODE);
    let decl = get_variable_declaration(&root);
    let mut resolver = TestTypeCollector::default();
    let bindings = TypeData::typed_bindings_from_js_variable_declaration(
        &mut resolver,
        ScopeId::GLOBAL,
        &decl,
    );
    assert_typed_bindings_snapshot(
        CODE,
        &bindings,
        &resolver,
        "infer_type_of_binary_expression_ne",
    );
}

#[test]
fn infer_type_of_dynamic_import() {
    const CODE: &str = r#"const a = import("some-module");"#;

    let root = parse_ts(CODE);
    let decl = get_variable_declaration(&root);
    let mut resolver = TestTypeCollector::default();
    let bindings = TypeData::typed_bindings_from_js_variable_declaration(
        &mut resolver,
        ScopeId::GLOBAL,
        &decl,
    );
    assert_typed_bindings_snapshot(CODE, &bindings, &resolver, "infer_type_of_dynamic_import");
}

#[test]
fn infer_type_of_call_expression_with_type_arguments() {
    const CODE: &str = r#"first<string>([])"#;

    let root = parse_ts(CODE);
    let expr = get_expression(&root);
    let mut resolver = TestTypeCollector::default();
    let ty = TypeData::from_any_js_expression(&mut resolver, ScopeId::GLOBAL, &expr);
    assert_type_data_snapshot(
        CODE,
        &ty,
        &resolver,
        "infer_type_of_call_expression_with_type_arguments",
    );
}

#[test]
fn infer_type_of_contextual_callback_parameter() {
    const CODE: &str = r#"run<Context>("kind", (first, second) => second)"#;

    let root = parse_ts(CODE);
    let param = root
        .syntax()
        .descendants()
        .filter_map(JsFormalParameter::cast)
        .nth(1)
        .expect("second parameter must exist");
    let mut resolver = TestTypeCollector::default();
    let ty = TypeData::from_contextual_js_formal_parameter(&mut resolver, ScopeId::GLOBAL, &param)
        .expect("callback parameter must be contextually typed");
    assert_type_data_snapshot(
        CODE,
        &ty,
        &resolver,
        "infer_type_of_contextual_callback_parameter",
    );
}

#[test]
fn infer_type_of_contextual_arrow_function_binding() {
    const CODE: &str = r#"new Job(value => value)"#;

    let root = parse_ts(CODE);
    let arrow = root
        .syntax()
        .descendants()
        .find_map(JsArrowFunctionExpression::cast)
        .expect("arrow function must exist");
    let mut resolver = TestTypeCollector::default();
    let ty =
        TypeData::from_contextual_js_arrow_function_binding(&mut resolver, ScopeId::GLOBAL, &arrow)
            .expect("arrow function binding must be contextually typed");
    assert_type_data_snapshot(
        CODE,
        &ty,
        &resolver,
        "infer_type_of_contextual_arrow_function_binding",
    );
}

#[test]
fn contextual_callback_parameter_requires_direct_call_argument() {
    const CODE: &str = r#"
        function declared(value) {}
        const assigned = (value: string, annotated) => annotated;
        run([(inArray) => inArray]);
        run(...[(spread) => spread]);
    "#;

    let root = parse_ts(CODE);
    let mut resolver = TestTypeCollector::default();
    for param in root
        .syntax()
        .descendants()
        .filter_map(JsFormalParameter::cast)
    {
        assert!(
            TypeData::from_contextual_js_formal_parameter(&mut resolver, ScopeId::GLOBAL, &param)
                .is_none(),
            "{param:?} must not be contextually typed"
        );
    }
}

#[test]
fn infer_type_of_mapped_type_preserves_parts() {
    const CODE: &str = "type Optional<T> = { [K in keyof T]?: T[K] };";
    let root = parse_ts(CODE);
    let declaration = root
        .syntax()
        .descendants()
        .find_map(TsTypeAliasDeclaration::cast)
        .unwrap();
    let mut collector = TestTypeCollector::default();
    let ty =
        TypeData::from_ts_type_alias_declaration(&mut collector, ScopeId::GLOBAL, &declaration)
            .unwrap();
    assert!(matches!(ty, TypeData::InstanceOf(_)));
    assert_type_data_snapshot(
        CODE,
        &ty,
        &collector,
        "infer_type_of_mapped_type_preserves_parts",
    );
}

#[test]
fn infer_type_of_mapped_type_with_literal_keys() {
    const CODE: &str = "type Flags = { readonly [K in \"A\" | \"B\"]-?: boolean };";
    let root = parse_ts(CODE);
    let declaration = root
        .syntax()
        .descendants()
        .find_map(TsTypeAliasDeclaration::cast)
        .unwrap();
    let mut collector = TestTypeCollector::default();
    let ty =
        TypeData::from_ts_type_alias_declaration(&mut collector, ScopeId::GLOBAL, &declaration)
            .unwrap();
    assert!(matches!(ty, TypeData::MappedType(_)));
    assert_type_data_snapshot(
        CODE,
        &ty,
        &collector,
        "infer_type_of_mapped_type_with_literal_keys",
    );
}

#[test]
fn infer_type_of_mapped_type_with_as_clause_is_unknown() {
    const CODE: &str = "type Remapped<T> = { [K in keyof T as Uppercase<K>]: T[K] };";
    let root = parse_ts(CODE);
    let declaration = root
        .syntax()
        .descendants()
        .find_map(TsTypeAliasDeclaration::cast)
        .unwrap();
    let mut collector = TestTypeCollector::default();
    let ty =
        TypeData::from_ts_type_alias_declaration(&mut collector, ScopeId::GLOBAL, &declaration)
            .unwrap();
    assert_type_data_snapshot(
        CODE,
        &ty,
        &collector,
        "infer_type_of_mapped_type_with_as_clause_is_unknown",
    );
}

#[test]
fn infer_type_of_mapped_type_binding() {
    const CODE: &str = "let flags: { [K in keyof Source]?: boolean };";
    let root = parse_ts(CODE);
    let decl = get_variable_declaration(&root);
    let mut collector = TestTypeCollector::default();
    let bindings = TypeData::typed_bindings_from_js_variable_declaration(
        &mut collector,
        ScopeId::GLOBAL,
        &decl,
    );
    assert_typed_bindings_snapshot(
        CODE,
        &bindings,
        &collector,
        "infer_type_of_mapped_type_binding",
    );
}

#[test]
fn infer_type_of_function_with_mapped_types() {
    const CODE: &str = r#"function nullable<T>(value: { readonly [K in keyof T]: T[K] }): { [K in keyof T]: T[K] | null } {
    return value;
}"#;
    let root = parse_ts(CODE);
    let decl = get_function_declaration(&root);
    let mut collector = TestTypeCollector::default();
    let ty = TypeData::from_js_function_declaration(&mut collector, ScopeId::GLOBAL, &decl);
    assert_type_data_snapshot(
        CODE,
        &ty,
        &collector,
        "infer_type_of_function_with_mapped_types",
    );
}

#[test]
fn infer_type_of_interface_with_mapped_member() {
    const CODE: &str = r#"interface Config {
    flags: { [K in "A" | "B"]: boolean };
}"#;
    let root = parse_ts(CODE);
    let decl = get_interface_declaration(&root);
    let mut collector = TestTypeCollector::default();
    let ty =
        TypeData::from_ts_interface_declaration(&mut collector, ScopeId::GLOBAL, &decl).unwrap();
    assert_type_data_snapshot(
        CODE,
        &ty,
        &collector,
        "infer_type_of_interface_with_mapped_member",
    );
}

fn mapped_type_alias_snapshot(code: &str, test_name: &str) {
    let root = parse_ts(code);
    let declaration = root
        .syntax()
        .descendants()
        .find_map(TsTypeAliasDeclaration::cast)
        .unwrap();
    let mut collector = TestTypeCollector::default();
    let ty =
        TypeData::from_ts_type_alias_declaration(&mut collector, ScopeId::GLOBAL, &declaration)
            .unwrap();
    assert_type_data_snapshot(code, &ty, &collector, test_name);
}

#[test]
fn infer_type_of_mapped_type_with_typeof_keys() {
    mapped_type_alias_snapshot(
        "type Keys = { [K in keyof typeof object]: K };",
        "infer_type_of_mapped_type_with_typeof_keys",
    );
}

#[test]
fn infer_type_of_mapped_type_with_aliased_keys() {
    mapped_type_alias_snapshot(
        "type Flags = { [K in Keys]: boolean };",
        "infer_type_of_mapped_type_with_aliased_keys",
    );
}

#[test]
fn infer_type_of_mapped_type_with_primitive_keys() {
    mapped_type_alias_snapshot(
        "type Dictionary = { [K in string]: number };",
        "infer_type_of_mapped_type_with_primitive_keys",
    );
}

#[test]
fn infer_type_of_mapped_type_with_never_keys() {
    mapped_type_alias_snapshot(
        "type Empty = { [K in never]: number };",
        "infer_type_of_mapped_type_with_never_keys",
    );
}

#[test]
fn infer_type_of_mapped_type_with_removed_modifiers() {
    mapped_type_alias_snapshot(
        "type Mutable<T> = { -readonly [K in keyof T]-?: T[K] };",
        "infer_type_of_mapped_type_with_removed_modifiers",
    );
}

#[test]
fn infer_type_of_mapped_type_with_added_modifiers() {
    mapped_type_alias_snapshot(
        "type Frozen<T> = { +readonly [K in keyof T]+?: T[K] };",
        "infer_type_of_mapped_type_with_added_modifiers",
    );
}

#[test]
fn infer_type_of_mapped_type_without_annotation() {
    mapped_type_alias_snapshot(
        "type Implicit = { [K in \"A\"] };",
        "infer_type_of_mapped_type_without_annotation",
    );
}

#[test]
fn infer_type_of_mapped_type_with_shadowed_type_parameter() {
    mapped_type_alias_snapshot(
        "type Identities<T> = { [K in keyof T]: <K>(value: K) => K };",
        "infer_type_of_mapped_type_with_shadowed_type_parameter",
    );
}

#[test]
fn infer_type_of_nested_mapped_types() {
    mapped_type_alias_snapshot(
        "type Nested<T> = { [K in keyof T]: { [P in keyof T[K]]: T[K][P] } };",
        "infer_type_of_nested_mapped_types",
    );
}

#[test]
fn infer_type_of_mapped_type_over_intersection() {
    mapped_type_alias_snapshot(
        "type Merged<A, B> = { [K in keyof (A & B)]: (A & B)[K] };",
        "infer_type_of_mapped_type_over_intersection",
    );
}

#[test]
fn infer_type_of_mapped_type_with_parenthesized_keys() {
    mapped_type_alias_snapshot(
        "type Copy<T> = { [K in (keyof T)]: T[K] };",
        "infer_type_of_mapped_type_with_parenthesized_keys",
    );
}

#[test]
fn infer_type_of_getter_signatures() {
    use biome_js_syntax::JsClassDeclaration;
    use biome_js_type_info::{RawTypeId, TypeMemberKind};

    let assert_getter_is_function =
        |members: &[biome_js_type_info::TypeMember], collector: &TestTypeCollector, label: &str| {
            let member = members
            .iter()
            .find(|member| matches!(&member.kind, TypeMemberKind::Getter(name) if *name == "user"))
            .unwrap_or_else(|| panic!("{label}: missing getter member `user`"));
            let TypeReference::Resolved(RawTypeId::Local(id)) = &member.ty else {
                panic!(
                    "{label}: expected local resolved getter type, got {:?}",
                    member.ty
                );
            };
            let resolved = collector.get_by_id(*id);
            assert!(
                matches!(resolved, TypeData::Function(_)),
                "{label}: getter member type must be Function, not optional union; got {resolved:?}"
            );
        };

    // 1. Interface getter signature
    {
        const CODE: &str = "interface Client { get user(): UserDelegate; }";
        let root = parse_ts(CODE);
        let decl = get_interface_declaration(&root);
        let mut collector = TestTypeCollector::default();
        let ty = TypeData::from_ts_interface_declaration(&mut collector, ScopeId::GLOBAL, &decl)
            .unwrap();
        let TypeData::Interface(interface) = ty else {
            panic!("expected interface type, got {ty:?}");
        };
        assert_getter_is_function(&interface.members, &collector, "interface");
    }

    // 2. Object type literal getter signature
    {
        const CODE: &str = "type ObjectTypeClient = { get user(): UserDelegate; };";
        let root = parse_ts(CODE);
        let decl = root
            .syntax()
            .descendants()
            .find_map(TsTypeAliasDeclaration::cast)
            .unwrap();
        let mut collector = TestTypeCollector::default();
        let ty = TypeData::from_ts_type_alias_declaration(&mut collector, ScopeId::GLOBAL, &decl)
            .unwrap();
        let TypeData::Object(object) = ty else {
            panic!("expected object type, got {ty:?}");
        };
        assert_getter_is_function(&object.members, &collector, "object type");
    }

    // 3. Ambient & abstract class getter signatures
    for (label, code) in [
        (
            "declare class",
            "declare class AmbientClient { get user(): UserDelegate; }",
        ),
        (
            "abstract class",
            "abstract class AbstractClient { abstract get user(): UserDelegate; }",
        ),
    ] {
        let root = parse_ts(code);
        let decl = root
            .syntax()
            .descendants()
            .find_map(JsClassDeclaration::cast)
            .unwrap();
        let mut collector = TestTypeCollector::default();
        let ty = TypeData::from_js_class_declaration(&mut collector, ScopeId::GLOBAL, &decl);
        let TypeData::Class(class) = ty else {
            panic!("{label}: expected class type, got {ty:?}");
        };
        assert_getter_is_function(&class.members, &collector, label);
    }

    // 4. Static ambient class getter signatures are skipped so they do not
    // shadow same-name instance properties.
    {
        const CODE: &str = "declare class StaticGetterClient { static get user(): UserDelegate; }";
        let root = parse_ts(CODE);
        let decl = root
            .syntax()
            .descendants()
            .find_map(JsClassDeclaration::cast)
            .unwrap();
        let mut collector = TestTypeCollector::default();
        let ty = TypeData::from_js_class_declaration(&mut collector, ScopeId::GLOBAL, &decl);
        let TypeData::Class(class) = ty else {
            panic!("static getter class: expected class type, got {ty:?}");
        };
        assert!(
            class.members.is_empty(),
            "static getter signature must be skipped, got {:?}",
            class.members
        );
    }
}
