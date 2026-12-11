use super::*;
use biome_js_type_info::interned_types::InternedLiteral;
use biome_module_graph::{
    BindingTypeInput, ExpressionTypeInput, infer_binding_type, infer_expression_is_promise,
    infer_expression_type,
    type_inference::{
        NormalizedExpressionTypeRequest, PromiseClassificationRequest,
        PromiseReturningFunctionClassificationRequest, TypeInferenceCaller,
        TypeInferenceClassification, execute_type_inference_request,
    },
};

fn marked_range(source: &str, marker: &str, expression: &str) -> TextRange {
    let marker = format!("/*{marker}*/");
    let mut occurrences = source.match_indices(&marker);
    let (offset, _) = occurrences.next().expect("source marker must exist");
    assert!(occurrences.next().is_none(), "source marker must be unique");
    let start = offset + marker.len();
    assert!(source[start..].starts_with(expression));
    TextRange::at(
        start.try_into().unwrap(),
        expression.len().try_into().unwrap(),
    )
}

fn narrowing_db(source: &str) -> (TestModuleDb, ModuleInfo) {
    let fs = MemoryFileSystem::default();
    fs.insert("/src/index.ts".into(), source);
    let db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db.module_for_path(Utf8Path::new("/src/index.ts")).unwrap();
    (db, module)
}

fn normalized_type_at<'db>(
    db: &'db TestModuleDb,
    module: ModuleInfo,
    source: &str,
    marker: &str,
    expression: &str,
) -> InferredTypeData<'db> {
    let range = marked_range(source, marker, expression);
    execute_type_inference_request(
        db,
        TypeInferenceCaller::new("test", "narrowing"),
        NormalizedExpressionTypeRequest::new(module, range),
    )
    .unwrap_or_else(|| panic!("expression at {marker} {range:?} must be inferred"))
}

fn assert_variants<'db>(
    db: &'db TestModuleDb,
    ty: InferredTypeData<'db>,
    expected: &[InferredTypeData<'db>],
    marker: &str,
) {
    let actual = match ty {
        InferredTypeData::Union(union) => union.types(db).to_vec(),
        _ => vec![ty],
    };
    assert!(
        actual.len() == expected.len() && expected.iter().all(|ty| actual.contains(ty)),
        "{marker}: expected {expected:?}, got {}",
        format_inferred_type(db, ty)
    );
}

/// Formats each member of `ty` on one line, sorted, naming an interface by its
/// name.
fn variant_texts(db: &TestModuleDb, ty: InferredTypeData) -> Vec<String> {
    let variants = match ty {
        InferredTypeData::Union(union) => union.types(db).to_vec(),
        _ => vec![ty],
    };
    let mut texts: Vec<_> = variants
        .into_iter()
        .map(|ty| match ty {
            InferredTypeData::Interface(interface) => interface.name(db).to_string(),
            ty => format_inferred_type(db, ty)
                .lines()
                .map(str::trim)
                .collect::<Vec<_>>()
                .join(" "),
        })
        .collect();
    texts.sort();
    texts
}

/// Asserts that the reads that `events` evaluated resolved no type that
/// narrowing starts from and ran no solve, as for candidates that only call
/// points without a narrowing signature reach.
fn assert_no_flow_solves(db: &TestModuleDb, events: &[salsa::Event]) {
    for query in [
        "infer_flow_binding_baseline",
        "infer_flow_subject_states",
        "infer_flow_subject_type",
    ] {
        assert_eq!(
            function_query_will_execute_count_by_name(db, query, events),
            0,
            "{query} must not execute when no call point narrows"
        );
    }
}

fn assert_no_flow_queries(db: &TestModuleDb, events: &[salsa::Event]) {
    for query in [
        "infer_flow_expression_type_impl",
        "infer_flow_binding_baseline",
        "infer_flow_subject_states",
        "infer_flow_subject_type",
    ] {
        assert_eq!(
            function_query_will_execute_count_by_name(db, query, events),
            0,
            "{query} must not execute without flow candidates"
        );
    }
}

#[test]
fn declaration_only_modules_skip_flow_queries() {
    let (db, module) = narrowing_db("type Alias = string; interface Shape { value: Alias; }");
    let ModuleInfoKind::Js(info) = module.kind(&db) else {
        panic!("module must contain JavaScript information");
    };
    assert!(info.raw_expressions.is_empty());
    db.clear_salsa_events();
    assert!(infer_module_types(&db, module).is_some());
    let events = db.take_salsa_events();
    assert_no_flow_queries(&db, &events);
}

#[test]
fn cyclic_bindings_keep_unknown_overrides_for_impossible_branches() {
    const SOURCE: &str = r#"
        import { b as importedB } from "./index.ts";
        export const a = { b: importedB, stable: 1 };
        export const b = a;
        if (a == null) {
            /*first*/a;
            /*second*/a;
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    for marker in ["first", "second"] {
        assert_eq!(
            normalized_type_at(&db, module, SOURCE, marker, "a"),
            InferredTypeData::Unknown
        );
    }
}

// Each `Promise.resolve(value)` statement is a call point that passes
// `value`, so the reads after it are candidates. Its callee has no assertion
// signature, so those reads resolve no declared type and run no solve.
// Lookups resolve each call's effect once.
#[test]
fn branchless_promise_batches_skip_flow_solves() {
    let mut source = String::from("function batch(value: number) {\n");
    for index in 0..16 {
        source.push_str(&format!("/*call{index}*/Promise.resolve(value);\n"));
    }
    source.push_str("}\n");
    let (db, module) = narrowing_db(&source);
    for cold in [true, false] {
        db.clear_salsa_events();
        for index in 0..16 {
            let marker = format!("call{index}");
            let range = marked_range(&source, &marker, "Promise.resolve(value)");
            assert_eq!(
                execute_type_inference_request(
                    &db,
                    TypeInferenceCaller::new("test", "branchlessPromise"),
                    PromiseClassificationRequest::new(module, range),
                ),
                TypeInferenceClassification::Match
            );
            let ty = normalized_type_at(&db, module, &source, &marker, "Promise.resolve(value)");
            assert!(ty.is_promise_instance(&db));
        }
        let events = db.take_salsa_events();
        assert_no_flow_solves(&db, &events);
        assert_eq!(
            function_query_will_execute_count_by_name(&db, "infer_flow_call_effect", &events),
            if cold { 16 } else { 0 }
        );
        assert_eq!(
            function_query_will_execute_count_by_name(&db, "infer_expression_is_promise", &events),
            if cold { 16 } else { 0 }
        );
        assert_function_query_was_not_run(&db, infer_module_types, module, &events);
    }
}

#[test]
fn reads_before_the_first_condition_skip_flow_queries() {
    const SOURCE: &str = r#"
        function f(value: string | null) {
            /*before*/value;
            if (/*test*/value !== null) { /*body*/value; }
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    db.clear_salsa_events();
    for marker in ["before", "test"] {
        let ty = normalized_type_at(&db, module, SOURCE, marker, "value");
        assert_variants(
            &db,
            ty,
            &[InferredTypeData::String, InferredTypeData::Null],
            marker,
        );
    }
    assert_no_flow_queries(&db, &db.take_salsa_events());
    assert_eq!(
        normalized_type_at(&db, module, SOURCE, "body", "value"),
        InferredTypeData::String
    );
}

#[test]
fn loop_updates_keep_conditions_that_occur_later_in_the_source() {
    const SOURCE: &str = r#"
        function f(value: string | null) {
            for (;; /*update*/value) {
                if (value === null) break;
            }
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    assert_eq!(
        normalized_type_at(&db, module, SOURCE, "update", "value"),
        InferredTypeData::String
    );
}

#[test]
fn unsupported_condition_subjects_skip_flow_queries() {
    for condition in [
        "value.length",
        "value === other()",
        "typeof value === other",
        "value == other()",
    ] {
        let source = format!(
            "function f(value: string | number, other: unknown) {{ if ({condition}) {{ /*read*/value; }} }}"
        );
        let (db, module) = narrowing_db(&source);
        db.clear_salsa_events();
        let ty = normalized_type_at(&db, module, &source, "read", "value");
        assert_variants(
            &db,
            ty,
            &[InferredTypeData::String, InferredTypeData::Number],
            condition,
        );
        assert_no_flow_queries(&db, &db.take_salsa_events());
    }
    // A call of a function that the module doesn't declare is a call point,
    // whose effect a lookup resolves before anything else.
    for condition in ["check(value)", "value.method()"] {
        let source = format!(
            "function f(value: string | number, other: unknown) {{ if ({condition}) {{ /*read*/value; }} }}"
        );
        let (db, module) = narrowing_db(&source);
        db.clear_salsa_events();
        let ty = normalized_type_at(&db, module, &source, "read", "value");
        assert_variants(
            &db,
            ty,
            &[InferredTypeData::String, InferredTypeData::Number],
            condition,
        );
        let events = db.take_salsa_events();
        assert_no_flow_solves(&db, &events);
        assert_eq!(
            function_query_will_execute_count_by_name(&db, "infer_flow_call_effect", &events),
            1,
            "{condition}"
        );
    }
}

#[test]
fn nested_supported_tests_still_narrow_inside_an_unsupported_condition() {
    const SOURCE: &str = r#"
        function f(value: string | null) {
            if (check(value !== null && /*argument*/value)) {
                /*body*/value;
            }
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    assert_eq!(
        normalized_type_at(&db, module, SOURCE, "argument", "value"),
        InferredTypeData::String
    );
    let ty = normalized_type_at(&db, module, SOURCE, "body", "value");
    assert_variants(
        &db,
        ty,
        &[InferredTypeData::String, InferredTypeData::Null],
        "body",
    );
}

#[test]
fn unsupported_conditions_do_not_spend_the_baseline_expansion_budget() {
    let variants = (0..1100)
        .map(|index| format!("\"value{index}\""))
        .collect::<Vec<_>>()
        .join(" | ");
    let source = format!(
        "function f(/*binding*/value: {variants}) {{ if (value.length) {{ /*read*/value; }} }}"
    );
    let (db, module) = narrowing_db(&source);
    let binding = BindingTypeInput::new(&db, module, marked_range(&source, "binding", "value"));
    let baseline = infer_binding_type(&db, binding).unwrap();
    let baseline = normalize_type(&db, module, baseline);
    db.clear_salsa_events();
    assert_eq!(
        normalized_type_at(&db, module, &source, "read", "value"),
        baseline
    );
    assert_no_flow_queries(&db, &db.take_salsa_events());
}

#[test]
fn incomplete_conditions_do_not_expand_unrelated_binding_types() {
    let variants = (0..1100)
        .map(|index| format!("\"value{index}\""))
        .collect::<Vec<_>>()
        .join(" | ");
    for subject in ["flag", "value"] {
        let source = format!(
            "function f(value: {variants}, flag: boolean) {{ /*before*/value; if ({}{subject}) {{ /*after*/value; }} if (typeof value === 'string') {{}} }}",
            "!".repeat(32)
        );
        let (db, module) = narrowing_db(&source);
        let read = |marker| {
            infer_expression_type(
                &db,
                ExpressionTypeInput::new(&db, module, marked_range(&source, marker, "value")),
            )
            .unwrap()
        };
        let ordinary = read("before");
        assert_ne!(ordinary, InferredTypeData::Unknown);
        let expected = if subject == "flag" {
            ordinary
        } else {
            InferredTypeData::Unknown
        };
        assert_eq!(read("after"), expected, "{subject}");
    }
}

#[test]
fn conditions_with_missing_operands_make_guarded_reads_unknown() {
    const SOURCE: &str = "function f(value: string | null) { if (value === ) { /*read*/value; } }";
    // The shared fixtures reject syntax errors, so this module is built directly.
    let parsed = parse(SOURCE, JsFileSource::ts(), JsParserOptions::default());
    assert!(parsed.has_errors());
    let root = parsed.tree();
    let semantic_model = std::sync::Arc::new(biome_js_semantic::semantic_model(
        &root,
        biome_js_semantic::SemanticModelOptions::default(),
    ));
    let fs = MemoryFileSystem::default();
    let mut db = TestModuleDb::with_fs(&fs);
    let path = BiomePath::new("/src/index.ts");
    let (info, _, _) = resolve_js_module(&db, root, &path, semantic_model, true);
    let module = ModuleInfo::new(
        &db,
        Utf8PathBuf::from("/src/index.ts"),
        ModuleInfoKind::Js(info),
    );
    db.modules
        .insert(Utf8PathBuf::from("/src/index.ts"), module);
    assert_eq!(
        normalized_type_at(&db, module, SOURCE, "read", "value"),
        InferredTypeData::Unknown
    );
}

#[test]
fn shadowed_undefined_does_not_expand_the_compared_binding() {
    let variants = (0..1100)
        .map(|index| format!("\"value{index}\""))
        .collect::<Vec<_>>()
        .join(" | ");
    let source = format!(
        "function f(value: {variants}, undefined: number) {{ /*before*/value; if (value === undefined) {{ /*after*/value; }} }}"
    );
    let (db, module) = narrowing_db(&source);
    db.clear_salsa_events();
    let read = |marker| {
        infer_expression_type(
            &db,
            ExpressionTypeInput::new(&db, module, marked_range(&source, marker, "value")),
        )
        .unwrap()
    };
    let ordinary = read("before");
    assert_ne!(ordinary, InferredTypeData::Unknown);
    assert_eq!(read("after"), ordinary);
    assert_no_flow_queries(&db, &db.take_salsa_events());
}

#[test]
fn condition_discovery_preserves_shadowing_and_depth_limits() {
    const SOURCE: &str = r#"
        function f(value: string | number | undefined, undefined: number) {
            if (value === undefined) { /*read*/value; }
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    let ty = normalized_type_at(&db, module, SOURCE, "read", "value");
    assert_variants(
        &db,
        ty,
        &[
            InferredTypeData::String,
            InferredTypeData::Number,
            InferredTypeData::Undefined,
        ],
        "shadowed undefined",
    );
    for depth in [31, 32] {
        let source = format!(
            "function f(value: 'ready' | null) {{ if ({}value) {{ /*read*/value; }} }}",
            "!".repeat(depth)
        );
        let (db, module) = narrowing_db(&source);
        let ty = normalized_type_at(&db, module, &source, "read", "value");
        if depth == 31 {
            assert_eq!(ty, InferredTypeData::Null);
        } else {
            assert!(contains_inferred_null(&db, ty));
            assert_ne!(ty, InferredTypeData::Null);
            assert_ne!(ty, InferredTypeData::Unknown);
        }
    }
}

#[test]
fn unrelated_conditions_and_function_declarations_skip_flow_queries() {
    for source in [
        "function f(value: string | number, other: boolean) { if (other) return; /*read*/value; }",
        "function f(value: string | number) { if (typeof value === 'string') { function g() { return /*read*/value; } } }",
    ] {
        let (db, module) = narrowing_db(source);
        db.clear_salsa_events();
        let ty = normalized_type_at(&db, module, source, "read", "value");
        assert_variants(
            &db,
            ty,
            &[InferredTypeData::String, InferredTypeData::Number],
            source,
        );
        let events = db.take_salsa_events();
        assert_no_flow_queries(&db, &events);
        assert_function_query_was_not_run(&db, infer_module_types, module, &events);
    }
}

#[test]
fn tests_in_nested_roots_or_after_the_read_skip_flow_queries() {
    for source in [
        "function f(value: string | null, flag: boolean) { const check = () => (value === null ? 0 : 1); if (flag) {} /*read*/value; }",
        "function f(value: string | null, flag: boolean) { if (flag) {} /*read*/value; if (value !== null) {} }",
    ] {
        let (db, module) = narrowing_db(source);
        db.clear_salsa_events();
        let ty = normalized_type_at(&db, module, source, "read", "value");
        assert_variants(
            &db,
            ty,
            &[InferredTypeData::String, InferredTypeData::Null],
            source,
        );
        assert_no_flow_queries(&db, &db.take_salsa_events());
    }
}

// TypeScript 7.0.2 (`tsc --strict`) gives `any` at `after` for `value: any`
// and `value: Loose`, because `!== null` doesn't narrow `any`.
#[test]
fn unrefinable_binding_types_skip_flow_queries() {
    for (parameter, queries) in [("value: any", 0), ("value", 0), ("value: Loose", 1)] {
        let source = format!(
            "type Loose = any;\n\
             function f({parameter}) {{ /*before*/value; if (value !== null) {{ /*after*/value; }} }}"
        );
        let (db, module) = narrowing_db(&source);
        let read = |marker| normalized_type_at(&db, module, &source, marker, "value");
        let ordinary = read("before");
        assert!(
            matches!(
                ordinary,
                InferredTypeData::AnyKeyword | InferredTypeData::Unknown
            ),
            "{parameter}"
        );
        db.clear_salsa_events();
        assert_eq!(read("after"), ordinary, "{parameter}");
        let events = db.take_salsa_events();
        // An untyped `value` never narrows, and a test that doesn't narrow
        // `any` makes no read of `value: any` a candidate. Collection can't
        // tell that `Loose` is `any`, so its read resolves the declared type,
        // which shows that no test of the root can narrow it, and runs no
        // solve.
        for (query, count) in [
            ("infer_flow_binding_baseline", queries),
            ("infer_flow_subject_type", 0),
        ] {
            assert_eq!(
                function_query_will_execute_count_by_name(&db, query, &events),
                count,
                "{parameter}: {query}"
            );
        }
    }
}

// TypeScript 7.0.2 (`tsc --strict`) gives `any` at `after` in each source:
// truthiness and equality don't narrow `any`, whether a variable, a
// property, or a variable read in a closure has it through inference, an
// assertion, or an alias. Only the declared type, resolved, shows that, so
// the read resolves it but runs no solve.
#[test]
fn inferred_any_types_skip_solves_for_tests_that_keep_any() {
    for source in [
        "function f(text: string) { const value = JSON.parse(text); if (value !== null) { /*after*/value; } }",
        "function f(input: unknown) { const value = input as any; if (value) { /*after*/value; } }",
        "type Loose = any;\n\
         function f(o: { value: Loose }) { if (o.value !== undefined) { /*after*/o.value; } }",
        "function f(text: string) { const value = JSON.parse(text); if (value !== null) { const g = () => /*after*/value; } }",
    ] {
        let (db, module) = narrowing_db(source);
        let expression = if source.contains("o.value") {
            "o.value"
        } else {
            "value"
        };
        db.clear_salsa_events();
        assert_eq!(
            normalized_type_at(&db, module, source, "after", expression),
            InferredTypeData::AnyKeyword,
            "{source}"
        );
        let events = db.take_salsa_events();
        for query in ["infer_flow_subject_states", "infer_flow_subject_type"] {
            assert_eq!(
                function_query_will_execute_count_by_name(&db, query, &events),
                0,
                "{source}: {query}"
            );
        }
    }
}

// TypeScript 7.0.2 (`tsc --strict`) gives `string` at `after`: `typeof`
// narrows an inferred `any`, also in a closure.
#[test]
fn inferred_any_types_narrow_by_typeof() {
    for source in [
        "function f(text: string) { const value = JSON.parse(text); if (typeof value === 'string') { /*after*/value; } }",
        "function f(text: string) { const value = JSON.parse(text); if (typeof value === 'string') { const g = () => /*after*/value; } }",
    ] {
        let (db, module) = narrowing_db(source);
        assert_eq!(
            normalized_type_at(&db, module, source, "after", "value"),
            InferredTypeData::String,
            "{source}"
        );
    }
}

// TypeScript 7.0.2 (`tsc --strict`) gives `string` at `after`: `typeof`
// narrows `any`, also through an alias.
#[test]
fn any_binding_types_narrow_by_typeof() {
    for parameter in ["value: any", "value: Loose"] {
        let source = format!(
            "type Loose = any;\n\
             function f({parameter}) {{ if (typeof value === 'string') {{ /*after*/value; }} }}"
        );
        let (db, module) = narrowing_db(&source);
        assert_eq!(
            normalized_type_at(&db, module, &source, "after", "value"),
            InferredTypeData::String,
            "{parameter}"
        );
    }
}

#[test]
fn editing_a_binding_type_recomputes_whether_it_can_narrow() {
    const ANY: &str =
        "type Value = any; function f(value: Value) { if (value !== null) { /*read*/value; } }";
    const NULLABLE: &str = "type Value = string | null; function f(value: Value) { if (value !== null) { /*read*/value; } }";
    let fs = MemoryFileSystem::default();
    fs.insert("/src/index.ts".into(), ANY);
    let mut db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db.module_for_path(Utf8Path::new("/src/index.ts")).unwrap();

    for (index, (source, expected)) in [
        (ANY, InferredTypeData::AnyKeyword),
        (NULLABLE, InferredTypeData::String),
        (ANY, InferredTypeData::AnyKeyword),
    ]
    .into_iter()
    .enumerate()
    {
        if index > 0 {
            fs.insert("/src/index.ts".into(), source);
            let kind = resolve_js_module_kind_for_test(&fs, "/src/index.ts", true);
            salsa::Setter::to(module.set_kind(&mut db), kind);
        }
        db.clear_salsa_events();
        assert_eq!(
            normalized_type_at(&db, module, source, "read", "value"),
            expected,
            "{source}"
        );
        let events = db.take_salsa_events();
        assert_eq!(
            function_query_will_execute_count_by_name(&db, "infer_flow_binding_baseline", &events),
            1,
            "{source}"
        );
    }
}

#[test]
fn contextually_typed_callback_parameters_narrow() {
    const SOURCE: &str = r#"
        declare function run(callback: (value: string | null) => void): void;
        run((value) => {
            if (value !== null) {
                /*read*/value;
            }
        });
    "#;
    let (db, module) = narrowing_db(SOURCE);
    let range = marked_range(SOURCE, "read", "value");
    let ty = infer_expression_type(&db, ExpressionTypeInput::new(&db, module, range)).unwrap();
    assert_eq!(normalize_type(&db, module, ty), InferredTypeData::String);
    assert_eq!(
        infer_module_types(&db, module).unwrap().expressions[&range],
        ty
    );
}

#[test]
fn only_evaluated_ancestors_count_toward_the_flow_nesting_limit() {
    use InferredTypeData::{Null, String};
    let nested = |open: &str, inner: &str, close: &str, count: usize| {
        format!("{}{inner}{}", open.repeat(count), close.repeat(count))
    };
    for (label, body, narrowed) in [
        (
            "nested blocks",
            nested("{ ", "/*read*/value;", " }", 24),
            true,
        ),
        (
            "unevaluated operators",
            format!("consume(/*read*/value{});", " - 1".repeat(49)),
            true,
        ),
        (
            "function boundary",
            format!(
                "{};",
                nested(
                    "id(",
                    "(other: string | null) => other !== null && /*read*/other",
                    ")",
                    49
                )
            ),
            true,
        ),
        (
            "sequence left operands",
            format!("/*read*/value{};", ", 0".repeat(49)),
            true,
        ),
        (
            "calls with type arguments",
            format!(
                "{};",
                nested(
                    "id<string | null>(",
                    &nested("(", "/*read*/value", ")", 40),
                    ")",
                    10
                )
            ),
            true,
        ),
        (
            "parentheses",
            format!("{};", nested("(", "/*read*/value", ")", 60)),
            false,
        ),
        (
            "call arguments",
            format!(
                "{};",
                nested("id(", &nested("(", "/*read*/value", ")", 40), ")", 10)
            ),
            false,
        ),
    ] {
        let source = format!(
            "declare function id<T>(value: T): T;\n\
             declare function consume(value: unknown): void;\n\
             function f(value: string | null) {{ if (value !== null) {{ {body} }} }}"
        );
        let (db, module) = narrowing_db(&source);
        let read = if label == "function boundary" {
            "other"
        } else {
            "value"
        };
        let ty = normalized_type_at(&db, module, &source, "read", read);
        if narrowed {
            assert_eq!(ty, String, "{label}");
        } else {
            assert_variants(&db, ty, &[String, Null], label);
        }
    }
}

#[test]
fn enclosing_expressions_that_drop_a_narrowed_read_skip_flow_queries() {
    const SOURCE: &str = r#"
        declare function id<T>(...values: T[]): T;
        function f(value: string | null, values: string[]) {
            if (value !== null) {
                /*array*/[/*element*/value];
                /*object*/({ key: value });
                /*template*/`${value}`;
                /*spread*/id(...values, value);
                /*typed*/id<string | null>(value);
                /*sequence*/(value, 0);
            }
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    assert_eq!(
        normalized_type_at(&db, module, SOURCE, "element", "value"),
        InferredTypeData::String
    );
    for (marker, expression) in [
        ("array", "[/*element*/value]"),
        ("object", "({ key: value })"),
        ("template", "`${value}`"),
        ("spread", "id(...values, value)"),
        ("typed", "id<string | null>(value)"),
        ("sequence", "(value, 0)"),
    ] {
        db.clear_salsa_events();
        let input = ExpressionTypeInput::new(&db, module, marked_range(SOURCE, marker, expression));
        assert!(infer_expression_type(&db, input).is_some(), "{marker}");
        let events = db.take_salsa_events();
        assert_eq!(
            function_query_will_execute_count_by_name(
                &db,
                "infer_flow_expression_type_impl",
                &events
            ),
            0,
            "{marker}"
        );
    }
}

#[test]
fn typeof_narrows_occurrences_without_changing_the_binding_or_join() {
    use InferredTypeData::{Number, String};
    const SOURCE: &str = r#"
        function inspect(/*binding*/value: string | number) {
            /*before*/value;
            if (typeof /*guard*/value === "string") {
                /*then*/value;
            } else {
                /*else*/value;
            }
            /*join*/value;
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    db.clear_salsa_events();
    for (marker, expected) in [
        ("then", &[String][..]),
        ("else", &[Number]),
        ("before", &[String, Number]),
        ("guard", &[String, Number]),
        ("join", &[String, Number]),
    ] {
        let ty = normalized_type_at(&db, module, SOURCE, marker, "value");
        assert_variants(&db, ty, expected, marker);
    }

    let binding = marked_range(SOURCE, "binding", "value");
    let ty = infer_binding_type(&db, BindingTypeInput::new(&db, module, binding)).unwrap();
    assert_variants(
        &db,
        normalize_type(&db, module, ty),
        &[String, Number],
        "binding",
    );
    let events = db.take_salsa_events();
    assert_function_query_was_not_run(&db, infer_module_types, module, &events);
}

#[test]
fn exhausted_type_filtering_does_not_publish_a_partial_refinement() {
    let variants = (0..1100)
        .map(|index| format!("\"value{index}\""))
        .collect::<Vec<_>>()
        .join(" | ");
    let source = format!(
        "function f(value: {variants}) {{ if (typeof value === \"string\") {{ /*read*/value; }} }}"
    );
    let (db, module) = narrowing_db(&source);
    assert_eq!(
        normalized_type_at(&db, module, &source, "read", "value"),
        InferredTypeData::Unknown
    );
}

#[test]
fn narrowed_addition_keeps_object_coercion_unknown() {
    const SOURCE: &str = r#"
        function calculate(flag: boolean) {
            const value = flag ? { valueOf: () => 1 } : null;
            if (value === null) return;
            /*object*/value + 1;
        }
        function primitive(value: string | number) {
            if (typeof value === "string") {
                /*string*/value + 1;
            } else {
                /*number*/value + 1;
            }
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    for (marker, expected) in [
        ("object", InferredTypeData::Unknown),
        ("string", InferredTypeData::String),
        ("number", InferredTypeData::Number),
    ] {
        assert_eq!(
            normalized_type_at(&db, module, SOURCE, marker, "value + 1"),
            expected,
            "{marker}"
        );
    }
}

#[test]
fn narrowed_primitive_unions_keep_string_addition() {
    const SOURCE: &str = r#"
        function primitive(value: string | number | null) {
            if (value === null) return;
            /*primitive*/value + "";
        }
        function object(value: string | { valueOf(): number } | null) {
            if (value === null) return;
            /*object*/value + "";
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    for (marker, expected) in [
        ("primitive", InferredTypeData::String),
        ("object", InferredTypeData::Unknown),
    ] {
        assert_eq!(
            normalized_type_at(&db, module, SOURCE, marker, r#"value + """#),
            expected,
            "{marker}"
        );
    }
}

#[test]
fn narrowed_callable_shapes_preserve_classification_uncertainty() {
    use TypeInferenceClassification::{Indeterminate, Match, NoMatch};
    const SOURCE: &str = r#"
        type Overloaded = { (): Promise<void>; (value: string): void };
        type AsyncOverloaded = { (): Promise<void>; (value: string): Promise<string> };
        type Single = { (): Promise<void> };
        function overloaded(cb: Overloaded | null) {
            if (cb === null) return;
            /*overloaded*/cb;
        }
        function asyncOverloaded(cb: AsyncOverloaded | null) {
            if (cb === null) return;
            /*asyncOverloaded*/cb;
        }
        function single(cb: Single | null) {
            if (cb === null) return;
            /*single*/cb;
        }
        function direct(cb: (() => number) | null) {
            if (cb === null) return;
            /*direct*/cb;
        }
        function promise(cb: (() => Promise<void>) | null) {
            if (cb === null) return;
            /*promise*/cb;
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    for (marker, expected) in [
        ("overloaded", Indeterminate),
        ("asyncOverloaded", Match),
        ("single", Match),
        ("direct", NoMatch),
        ("promise", Match),
    ] {
        assert_eq!(
            execute_type_inference_request(
                &db,
                TypeInferenceCaller::new("test", "narrowedCallable"),
                PromiseReturningFunctionClassificationRequest::new(
                    module,
                    marked_range(SOURCE, marker, "cb")
                ),
            ),
            expected,
            "{marker}"
        );
    }
}

#[test]
fn repeated_narrowed_reads_share_flow_states_and_agree_with_complete_tables() {
    use InferredTypeData::{Number, String};
    const SOURCE: &str = r#"
        function inspect(/*binding*/value: string | number | null) {
            if (value === null) return;
            if (typeof value === "string") {
                /*string0*/value;
                /*string1*/value;
            } else {
                /*number0*/value;
                /*number1*/value;
            }
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    db.clear_salsa_events();
    let targeted = [
        ("string0", String),
        ("string1", String),
        ("number0", Number),
        ("number1", Number),
    ]
    .map(|(marker, expected)| {
        let range = marked_range(SOURCE, marker, "value");
        let ty = infer_expression_type(&db, ExpressionTypeInput::new(&db, module, range)).unwrap();
        assert_eq!(ty, expected, "{marker}");
        (range, ty)
    });
    let events = db.take_salsa_events();
    let binding = BindingTypeInput::new(&db, module, marked_range(SOURCE, "binding", "value"));
    assert_function_query_was_not_run(&db, infer_binding_type, binding, &events);
    assert_eq!(
        function_query_will_execute_count_by_name(&db, "infer_flow_subject_type", &events),
        2,
        "reads in each branch must share its incoming flow state"
    );
    assert_eq!(
        function_query_will_execute_count_by_name(&db, "infer_flow_subject_states", &events),
        1,
        "reads at different flow points must share one solve of the binding"
    );
    assert_eq!(
        function_query_will_execute_count_by_name(&db, "infer_flow_binding_baseline", &events),
        1,
        "reads at different flow points must share the binding's baseline"
    );
    assert_function_query_was_not_run(&db, infer_module_types, module, &events);

    db.clear_salsa_events();
    for (range, ty) in targeted {
        assert_eq!(
            infer_expression_type(&db, ExpressionTypeInput::new(&db, module, range)),
            Some(ty)
        );
    }
    let events = db.take_salsa_events();
    assert_no_flow_queries(&db, &events);
    assert_function_query_was_not_run(&db, infer_binding_type, binding, &events);

    let complete = infer_module_types(&db, module).unwrap();
    for (range, ty) in targeted {
        assert_eq!(complete.expressions[&range], ty);
    }
}

#[test]
fn complete_module_inference_shares_narrowing_solves_with_lookups() {
    use InferredTypeData::{Number, String};
    const SOURCE: &str = r#"
        function inspect(value: string | number | null) {
            if (value === null) return;
            if (typeof value === "string") {
                /*string*/value;
            } else {
                /*number*/value;
            }
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    let reads = [("string", String), ("number", Number)]
        .map(|(marker, expected)| (marked_range(SOURCE, marker, "value"), expected));

    db.clear_salsa_events();
    let complete = infer_module_types(&db, module).unwrap();
    for (range, expected) in reads {
        assert_eq!(complete.expressions[&range], expected);
    }
    let events = db.take_salsa_events();
    for query in [
        "infer_flow_expression_type_impl",
        "infer_flow_binding_baseline",
    ] {
        assert_eq!(
            function_query_will_execute_count_by_name(&db, query, &events),
            0,
            "complete module inference must start narrowing from the types it resolved: {query}"
        );
    }
    assert_eq!(
        function_query_will_execute_count_by_name(&db, "infer_flow_subject_states", &events),
        1,
        "complete module inference must solve the binding's root once"
    );

    db.clear_salsa_events();
    for (range, expected) in reads {
        assert_eq!(
            infer_expression_type(&db, ExpressionTypeInput::new(&db, module, range)),
            Some(expected)
        );
    }
    let events = db.take_salsa_events();
    assert_eq!(
        function_query_will_execute_count_by_name(&db, "infer_flow_binding_baseline", &events),
        1,
        "lookups must resolve the binding's starting type themselves"
    );
    for query in ["infer_flow_subject_states", "infer_flow_subject_type"] {
        assert_eq!(
            function_query_will_execute_count_by_name(&db, query, &events),
            0,
            "lookups starting from the same type must reuse the solve: {query}"
        );
    }
}

#[test]
fn reads_beyond_the_shared_flow_limit_are_solved_one_point_at_a_time() {
    // Every `&&` adds two conditions and a join, so these branches cost more
    // flow work per syntax node than `if` statements and stay within the
    // syntax limit for collecting flow. One branch fits the flow work limit,
    // but solving both reads together exceeds it.
    let chain = ["flag"; 10].join(" && ");
    let branch = format!("{chain};\n").repeat(60);
    let source = format!(
        "function inspect(value: string | null, flag: boolean, pick: boolean) {{\n\
         if (value === null) return;\n\
         if (pick) {{\n{branch}/*first*/value;\n}} else {{\n{branch}/*second*/value;\n}}\n\
         }}\n"
    );
    let (db, module) = narrowing_db(&source);
    for marker in ["first", "second"] {
        assert_eq!(
            normalized_type_at(&db, module, &source, marker, "value"),
            InferredTypeData::String,
            "{marker}"
        );
    }
}

#[test]
fn shared_solves_that_run_out_at_their_last_read_fall_back_to_that_read() {
    // The second read is the last node the shared solve evaluates, and its
    // condition's guard alone costs 65 steps. The filler statements cost 5
    // steps each and place the end of the flow work limit inside that guard:
    // 31 to 43 of them do, and 37 sits in the middle. Solving the second read
    // on its own skips the first branch and fits the limit.
    let chain = ["flag"; 10].join(" && ");
    let first = format!("{chain};\n").repeat(13);
    let second = format!("{chain};\n").repeat(14) + &"if (flag) {}\n".repeat(37);
    let condition = ["flag"; 100].join(" && ");
    let source = format!(
        "function inspect(value: string | null, flag: boolean, pick: boolean) {{\n\
         if (value === null) return;\n\
         if (pick) {{\n{first}/*first*/value;\n}} else {{\n{second}if ({condition}) {{ /*second*/value; }}\n}}\n\
         }}\n"
    );
    let (db, module) = narrowing_db(&source);
    for marker in ["first", "second"] {
        assert_eq!(
            normalized_type_at(&db, module, &source, marker, "value"),
            InferredTypeData::String,
            "{marker}"
        );
    }
}

#[test]
fn shared_flow_points_keep_different_bindings_separate() {
    const SOURCE: &str = r#"
        function inspect(left: string | number, right: string | number) {
            if (typeof left === "string" && typeof right === "number") {
                /*left*/left;
                /*right*/right;
            }
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    db.clear_salsa_events();
    assert_eq!(
        normalized_type_at(&db, module, SOURCE, "left", "left"),
        InferredTypeData::String
    );
    assert_eq!(
        normalized_type_at(&db, module, SOURCE, "right", "right"),
        InferredTypeData::Number
    );
    let events = db.take_salsa_events();
    assert_eq!(
        function_query_will_execute_count_by_name(&db, "infer_flow_subject_type", &events),
        2
    );
}

#[test]
fn cached_unreachable_reads_keep_unknown_overrides() {
    const SOURCE: &str = r#"
        function inspect(value: string | number) {
            if (typeof value === "boolean") {
                /*first*/value;
                /*second*/value;
            }
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    db.clear_salsa_events();
    for marker in ["first", "second"] {
        assert_eq!(
            normalized_type_at(&db, module, SOURCE, marker, "value"),
            InferredTypeData::Unknown
        );
        let input = ExpressionTypeInput::new(&db, module, marked_range(SOURCE, marker, "value"));
        assert_eq!(
            infer_expression_is_promise(&db, input),
            TypeInferenceClassification::Indeterminate
        );
    }
    let events = db.take_salsa_events();
    assert_eq!(
        function_query_will_execute_count_by_name(&db, "infer_flow_subject_type", &events),
        1
    );
}

#[test]
fn loops_retain_only_facts_shared_by_reachable_predecessors() {
    use InferredTypeData::{Null, String};
    const SOURCE: &str = r#"
        function inspect(value: string | null) {
            while (value !== null) {
                /*body*/value;
            }
            /*exit*/value;
        }
        function withBreak(value: string | null, stop: boolean) {
            while (value !== null) {
                if (stop) break;
            }
            /*breakExit*/value;
        }
        function unknownValue(value: unknown) {
            if (typeof value === "string") {
                /*unknown*/value;
            }
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    for (marker, expected) in [
        ("body", &[String][..]),
        ("exit", &[Null]),
        ("breakExit", &[String, Null]),
        ("unknown", &[String]),
    ] {
        let ty = normalized_type_at(&db, module, SOURCE, marker, "value");
        assert_variants(&db, ty, expected, marker);
    }
}

#[test]
fn shifted_source_locations_do_not_reuse_stale_flow() {
    const SOURCE: &str =
        "function f(value: string | null) { if (value == null) return; /*read*/value; }";
    let fs = MemoryFileSystem::default();
    fs.insert("/src/index.ts".into(), SOURCE);
    let mut db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db.module_for_path(Utf8Path::new("/src/index.ts")).unwrap();
    assert_eq!(
        normalized_type_at(&db, module, SOURCE, "read", "value"),
        InferredTypeData::String
    );
    let changed = format!("\n\n{}", SOURCE.replace("==", "!="));
    fs.insert("/src/index.ts".into(), changed.as_str());
    let kind = resolve_js_module_kind_for_test(&fs, "/src/index.ts", true);
    salsa::Setter::to(module.set_kind(&mut db), kind);
    assert_eq!(
        normalized_type_at(&db, module, &changed, "read", "value"),
        InferredTypeData::Null
    );
}

#[test]
fn unwritten_const_and_let_bindings_narrow_at_their_reads() {
    use InferredTypeData::{Number, String};
    const SOURCE: &str = r#"
        declare function read(): string | number;
        function inspect() {
            const value = read();
            if (typeof value === "string") {
                /*const*/value;
            } else {
                /*constElse*/value;
            }
            let other: string | number = read();
            if (typeof other !== "number") {
                /*let*/other;
            }
            /*join*/other;
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    for (marker, expression, expected) in [
        ("const", "value", &[String][..]),
        ("constElse", "value", &[Number]),
        ("let", "other", &[String]),
        ("join", "other", &[String, Number]),
    ] {
        let ty = normalized_type_at(&db, module, SOURCE, marker, expression);
        assert_variants(&db, ty, expected, marker);
    }
}

#[test]
fn nullish_guards_distinguish_loose_and_strict_equality() {
    use InferredTypeData::{Null, String, Undefined};
    const SOURCE: &str = r#"
        function loose(value: string | null | undefined) {
            if (value == null) {
                /*looseThen*/value;
            } else {
                /*looseElse*/value;
            }
        }
        function strict(value: string | null | undefined) {
            if (value === null) {
                /*strictThen*/value;
            } else {
                /*strictElse*/value;
            }
            if (value !== undefined) {
                /*defined*/value;
            } else {
                /*undefined*/value;
            }
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    for (marker, expected) in [
        ("looseThen", &[Null, Undefined][..]),
        ("looseElse", &[String]),
        ("strictThen", &[Null]),
        ("strictElse", &[String, Undefined]),
        ("defined", &[String, Null]),
        ("undefined", &[Undefined]),
    ] {
        let ty = normalized_type_at(&db, module, SOURCE, marker, "value");
        assert_variants(&db, ty, expected, marker);
    }
}

#[test]
fn early_returns_preserve_facts_on_the_surviving_path() {
    use InferredTypeData::{Number, String};
    const SOURCE: &str = r#"
        function inspect(value: string | number | null | undefined) {
            if (value == null) return;
            /*nonNullish*/value;
            if (typeof value !== "string") return;
            /*string*/value;
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    for (marker, expected) in [("nonNullish", &[String, Number][..]), ("string", &[String])] {
        let ty = normalized_type_at(&db, module, SOURCE, marker, "value");
        assert_variants(&db, ty, expected, marker);
    }
}

#[test]
fn logical_and_conditional_expressions_narrow_only_the_selected_operand() {
    use InferredTypeData::{Null, String, Undefined};
    const SOURCE: &str = r#"
        function inspect(value: string | null | undefined) {
            /*andLeft*/value != null && /*andRight*/value;
            value == null || /*orRight*/value;
            /*coalesceLeft*/value ?? /*coalesceRight*/value;
            value != null ? /*consequent*/value : /*alternate*/value;
            /*join*/value;
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    for (marker, expected) in [
        ("andRight", &[String][..]),
        ("orRight", &[String]),
        ("coalesceRight", &[Null, Undefined]),
        ("consequent", &[String]),
        ("alternate", &[Null, Undefined]),
        ("andLeft", &[String, Null, Undefined]),
        ("coalesceLeft", &[String, Null, Undefined]),
        ("join", &[String, Null, Undefined]),
    ] {
        let ty = normalized_type_at(&db, module, SOURCE, marker, "value");
        assert_variants(&db, ty, expected, marker);
    }
}

#[test]
fn strict_literal_and_truthiness_guards_filter_literal_unions() {
    const SOURCE: &str = r#"
        function strings(value: "ready" | "") {
            if (value === "ready") {
                /*equal*/value;
            } else {
                /*notEqual*/value;
            }
            if (!value) {
                /*falsy*/value;
            } else {
                /*truthy*/value;
            }
            value && /*and*/value;
            value || /*or*/value;
        }
        function numbers(value: 0 | 1) {
            if (value !== 0) {
                /*one*/value;
            } else {
                /*zero*/value;
            }
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    for (marker, expected) in [
        ("equal", "ready"),
        ("notEqual", ""),
        ("falsy", ""),
        ("truthy", "ready"),
        ("and", "ready"),
        ("or", ""),
    ] {
        let ty = normalized_type_at(&db, module, SOURCE, marker, "value");
        assert!(
            is_inferred_string_literal(&db, ty, expected),
            "{marker}: got {}",
            format_inferred_type(&db, ty)
        );
    }
    for (marker, expected) in [("one", "1"), ("zero", "0")] {
        let ty = normalized_type_at(&db, module, SOURCE, marker, "value");
        assert!(
            is_inferred_number_literal(&db, ty, expected),
            "{marker}: got {}",
            format_inferred_type(&db, ty)
        );
    }
}

// Every expected type is the type that TypeScript 7.0.2 (`tsc --strict`) gives
// the same read or expression. Reads inside `if (!value)` keep their declared
// types, so `&&` and `||` there are typed as if no narrowing applied; only the
// `typeof` cases type `&&` with a narrowed left operand.
#[test]
fn falsy_branch_reads_keep_broad_primitives_while_logical_and_keeps_falsy_literals() {
    use InferredTypeData::{BigInt, Null, Number, String, Undefined};
    const SOURCE: &str = r#"
        declare const r: number;
        function strings(value: string | null) {
            if (!value) {
                /*string*/value;
                /*stringAnd*/value && r;
                /*stringOr*/value || r;
            }
        }
        function bigints(value: bigint | undefined) {
            if (!value) {
                /*bigint*/value;
                /*bigintAnd*/value && r;
            }
        }
        function literals(value: "" | "a" | null) {
            if (!value) {
                /*literal*/value;
            }
        }
        function narrowedString(value: string | boolean) {
            if (typeof value === "string") {
                /*narrowedStringAnd*/value && r;
            }
        }
        function narrowedBigint(value: bigint | boolean) {
            if (typeof value === "bigint") {
                /*narrowedBigintAnd*/value && r;
            }
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    let empty = InferredTypeData::Literal(InternedLiteral::new(
        &db,
        InferredLiteral::String(Text::new_static("").into()),
    ));
    let zero = InferredTypeData::Literal(InternedLiteral::new(
        &db,
        InferredLiteral::BigInt(Text::new_static("0n")),
    ));
    for (marker, expression, expected) in [
        ("string", "value", &[String, Null][..]),
        ("bigint", "value", &[BigInt, Undefined]),
        ("literal", "value", &[empty, Null]),
        ("stringAnd", "value && r", &[empty, Null, Number]),
        ("stringOr", "value || r", &[String, Number]),
        ("bigintAnd", "value && r", &[zero, Undefined, Number]),
        ("narrowedStringAnd", "value && r", &[empty, Number]),
        ("narrowedBigintAnd", "value && r", &[zero, Number]),
    ] {
        let ty = normalized_type_at(&db, module, SOURCE, marker, expression);
        assert_variants(&db, ty, expected, marker);
    }
}

// TypeScript 7.0.2 (`tsc --strict`) types these `&&` expressions as
// `string | 0`, `string | 0 | null`, and `string | 0`. Biome deliberately keeps
// `number` in place of `0`, because `-0` and `NaN` are falsy numbers too, so
// `NaN && s` evaluates to `NaN`, which `0` does not describe.
#[test]
fn logical_and_keeps_broad_number_as_its_falsy_part() {
    use InferredTypeData::{Null, Number, String};
    const SOURCE: &str = r#"
        declare const s: string;
        declare const plain: number;
        /*plainAnd*/plain && s;
        function falsyBranch(value: number | null) {
            if (!value) {
                /*falsyBranchAnd*/value && s;
            }
        }
        function narrowed(value: number | string) {
            if (typeof value === "number") {
                /*narrowedAnd*/value && s;
            }
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    for (marker, expression, expected) in [
        // Non-flow path: no condition tests `plain`.
        ("plainAnd", "plain && s", &[Number, String][..]),
        // Non-flow path: the read keeps its declared type `number | null` in
        // the falsy branch, so flow gives it no override.
        ("falsyBranchAnd", "value && s", &[Number, Null, String]),
        // Flow path: `typeof` narrows the read to `number`, so `falsy_values`
        // gives the left operand's part of the value.
        ("narrowedAnd", "value && s", &[Number, String]),
    ] {
        let ty = normalized_type_at(&db, module, SOURCE, marker, expression);
        assert_variants(&db, ty, expected, marker);
    }
}

// TypeScript 7.0.2 (`tsc --strict`) types each conditional expression below
// as the union of its branches. A test that can never be truthy, or never
// falsy, removes no branch. A branch of type `never` adds nothing. TypeScript
// types a read of the tested variable as `never` when the test leaves the
// variable no value, and Biome reads it as Unknown, so such a read adds
// nothing either. The `narrowed*` cases and `nullishBranch` reach the
// expression with a narrowed test or branch, and the others without.
#[test]
fn conditional_expressions_keep_both_branches() {
    const SOURCE: &str = r#"
        interface Foo { a: number }
        declare function fail(): never;
        function declaredInterface(x: Foo) { const r = /*declaredInterface*/x ? 1 : "s"; }
        function declaredObject(x: object) { const r = /*declaredObject*/x ? 1 : "s"; }
        function literalTrue() { const r = /*literalTrue*/true ? 1 : "s"; }
        function literalFalse() { const r = /*literalFalse*/false ? 1 : "s"; }
        function never(x: never) { const r = /*never*/x ? 1 : "s"; }
        function narrowedInterface(x: Foo | undefined) { if (x !== undefined) { const r = /*narrowedInterface*/x ? 1 : "s"; } }
        function narrowedObject(x: object | null) { if (x !== null) { const r = /*narrowedObject*/x ? 1 : "s"; } }
        function narrowedBranch(x: Foo | null, y: string | null) { if (x !== null && y !== null) { const r = /*narrowedBranch*/x ? 1 : y; } }
        function sameVariable(x: Foo) { const r = /*sameVariable*/x ? 1 : x; }
        function narrowedSameVariable(x: Foo | null) { if (x) { const r = /*narrowedSameVariable*/x ? 1 : x; } }
        function neverBranch(x: Foo) { const r = /*neverBranch*/x ? 1 : fail(); }
        function sameVariableTruthy(x: null) { const r = /*sameVariableTruthy*/x ? x : 1; }
        function parenthesized(x: Foo) { const r = /*parenthesized*/(x) ? 1 : (x); }
        function otherVariable(x: Foo, y: Foo) { const r = /*otherVariable*/x ? 1 : y; }
        function nullishBranch(x: Foo | null) { if (x) { const r = /*nullishBranch*/x ? x.a : undefined; } }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    let mismatches: Vec<_> = [
        (
            "declaredInterface",
            r#"x ? 1 : "s""#,
            &["number: 1", "string: s"][..],
        ),
        (
            "declaredObject",
            r#"x ? 1 : "s""#,
            &["number: 1", "string: s"],
        ),
        (
            "literalTrue",
            r#"true ? 1 : "s""#,
            &["number: 1", "string: s"],
        ),
        (
            "literalFalse",
            r#"false ? 1 : "s""#,
            &["number: 1", "string: s"],
        ),
        ("never", r#"x ? 1 : "s""#, &["number: 1", "string: s"]),
        (
            "narrowedInterface",
            r#"x ? 1 : "s""#,
            &["number: 1", "string: s"],
        ),
        (
            "narrowedObject",
            r#"x ? 1 : "s""#,
            &["number: 1", "string: s"],
        ),
        ("narrowedBranch", "x ? 1 : y", &["number: 1", "string"]),
        ("sameVariable", "x ? 1 : x", &["number: 1"]),
        ("narrowedSameVariable", "x ? 1 : x", &["number: 1"]),
        ("neverBranch", "x ? 1 : fail()", &["number: 1"]),
        ("sameVariableTruthy", "x ? x : 1", &["number: 1"]),
        ("parenthesized", "(x) ? 1 : (x)", &["number: 1"]),
        ("otherVariable", "x ? 1 : y", &["Foo", "number: 1"]),
        (
            "nullishBranch",
            "x ? x.a : undefined",
            &["number", "undefined"],
        ),
    ]
    .into_iter()
    .filter_map(|(marker, expression, expected)| {
        let ty = normalized_type_at(&db, module, SOURCE, marker, expression);
        let actual = variant_texts(&db, ty);
        (actual != expected).then(|| format!("{marker}: expected {expected:?}, got {actual:?}"))
    })
    .collect();
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[test]
fn enclosing_member_and_call_queries_use_the_narrowed_read() {
    use InferredTypeData::{Number, String};
    const SOURCE: &str = r#"
        declare function identity<T>(value: T): T;
        function inspect(value: string | number) {
            if (typeof value === "string") {
                /*argument*/identity(value);
            } else {
                /*otherArgument*/identity(value);
            }
        }
        function members(value: { length: number; method(): string } | null) {
            if (value !== null) {
                /*member*/value?.length;
                /*method*/value?.method();
                /*nestedArgument*/identity(value?.length);
            }
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    for (marker, expression, expected) in [
        ("member", "value?.length", Number),
        ("method", "value?.method()", String),
        ("argument", "identity(value)", String),
        ("otherArgument", "identity(value)", Number),
        ("nestedArgument", "identity(value?.length)", Number),
    ] {
        let ty = normalized_type_at(&db, module, SOURCE, marker, expression);
        assert_variants(&db, ty, &[expected], marker);
    }
}

#[test]
fn narrowing_is_isolated_by_binding_identity() {
    use InferredTypeData::{Null, Number, String};
    const SOURCE: &str = r#"
        declare function read(): number | null;
        function inspect(value: string | number) {
            if (typeof value === "string") {
                {
                    const value = read();
                    if (value !== null) {
                        /*inner*/value;
                    }
                    /*innerJoin*/value;
                }
                /*outer*/value;
            }
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    for (marker, expected) in [
        ("inner", &[Number][..]),
        ("innerJoin", &[Number, Null]),
        ("outer", &[String]),
    ] {
        let ty = normalized_type_at(&db, module, SOURCE, marker, "value");
        assert_variants(&db, ty, expected, marker);
    }
}

// TypeScript 7.0.2 (`tsc --strict`) gives `number` after the write and
// `string` in the closure, which is created after the test.
#[test]
fn writes_narrow_and_captures_continue_the_flow() {
    use InferredTypeData::{Number, String};
    const SOURCE: &str = r#"
        function reassigned(value: string | number) {
            if (typeof value === "string") {
                value = 0;
                /*written*/value;
            }
        }
        function captured(value: string | number) {
            if (typeof value === "string") {
                return () => /*captured*/value;
            }
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    for (marker, expected) in [("written", &[Number][..]), ("captured", &[String])] {
        let ty = normalized_type_at(&db, module, SOURCE, marker, "value");
        assert_variants(&db, ty, expected, marker);
    }
}

#[test]
fn structural_types_keep_falsy_primitive_possibilities() {
    const SOURCE: &str = r#"
        interface Value {}
        function inspect(value: Value | null) {
            if (!value) {
                /*interface*/value;
            }
        }
        function anonymous(value: {} | null) {
            if (!value) {
                /*object*/value;
            }
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    for marker in ["interface", "object"] {
        let ty = normalized_type_at(&db, module, SOURCE, marker, "value");
        assert!(contains_inferred_null(&db, ty));
        assert_ne!(
            ty,
            InferredTypeData::Null,
            "{marker}: primitives must remain possible"
        );
    }
}

#[test]
fn consumers_keep_structural_truthiness_and_void_results_uncertain() {
    const SOURCE: &str = r#"
        interface Value {}
        class ValueClass {}
        function anonymous(value: {} | null) {
            if (value == null) return;
            /*object*/value;
        }
        function named(value: Value | null) {
            if (value == null) return;
            /*interface*/value;
        }
        function classShape(value: ValueClass | null) {
            if (value == null) return;
            /*class*/value;
        }
        function ignoredResult(value: string | void) {
            if (typeof value !== "string") {
                /*void*/value;
            }
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    for marker in ["object", "interface", "class"] {
        let ty = normalized_type_at(&db, module, SOURCE, marker, "value");
        assert!(
            !biome_js_type_info::InferredType::new(&db, ty).is_always_truthy(),
            "{marker}"
        );
    }
    assert_eq!(
        normalized_type_at(&db, module, SOURCE, "void", "value"),
        InferredTypeData::Unknown
    );
}

/// Returns the sorted names of the members of the union `ty`, or the name of
/// `ty` itself when it is not a union. A name is the first line of the
/// formatted type, or the declared name of an interface.
fn variant_names(db: &TestModuleDb, ty: InferredTypeData) -> Vec<String> {
    let variants = match ty {
        InferredTypeData::Union(union) => union.types(db).to_vec(),
        _ => vec![ty],
    };
    let mut names: Vec<_> = variants
        .into_iter()
        .map(|ty| {
            let text = format_inferred_type(db, ty);
            let line = text.lines().next().unwrap_or_default();
            let line = line.strip_suffix(" {").unwrap_or(line);
            line.strip_prefix("interface \"")
                .and_then(|name| name.strip_suffix('"'))
                .unwrap_or(line)
                .to_owned()
        })
        .collect();
    names.sort();
    names
}

const OBJECT_TYPES: &str = r#"
    interface Foo { a: number }
    interface Len { length: number }
    interface Fixed { toFixed(): string }
    interface Callable { (): void }
    interface CallFoo { (): void; foo: string }
    interface CallChild extends Callable { foo: string }
    interface Child extends Foo { b: string }
    interface Empty {}
    interface Pad { padStart(n: number): string }
    interface Str { toString(): string }
    interface Desc { description?: string }
    interface ValueOf { valueOf(): number }
    class K { k = 1 }
    class L { length = 0 }
    class E {}
"#;

/// Asserts the type of `x` at each marker of `source` by its sorted member
/// names from [`variant_names`]. The declarations in [`OBJECT_TYPES`] precede
/// `source`, so it can use them.
fn assert_object_reads(source: &str, reads: &[(&str, &[&str])]) {
    let source = format!("{OBJECT_TYPES}{source}");
    let (db, module) = narrowing_db(&source);
    for (marker, expected) in reads {
        let ty = normalized_type_at(&db, module, &source, marker, "x");
        assert_eq!(variant_names(&db, ty), *expected, "{marker}");
    }
}

// Every expected type is the type that TypeScript 7.0.2 (`tsc --strict`) gives
// the read, unless a comment gives TypeScript's type. Where a comment gives it,
// Biome keeps an object type that a falsy primitive can have, so its type is
// wider.
#[test]
fn falsy_branch_removes_object_types_that_no_falsy_primitive_satisfies() {
    assert_object_reads(
        r#"
        function f1(x: Foo | undefined) { if (!x) /*foo*/x; }
        function f2(x: {} | undefined) { if (!x) /*empty*/x; }
        function f3(x: K | 0) { if (!x) /*classZero*/x; }
        function f4(x: { a?: number } | undefined) { if (!x) /*weak*/x; }
        function f5(x: Desc | undefined) { if (!x) /*description*/x; }
        function f6(x: Child | undefined) { if (!x) /*child*/x; }
        function f7(x: Function | undefined) { if (!x) /*function*/x; }
        function f8(x: Len | undefined) { if (!x) /*len*/x; }
        function f9(x: Fixed | undefined) { if (!x) /*fixed*/x; }
        function f10(x: ValueOf | null) { if (!x) /*valueOf*/x; }
        function f11(x: Object | undefined) { if (!x) /*object*/x; }
        function f12(x: Empty | undefined) { if (!x) /*emptyInterface*/x; }
        function f13(x: E | undefined) { if (!x) /*emptyClass*/x; }
        function f14<T extends Foo>(x: T | undefined) { if (!x) /*generic*/x; }
        "#,
        &[
            ("foo", &["undefined"]),
            ("empty", &["Object", "undefined"]),
            ("classZero", &["number: 0"]),
            ("weak", &["undefined"]),
            ("description", &["undefined"]),
            ("child", &["undefined"]),
            ("function", &["undefined"]),
            // TypeScript: `undefined`. `""` has `length`.
            ("len", &["Len", "undefined"]),
            // TypeScript: `undefined`. `0` has `toFixed`.
            ("fixed", &["Fixed", "undefined"]),
            // TypeScript: `null`. `0` has `valueOf`.
            ("valueOf", &["ValueOf", "null"]),
            // TypeScript: `undefined`. Every primitive has the members of
            // `Object`.
            ("object", &["instanceof Object", "undefined"]),
            // TypeScript: `undefined`, because only `{}` written as a type
            // literal keeps falsy values.
            ("emptyInterface", &["Empty", "undefined"]),
            // TypeScript: `undefined`, because only `{}` written as a type
            // literal keeps falsy values.
            ("emptyClass", &["instanceof E", "undefined"]),
            ("generic", &["undefined"]),
        ],
    );
}

// Every expected type is the type that TypeScript 7.0.2 (`tsc --strict`) gives
// the read, unless a comment gives TypeScript's type, and a read that
// TypeScript types as `never` is Unknown. The falsy branch removes a type
// parameter whose constraint has no falsy value and keeps one whose
// constraint has one. Biome keeps `T extends Len`, because `""` is a falsy
// `Len`, which is wider.
#[test]
fn falsy_branch_removes_type_parameters_without_falsy_values() {
    assert_object_reads(
        r#"
        function g1<T extends Foo>(x: T | undefined) { if (!x) /*foo*/x; else /*fooElse*/x; }
        function g2<T extends Foo>(x: T) { if (!x) /*only*/x; }
        function g3<T extends Len>(x: T | undefined) { if (!x) /*len*/x; }
        function g4<T extends string>(x: T | undefined) { if (!x) /*string*/x; }
        function g5<T extends object>(x: T | null) { if (!x) /*object*/x; }
        function g6<T extends {}>(x: T | null) { if (!x) /*empty*/x; }
        function g7<T>(x: T | null) { if (!x) /*unconstrained*/x; }
        function g8<T extends Foo | null>(x: T) { if (!x) /*nullable*/x; }
        function g9<T extends () => void>(x: T | undefined) { if (!x) /*function*/x; }
        function g10<T extends Foo>(x: T | undefined, c: boolean) { if (x && c) {} else /*and*/x; }
        function g11<T extends Foo>(x: T | undefined) { if (!x) return; /*after*/x; }
        function g12<T extends Foo>(x: T & {} | undefined) { if (!x) /*intersection*/x; }
        function g13<T extends true>(x: T | undefined) { if (!x) /*true*/x; }
        "#,
        &[
            ("foo", &["undefined"]),
            ("fooElse", &["instanceof T"]),
            ("only", &["unknown"]),
            // TypeScript: `undefined`. `""` has `length`.
            ("len", &["instanceof T", "undefined"]),
            ("string", &["instanceof T", "undefined"]),
            ("object", &["null"]),
            ("empty", &["instanceof T", "null"]),
            ("unconstrained", &["instanceof T", "null"]),
            ("nullable", &["instanceof T"]),
            ("function", &["undefined"]),
            ("and", &["instanceof T", "undefined"]),
            ("after", &["instanceof T"]),
            ("intersection", &["undefined"]),
            ("true", &["undefined"]),
        ],
    );
}

// Every expected type is the type that TypeScript 7.0.2 (`tsc --strict`) gives
// the read, unless a comment gives TypeScript's type. A read that TypeScript
// types as `never` is Unknown.
#[test]
fn typeof_removes_or_replaces_object_types() {
    assert_object_reads(
        r#"
        function t1(x: string | Foo) { if (typeof x === "string") /*stringFoo*/x; else /*stringFooElse*/x; }
        function t2(x: number | Len) { if (typeof x === "string") /*stringLen*/x; else /*stringLenElse*/x; }
        function t3(x: {}) { if (typeof x === "string") /*stringEmpty*/x; }
        function t4(x: Empty | number) { if (typeof x === "string") /*stringEmptyInterface*/x; }
        function t5(x: K | string) { if (typeof x === "string") /*stringClass*/x; else /*stringClassElse*/x; }
        function t6(x: Callable | string) { if (typeof x === "string") /*stringCallable*/x; }
        function t7(x: Fixed | number) { if (typeof x === "number") /*numberFixed*/x; else /*numberFixedElse*/x; }
        function t8(x: Foo | boolean) { if (typeof x === "boolean") /*booleanFoo*/x; else /*booleanFooElse*/x; }
        function t9(x: Foo | number) { if (typeof x === "boolean") /*booleanNever*/x; }
        function t10(x: Len | number) { if (typeof x === "symbol") /*symbolLen*/x; else /*symbolLenElse*/x; }
        function t11(x: Foo | number) { if (typeof x === "bigint") /*bigintFoo*/x; }
        function t12(x: Foo | undefined) { if (typeof x === "undefined") /*undefinedFoo*/x; }
        function t13(x: {} | undefined) { if (typeof x === "undefined") /*undefinedEmpty*/x; }
        function t14(x: Foo | undefined) { if (typeof x !== "undefined") /*notUndefinedFoo*/x; }
        function t15(x: Foo | (() => void)) { if (typeof x === "function") /*functionFoo*/x; else /*functionFooElse*/x; }
        function t16(x: Len | string) { if (typeof x === "function") /*functionLen*/x; else /*functionLenElse*/x; }
        function t17(x: {}) { if (typeof x === "function") /*functionEmpty*/x; }
        function t18(x: K | (() => void)) { if (typeof x === "function") /*functionClass*/x; else /*functionClassElse*/x; }
        function t19(x: Date | (() => void)) { if (typeof x === "function") /*functionDate*/x; }
        function t20(x: CallFoo | string) { if (typeof x === "function") /*functionCallable*/x; else /*functionCallableElse*/x; }
        function t21(x: CallChild | string) { if (typeof x === "function") /*functionInherited*/x; }
        function t22(x: string | Foo | null) { if (typeof x !== "object") /*notObjectFoo*/x; else /*notObjectFooElse*/x; }
        function t23(x: Foo | null) { if (typeof x !== "object") /*notObjectNever*/x; }
        function t24(x: Date | string) { if (typeof x !== "object") /*notObjectDate*/x; }
        function t25(x: CallFoo | string) { if (typeof x !== "object") /*notObjectCallFoo*/x; }
        function t26(x: Callable | null) { if (typeof x !== "object") /*notObjectCallable*/x; }
        function t27(x: string | Len | null) { if (typeof x !== "object") /*notObjectLen*/x; }
        function t28(x: L | number) { if (typeof x === "string") /*stringClassLength*/x; }
        function t29(x: Pad | number) { if (typeof x === "string") /*stringPad*/x; }
        function t30(x: Desc | number) { if (typeof x === "symbol") /*symbolDescription*/x; }
        function t31(x: Str | number) { if (typeof x === "bigint") /*bigintString*/x; }
        function t32(x: E | number) { if (typeof x === "string") /*stringEmptyClass*/x; }
        function t33(x: { length: number; foo?: string } | number) { if (typeof x === "string") /*stringOptional*/x; }
        "#,
        &[
            ("stringFoo", &["string"]),
            ("stringFooElse", &["Foo"]),
            ("stringLen", &["string"]),
            ("stringLenElse", &["Len", "number"]),
            ("stringEmpty", &["string"]),
            ("stringEmptyInterface", &["string"]),
            ("stringClass", &["string"]),
            ("stringClassElse", &["instanceof K"]),
            ("stringCallable", &["string"]),
            ("numberFixed", &["number"]),
            ("numberFixedElse", &["Fixed"]),
            ("booleanFoo", &["boolean"]),
            ("booleanFooElse", &["Foo"]),
            ("booleanNever", &["unknown"]),
            ("symbolLen", &["unknown"]),
            ("symbolLenElse", &["Len", "number"]),
            ("bigintFoo", &["unknown"]),
            ("undefinedFoo", &["undefined"]),
            ("undefinedEmpty", &["undefined"]),
            ("notUndefinedFoo", &["Foo"]),
            ("functionFoo", &["sync Function"]),
            ("functionFooElse", &["Foo"]),
            ("functionLen", &["instanceof Function"]),
            ("functionLenElse", &["Len", "string"]),
            ("functionEmpty", &["instanceof Function"]),
            ("functionClass", &["sync Function"]),
            ("functionClassElse", &["instanceof K"]),
            ("functionDate", &["sync Function"]),
            ("functionCallable", &["CallFoo"]),
            // TypeScript: `string`. The false branch of `"function"` keeps
            // object types.
            ("functionCallableElse", &["CallFoo", "string"]),
            ("functionInherited", &["CallChild"]),
            ("notObjectFoo", &["string"]),
            ("notObjectFooElse", &["Foo", "null"]),
            ("notObjectNever", &["unknown"]),
            ("notObjectDate", &["string"]),
            ("notObjectCallFoo", &["CallFoo", "string"]),
            ("notObjectCallable", &["Callable"]),
            // TypeScript: `string`. Every string has `length`.
            ("notObjectLen", &["Len", "string"]),
            // TypeScript: `string`. A class can declare private members, which
            // no string has, and Biome does not model them.
            ("stringClassLength", &["instanceof L"]),
            // TypeScript: `string`. `padStart` comes from a newer library
            // than the generated globals.
            ("stringPad", &["Pad"]),
            // TypeScript: `symbol`. `description` comes from a newer library
            // than the generated globals.
            ("symbolDescription", &["Desc"]),
            // TypeScript: `bigint`. The generated globals have no `BigInt`.
            ("bigintString", &["Str"]),
            // TypeScript: `string`. A class can declare private members.
            ("stringEmptyClass", &["instanceof E"]),
            // TypeScript: `never`. TypeScript replaces an object type with the
            // primitive only when the primitive also has its optional members.
            ("stringOptional", &["string"]),
        ],
    );
}

// Each interface of a layer extends every interface of the layer above, so the
// number of inheritance paths from `Leaf` to the top grows exponentially with
// the depth, while the number of interfaces grows linearly. The comparison with
// falsy primitives finishes quickly only when it inspects each interface once.
#[test]
fn falsy_branch_compares_diamond_hierarchies_once_per_interface() {
    const WIDTH: usize = 3;
    const LAYERS: usize = 15;
    let layer_names = |layer: usize| {
        (0..WIDTH)
            .map(|index| format!("I{layer}_{index}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut source = String::new();
    for index in 0..WIDTH {
        source.push_str(&format!("interface I0_{index} {{}}\n"));
    }
    for layer in 1..LAYERS {
        let parents = layer_names(layer - 1);
        for index in 0..WIDTH {
            source.push_str(&format!(
                "interface I{layer}_{index} extends {parents} {{}}\n"
            ));
        }
    }
    source.push_str(&format!(
        "interface Leaf extends {} {{ z: number }}\n\
         function f(x: Leaf | undefined) {{ if (!x) /*leaf*/x; }}\n",
        layer_names(LAYERS - 1)
    ));
    let (db, module) = narrowing_db(&source);
    let ty = normalized_type_at(&db, module, &source, "leaf", "x");
    assert_eq!(variant_names(&db, ty), ["undefined"]);
}

// Every expected type is the type that TypeScript 7.0.2 (`tsc --strict`) gives
// the read, unless a comment gives TypeScript's type. An interface merged into
// a class can give its instances a call signature, of its own or through its
// `extends` clause.
#[test]
fn typeof_function_keeps_classes_that_merged_interfaces_make_callable() {
    assert_object_reads(
        r#"
        class F { f = 1 } interface F extends Callable {}
        class G { g = 1 } interface G { (): void }
        function t1(x: F | string) { if (typeof x === "function") /*functionBase*/x; else /*functionBaseElse*/x; }
        function t2(x: G | string) { if (typeof x === "function") /*functionOwn*/x; else /*functionOwnElse*/x; }
        "#,
        &[
            ("functionBase", &["instanceof F"]),
            // TypeScript: `string`. The false branch of `"function"` keeps
            // object types.
            ("functionBaseElse", &["instanceof F", "string"]),
            ("functionOwn", &["instanceof G"]),
            // TypeScript: `string`, as above.
            ("functionOwnElse", &["instanceof G", "string"]),
        ],
    );
}

// TypeScript 7.0.2 (`tsc --strict`) types both `&&` expressions as
// `1 | undefined`. `typeof` narrows each left operand, so the type of `&&`
// includes the falsy values of the narrowed operand. Biome keeps `Len` because
// `""` has `length`.
#[test]
fn logical_and_removes_object_types_from_its_falsy_part() {
    const SOURCE: &str = r#"
        interface Foo { a: number }
        interface Len { length: number }
        function f1(x: Foo | string | undefined) { if (typeof x !== "string") /*foo*/x && 1; }
        function f2(x: Len | number | undefined) { if (typeof x !== "number") /*len*/x && 1; }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    for (marker, expected) in [
        ("foo", &["number: 1", "undefined"][..]),
        ("len", &["Len", "number: 1", "undefined"]),
    ] {
        let ty = normalized_type_at(&db, module, SOURCE, marker, "x && 1");
        assert_eq!(variant_names(&db, ty), expected, "{marker}");
    }
}

#[test]
fn hoisted_initialization_prevents_stale_facts() {
    const SOURCE: &str = r#"
        function hoisted(flag: boolean) {
            if (typeof value !== "object") {
                var value: string | null = flag ? "ready" : null;
                /*hoisted*/value;
            }
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    let ty = normalized_type_at(&db, module, SOURCE, "hoisted", "value");
    assert_variants(
        &db,
        ty,
        &[InferredTypeData::String, InferredTypeData::Null],
        "hoisted",
    );
}

// TypeScript 7.0.2 (`tsc --strict`) narrows every read below to `string`,
// although a direct `eval` or a mapped `arguments` object can set `value` to
// `null`. Biome deliberately copies this unsound narrowing; `NARROWING.md`
// lists it among the deliberate choices.
#[test]
fn eval_and_arguments_do_not_prevent_narrowing() {
    const SOURCE: &str = r#"
        function reads(value: string | null) {
            if (value !== null) {
                arguments.length;
                /*reads*/value;
            }
        }
        function writes(value: string | null) {
            if (value !== null) {
                arguments[0] = null;
                /*writes*/value;
            }
        }
        function direct(value: string | null) {
            if (value !== null) {
                eval("value = null");
                /*eval*/value;
            }
        }
        function nested(value: string | null) {
            const all = () => arguments;
            if (value !== null) {
                /*nested*/value;
            }
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    for marker in ["reads", "writes", "eval", "nested"] {
        let ty = normalized_type_at(&db, module, SOURCE, marker, "value");
        assert_variants(&db, ty, &[InferredTypeData::String], marker);
    }
}

// TypeScript 7.0.2 (`tsc --strict`) narrows `a` to `string` and `first` to
// `number`.
#[test]
fn variables_declared_by_destructuring_narrow() {
    use InferredTypeData::{Number, String};
    const SOURCE: &str = r#"
        declare function make(): { a: string | null; b: [number | undefined] };
        function parameter({ a }: { a: string | null }) {
            if (a !== null) {
                /*parameter*/a;
            }
        }
        function declared() {
            const { a, b: [first] } = make();
            if (a !== null) {
                /*const*/a;
            }
            if (first !== undefined) {
                /*array*/first;
            }
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    for (marker, expression, expected) in [
        ("parameter", "a", String),
        ("const", "a", String),
        ("array", "first", Number),
    ] {
        let ty = normalized_type_at(&db, module, SOURCE, marker, expression);
        assert_variants(&db, ty, &[expected], marker);
    }
}

// TypeScript 7.0.2 (`tsc --strict`) types `size` as `number | "auto"` at both
// reads, and `first` as `string | number | undefined` before the condition and
// `string | number` after it. The declared type that Biome gives a
// destructured variable ignores defaults, so it lacks `"auto"` for `size` and
// `number` for `first`, and narrowing it would give a type narrower than
// TypeScript's.
#[test]
fn variables_with_destructuring_defaults_do_not_narrow() {
    const SOURCE: &str = r#"
        declare function options(): { size?: number; pair?: [string | undefined] };
        function declared() {
            const { size = "auto", pair: [first] = [0] } = options();
            /*sizeBefore*/size;
            if (size !== undefined) {
                /*size*/size;
            }
            /*firstBefore*/first;
            if (first !== undefined) {
                /*first*/first;
            }
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    for name in ["size", "first"] {
        let before = normalized_type_at(&db, module, SOURCE, &format!("{name}Before"), name);
        let after = normalized_type_at(&db, module, SOURCE, name, name);
        assert_eq!(
            after,
            before,
            "{name}: got {}",
            format_inferred_type(&db, after)
        );
    }
}

// TypeScript 7.0.2 (`tsc --strict`) narrows the read to `string`.
#[test]
fn destructuring_and_logical_assignments_to_other_variables_keep_narrowing() {
    const SOURCE: &str = r#"
        declare const numbers: (number | undefined)[];
        function assignments(value: string | null) {
            let other: number | undefined;
            [other] = numbers;
            ({ other } = { other: 1 });
            other ??= 1;
            if (value !== null) {
                [other] = numbers;
                other ||= 2;
                other &&= 3;
                /*read*/value;
            }
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    let ty = normalized_type_at(&db, module, SOURCE, "read", "value");
    assert_variants(&db, ty, &[InferredTypeData::String], "read");
}

// TypeScript 7.0.2 (`tsc --strict`) narrows every read below to `string`,
// because none of the writes comes between the condition and the read, and
// a write in a closure that the function doesn't call where it is defined
// never cancels narrowing.
#[test]
fn variables_written_by_destructuring_or_logical_assignments_narrow() {
    use InferredTypeData::String;
    const SOURCE: &str = r#"
        declare function read(): string | null;
        function arrayPattern(value: string | null) {
            if (value !== null) {
                /*array*/value;
            }
            [value] = [read()];
        }
        function objectPattern(value: string | null) {
            if (value !== null) {
                /*object*/value;
            }
            ({ value } = { value: read() });
        }
        function logical(value: string | null, fallback: string) {
            if (value !== null) {
                /*logical*/value;
            }
            value ??= fallback;
        }
        function nested(value: string | null) {
            const reset = () => {
                [value] = [null];
            };
            if (value !== null) {
                /*nested*/value;
            }
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    for marker in ["array", "object", "logical", "nested"] {
        let ty = normalized_type_at(&db, module, SOURCE, marker, "value");
        assert_variants(&db, ty, &[String], marker);
    }
}

// TypeScript 7.0.2 (`tsc --strict`) gives every read below the expected type.
// A method of a class expression keeps the narrowing of a parameter that it
// captures, when nothing writes the parameter. TypeScript analyzes a class
// field with an initializer on its own, so reads in the field keep their
// declared type.
#[test]
fn class_expressions_keep_narrowing_outside_their_members() {
    use InferredTypeData::{Null, String};
    const SOURCE: &str = r#"
        declare function base(value: string): new () => object;
        declare function decorate(value: string): (target: unknown, context: unknown) => void;
        function members(value: string | null) {
            if (value !== null) {
                const Derived = @decorate(/*decorator*/value) class extends base(/*extends*/value) {
                    field = /*field*/value;
                    static shared = /*static*/value;
                    method() {
                        return /*method*/value;
                    }
                };
                /*after*/value;
            }
        }
        function conditions(value: string | null) {
            if (value) {
            }
            const Checker = class {
                check() {
                    if (value === null) {
                        return;
                    }
                }
            };
            /*outside*/value;
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    for (marker, expected) in [
        ("decorator", &[String][..]),
        ("extends", &[String]),
        ("field", &[String, Null]),
        ("static", &[String, Null]),
        ("method", &[String]),
        ("after", &[String]),
        ("outside", &[String, Null]),
    ] {
        let ty = normalized_type_at(&db, module, SOURCE, marker, "value");
        assert_variants(&db, ty, expected, marker);
    }
    // Neither a `declare` statement nor a default-exported class stops
    // narrowing in the module.
    const MODULE: &str = r#"
        declare function read(): string | null;
        const value = read();
        if (value !== null) {
            /*module*/value;
        }
        export default class {
            field = 1;
        }
    "#;
    let (db, module) = narrowing_db(MODULE);
    let ty = normalized_type_at(&db, module, MODULE, "module", "value");
    assert_variants(&db, ty, &[String], "module");
}

// TypeScript 7.0.2 (`tsc --strict`) narrows every read below to `string`.
#[test]
fn unmodelled_statements_elsewhere_keep_narrowing() {
    const SOURCE: &str = r#"
        function classes(value: string | null) {
            class Local {
                field = 1;
            }
            if (value !== null) {
                /*class*/value;
            }
        }
        function enums(value: string | null) {
            enum Choice {
                A,
                B,
            }
            if (value !== null) {
                /*enum*/value;
            }
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    for marker in ["class", "enum"] {
        let ty = normalized_type_at(&db, module, SOURCE, marker, "value");
        assert_variants(&db, ty, &[InferredTypeData::String], marker);
    }
}

// TypeScript 7.0.2 (`tsc --strict`) gives `string | null` after both loops,
// because the `break` leaves the first loop while `value` is a `string`, and the
// `continue` reaches the test of the second loop while `value` is `null`. It
// gives `string` at the test of the third loop, which only the `continue` in
// its `switch` reaches.
#[test]
fn jumps_out_of_try_and_switch_statements_reach_their_targets() {
    use InferredTypeData::{Null, String};
    const SOURCE: &str = r#"
        declare function check(): boolean;
        declare function test(value: string): boolean;
        function breaks(value: string | null) {
            while (value !== null) {
                try {
                    if (check()) {
                        break;
                    }
                } finally {
                }
            }
            /*break*/value;
        }
        function continues(value: string | null) {
            do {
                if (value === null) {
                    try {
                        if (check()) {
                            continue;
                        }
                    } finally {
                    }
                    return;
                }
            } while (check());
            /*continue*/value;
        }
        function continueTarget(value: string | null) {
            do {
                if (value !== null) {
                    switch (check()) {
                        case true:
                            continue;
                    }
                }
                return;
            } while (test(/*test*/value));
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    for (marker, expected) in [
        ("break", &[String, Null][..]),
        ("continue", &[String, Null]),
        ("test", &[String]),
    ] {
        let ty = normalized_type_at(&db, module, SOURCE, marker, "value");
        assert_variants(&db, ty, expected, marker);
    }
}

// TypeScript 7.0.2 (`tsc --strict`) narrows the decorator, the `extends`
// expression, the enum initializer, the static block, and the read after the
// class to `string`, and gives `string | null` in the method, because a method
// of a class declaration does not see the narrowing around the class. The
// static block runs where the class is evaluated.
#[test]
fn class_and_enum_declarations_keep_narrowing_outside_their_members() {
    use InferredTypeData::{Null, String};
    const SOURCE: &str = r#"
        declare function base(value: string): new () => object;
        declare function decorate(value: string): (target: unknown, context: unknown) => void;
        function declarations(value: string | null) {
            if (value !== null) {
                @decorate(/*decorator*/value)
                class Derived extends base(/*extends*/value) {
                    method() {
                        return /*method*/value;
                    }
                    static {
                        /*static*/value;
                    }
                }
                enum Sizes {
                    Small = /*enum*/value.length,
                }
                /*after*/value;
            }
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    for (marker, expected) in [
        ("decorator", &[String][..]),
        ("extends", &[String]),
        ("method", &[String, Null]),
        ("static", &[String]),
        ("enum", &[String]),
        ("after", &[String]),
    ] {
        let ty = normalized_type_at(&db, module, SOURCE, marker, "value");
        assert_variants(&db, ty, expected, marker);
    }
}

// TypeScript 7.0.2 (`tsc --strict`) narrows `local` to `string` and keeps
// `outer` as `string | null`, because a namespace body does not see the
// narrowing of the module around it.
#[test]
fn namespaces_narrow_their_own_variables() {
    use InferredTypeData::{Null, String};
    const SOURCE: &str = r#"
        declare function read(): string | null;
        const outer = read();
        if (outer === null) {
            throw new Error();
        }
        namespace Inner {
            const local = read();
            if (local !== null) {
                /*local*/local;
            }
            /*outer*/outer;
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    for (marker, expression, expected) in [
        ("local", "local", &[String][..]),
        ("outer", "outer", &[String, Null]),
    ] {
        let ty = normalized_type_at(&db, module, SOURCE, marker, expression);
        assert_variants(&db, ty, expected, marker);
    }
}

#[test]
fn promise_classification_uses_narrowed_identifiers_without_whole_module_inference() {
    use TypeInferenceClassification::{Match, NoMatch};
    const SOURCE: &str = r#"
        function nullable(value: Promise<void> | null) {
            if (value === null) {
                /*null*/value;
            } else {
                /*promise*/value;
            }
        }
        function primitive(value: Promise<void> | string) {
            if (typeof value === "string") {
                /*string*/value;
            } else {
                /*otherPromise*/value;
            }
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    for (marker, expected) in [
        ("null", NoMatch),
        ("promise", Match),
        ("string", NoMatch),
        ("otherPromise", Match),
    ] {
        let expression = marked_range(SOURCE, marker, "value");
        let input = ExpressionTypeInput::new(&db, module, expression);
        for cold in [true, false] {
            db.clear_salsa_events();
            assert_eq!(
                execute_type_inference_request(
                    &db,
                    TypeInferenceCaller::new("test", "narrowedPromise"),
                    PromiseClassificationRequest::new(module, expression),
                ),
                expected,
                "{marker}"
            );
            let events = db.take_salsa_events();
            if cold {
                assert_function_query_was_run(&db, infer_expression_is_promise, input, &events);
            } else {
                assert_function_query_was_not_run(&db, infer_expression_is_promise, input, &events);
            }
            assert_function_query_was_not_run(&db, infer_module_types, module, &events);
        }
    }
}

#[test]
fn narrowing_requests_reuse_warm_and_unrelated_inputs_and_invalidate_changed_guards() {
    use InferredTypeData::{Number, String};
    const SOURCE: &str = r#"
        function inspect(value: string | number) {
            if (typeof value === "string") {
                /*read*/value;
            }
        }
    "#;
    let changed_source = SOURCE.replace("===", "!==");
    let expression = marked_range(SOURCE, "read", "value");
    assert_eq!(expression, marked_range(&changed_source, "read", "value"));
    let fs = MemoryFileSystem::default();
    fs.insert("/src/index.ts".into(), SOURCE);
    fs.insert("/src/unrelated.ts".into(), "export const unused = 1;");
    let mut db = build_js_test_module_db(&fs, &["/src/index.ts", "/src/unrelated.ts"], true);
    let module = db.module_for_path(Utf8Path::new("/src/index.ts")).unwrap();
    let unrelated = db
        .module_for_path(Utf8Path::new("/src/unrelated.ts"))
        .unwrap();

    for cold in [true, false] {
        db.clear_salsa_events();
        let ty = normalized_type_at(&db, module, SOURCE, "read", "value");
        assert_variants(&db, ty, &[String], "read");
        let events = db.take_salsa_events();
        let input = ExpressionTypeInput::new(&db, module, expression);
        if cold {
            assert_function_query_was_run(&db, infer_expression_type, input, &events);
        } else {
            assert_function_query_was_not_run(&db, infer_expression_type, input, &events);
        }
        assert_eq!(
            function_query_will_execute_count_by_name(&db, "infer_flow_subject_type", &events),
            usize::from(cold)
        );
        assert_function_query_was_not_run(&db, infer_module_types, module, &events);
    }

    fs.insert("/src/unrelated.ts".into(), "export const unused = false;");
    let kind = resolve_js_module_kind_for_test(&fs, "/src/unrelated.ts", true);
    salsa::Setter::to(unrelated.set_kind(&mut db), kind);
    db.clear_salsa_events();
    let ty = normalized_type_at(&db, module, SOURCE, "read", "value");
    assert_variants(&db, ty, &[String], "unrelated edit");
    let events = db.take_salsa_events();
    let input = ExpressionTypeInput::new(&db, module, expression);
    assert_function_query_was_not_run(&db, infer_expression_type, input, &events);
    assert_no_flow_queries(&db, &events);
    for module in [module, unrelated] {
        assert_function_query_was_not_run(&db, infer_module_types, module, &events);
    }

    fs.insert("/src/index.ts".into(), changed_source.as_str());
    let kind = resolve_js_module_kind_for_test(&fs, "/src/index.ts", true);
    salsa::Setter::to(module.set_kind(&mut db), kind);
    db.clear_salsa_events();
    let ty = normalized_type_at(&db, module, &changed_source, "read", "value");
    assert_variants(&db, ty, &[Number], "changed guard");
    let events = db.take_salsa_events();
    let input = ExpressionTypeInput::new(&db, module, expression);
    assert_function_query_was_run(&db, infer_expression_type, input, &events);
    assert_eq!(
        function_query_will_execute_count_by_name(&db, "infer_flow_subject_type", &events),
        1
    );
    for module in [module, unrelated] {
        assert_function_query_was_not_run(&db, infer_module_types, module, &events);
    }
}

#[test]
fn imported_type_edits_rerun_only_the_reads_whose_type_changes() {
    use InferredTypeData::{Null, Number, String};
    const SOURCE: &str = r#"
        import type { Imported } from "./imported.ts";
        function inspect(value: Imported | null) {
            if (value === null) {
                /*null*/value;
            } else {
                /*imported*/value;
            }
        }
    "#;
    let fs = MemoryFileSystem::default();
    fs.insert("/src/index.ts".into(), SOURCE);
    fs.insert("/src/imported.ts".into(), "export type Imported = string;");
    let mut db = build_js_test_module_db(&fs, &["/src/index.ts", "/src/imported.ts"], true);
    let module = db.module_for_path(Utf8Path::new("/src/index.ts")).unwrap();
    let imported = db
        .module_for_path(Utf8Path::new("/src/imported.ts"))
        .unwrap();
    let null_read = marked_range(SOURCE, "null", "value");
    let imported_read = marked_range(SOURCE, "imported", "value");
    fn type_at(db: &TestModuleDb, module: ModuleInfo, range: TextRange) -> InferredTypeData<'_> {
        infer_expression_type(db, ExpressionTypeInput::new(db, module, range)).unwrap()
    }
    assert_eq!(type_at(&db, module, null_read), Null);
    assert_eq!(type_at(&db, module, imported_read), String);

    // Only the imported module changes, so the reading module keeps its flow
    // and only reads whose refined type changes recompute.
    fs.insert("/src/imported.ts".into(), "export type Imported = number;");
    let kind = resolve_js_module_kind_for_test(&fs, "/src/imported.ts", true);
    salsa::Setter::to(imported.set_kind(&mut db), kind);
    db.clear_salsa_events();
    assert_eq!(type_at(&db, module, null_read), Null);
    assert_eq!(type_at(&db, module, imported_read), Number);
    let events = db.take_salsa_events();
    assert_eq!(
        function_query_will_execute_count_by_name(&db, "infer_flow_subject_states", &events),
        1,
        "the shared solve must recompute after the baseline changes"
    );
    let input = ExpressionTypeInput::new(&db, module, null_read);
    assert_function_query_was_not_run(&db, infer_expression_type, input, &events);
    let input = ExpressionTypeInput::new(&db, module, imported_read);
    assert_function_query_was_run(&db, infer_expression_type, input, &events);
}

#[test]
fn flow_candidates_include_nested_expression_and_loop_conditions() {
    use InferredTypeData::{Null, Number, String};
    for (body, expected) in [
        (
            r#"return true && (value !== null && (typeof value === "string" && /*read*/value));"#,
            String,
        ),
        (
            r#"return true ? (typeof value === "number" ? /*read*/value : null) : null;"#,
            Number,
        ),
        (
            r#"while (value !== null && typeof value === "string") { /*read*/value; }"#,
            String,
        ),
        (
            r#"for (; value !== null && typeof value === "string";) { /*read*/value; }"#,
            String,
        ),
        ("do {} while (value !== null); /*read*/value;", Null),
    ] {
        let source = format!("function inspect(value: string | number | null) {{ {body} }}");
        let (db, module) = narrowing_db(&source);
        db.clear_salsa_events();
        assert_eq!(
            normalized_type_at(&db, module, &source, "read", "value"),
            expected,
            "{body}"
        );
        let events = db.take_salsa_events();
        assert_function_query_was_not_run(&db, infer_module_types, module, &events);
    }
}

#[test]
fn adding_and_removing_conditions_invalidates_flow_candidates_with_equal_semantics() {
    use InferredTypeData::{Null, String};
    const SOURCE: &str =
        "function inspect(value: string | null) {    (value !== null);{ /*read*/value; } }";
    let guarded_source = SOURCE.replace("   (value !== null);", "if (value !== null) ");
    let expression = marked_range(SOURCE, "read", "value");
    assert_eq!(expression, marked_range(&guarded_source, "read", "value"));
    let fs = MemoryFileSystem::default();
    fs.insert("/src/index.ts".into(), SOURCE);
    let mut db = build_js_test_module_db(&fs, &["/src/index.ts"], true);
    let module = db.module_for_path(Utf8Path::new("/src/index.ts")).unwrap();
    let ModuleInfoKind::Js(info) = module.kind(&db) else {
        panic!("module must contain JavaScript information");
    };
    let semantic_model = info.semantic_model.clone();

    for (source, guarded) in [
        (SOURCE, false),
        (guarded_source.as_str(), true),
        (SOURCE, false),
    ] {
        fs.insert("/src/index.ts".into(), source);
        let kind = resolve_js_module_kind_for_test(&fs, "/src/index.ts", true);
        let ModuleInfoKind::Js(info) = &kind else {
            panic!("module must contain JavaScript information");
        };
        assert_eq!(info.semantic_model, semantic_model);
        salsa::Setter::to(module.set_kind(&mut db), kind);
        db.clear_salsa_events();
        let ty = normalized_type_at(&db, module, source, "read", "value");
        let expected = if guarded {
            &[String][..]
        } else {
            &[String, Null]
        };
        assert_variants(&db, ty, expected, source);
        let events = db.take_salsa_events();
        // Collected flow belongs to the module input, so editing a condition
        // replaces it even when declarations and references stay equal.
        if guarded {
            assert_eq!(
                function_query_will_execute_count_by_name(&db, "infer_flow_subject_type", &events),
                1
            );
        } else {
            assert_no_flow_queries(&db, &events);
        }
        let input = ExpressionTypeInput::new(&db, module, expression);
        assert_function_query_was_run(&db, infer_expression_type, input, &events);
        assert_function_query_was_not_run(&db, infer_module_types, module, &events);
    }
}

// TypeScript 7.0.2 (`tsc --strict`) gives every read below the expected type,
// except where a comment gives TypeScript's type. A primitive has the members
// of its wrapper, such as `String`, and `readonly T[]` and `readonly` tuples
// have the members of `ReadonlyArray`, with or without narrowing.
#[test]
fn primitive_and_readonly_array_members_resolve() {
    const SOURCE: &str = r#"
        function f(s: string, os: string | undefined, n: number, b: boolean, lit: "ab" | "c", t: readonly [string | null, number], ra: readonly string[], ro: ReadonlyArray<number>) {
            /*length*/s.length;
            /*literalLength*/"abc".length;
            /*literalUnionLength*/lit.length;
            /*optionalLength*/os?.length;
            /*method*/s.toUpperCase();
            /*number*/n.toFixed();
            /*boolean*/b.valueOf();
            /*tupleElement*/t[0];
            /*tupleSecond*/t[1];
            /*tupleLength*/t.length;
            /*arrayElement*/ra[0];
            /*arrayLength*/ra.length;
            /*readonlyArrayElement*/ro[0];
            /*push*/ra.push;
        }
        function narrowTuple(t: readonly [string | null]) { if (t[0] !== null) /*narrowedTuple*/t[0]; }
        function narrowString(x: string | null) { if (x) /*narrowedString*/x.length; }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    let mismatches: Vec<_> = [
        ("length", "s.length", &["number"][..]),
        ("literalLength", r#""abc".length"#, &["number"]),
        ("literalUnionLength", "lit.length", &["number"]),
        ("optionalLength", "os?.length", &["number", "undefined"]),
        ("method", "s.toUpperCase()", &["string"]),
        ("number", "n.toFixed()", &["string"]),
        ("boolean", "b.valueOf()", &["boolean"]),
        ("tupleElement", "t[0]", &["null", "string"]),
        ("tupleSecond", "t[1]", &["number"]),
        // `2`. Biome types the `length` of every tuple as `number`, because a
        // tuple has the members of `Array`, or of `ReadonlyArray` when it is
        // `readonly`.
        ("tupleLength", "t.length", &["number"]),
        // `string`. Biome adds `undefined` to an element of every array,
        // `readonly` or not, because the index may be out of bounds.
        ("arrayElement", "ra[0]", &["string", "undefined"]),
        ("arrayLength", "ra.length", &["number"]),
        // `number`, as for `arrayElement`.
        ("readonlyArrayElement", "ro[0]", &["number", "undefined"]),
        // `any`, because `ReadonlyArray` has no `push` (TS2339).
        ("push", "ra.push", &["unknown"]),
        ("narrowedTuple", "t[0]", &["string"]),
        ("narrowedString", "x.length", &["number"]),
    ]
    .into_iter()
    .filter_map(|(marker, expression, expected)| {
        let ty = normalized_type_at(&db, module, SOURCE, marker, expression);
        let actual = variant_texts(&db, ty);
        (actual != expected).then(|| format!("{marker}: expected {expected:?}, got {actual:?}"))
    })
    .collect();
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

// An element read from the rest element of a tuple, `readonly` or not, has the
// element type of the rest element's array. TypeScript gives `number` for
// `t[1]` and `m[1]`, and `string | number` for `t[i]`: Biome adds `undefined`
// to an element that the tuple may not have, as for an array.
#[test]
fn rest_elements_of_tuples_hold_their_array_element_type() {
    const SOURCE: &str = r#"
        function f(t: readonly [string, ...number[]], m: [string, ...number[]], i: number) {
            /*first*/t[0];
            /*readonlyRest*/t[1];
            /*mutableRest*/m[1];
            /*anyIndex*/t[i];
        }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    let mismatches: Vec<_> = [
        ("first", "t[0]", &["string"][..]),
        ("readonlyRest", "t[1]", &["number", "undefined"]),
        ("mutableRest", "m[1]", &["number", "undefined"]),
        ("anyIndex", "t[i]", &["number", "string", "undefined"]),
    ]
    .into_iter()
    .filter_map(|(marker, expression, expected)| {
        let ty = normalized_type_at(&db, module, SOURCE, marker, expression);
        let actual = variant_texts(&db, ty);
        (actual != expected).then(|| format!("{marker}: expected {expected:?}, got {actual:?}"))
    })
    .collect();
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

// TypeScript 7.0.2 (`tsc --strict`) gives every read below the expected type.
// A variable that `catch` declares has its annotation, or `unknown` without
// one, wherever the `catch` clause is, and narrows as a value of type
// `unknown` does. A variable that a destructuring pattern of the clause
// declares is `any`. Biome doesn't model the control flow inside a `try`
// statement, so a test in an `if` statement inside `catch` narrows nothing,
// and these reads narrow only within one expression.
#[test]
fn catch_variables_have_the_unknown_keyword_type() {
    use InferredTypeData::{AnyKeyword, UnknownKeyword};
    const SOURCE: &str = r#"
        declare function g(): void;
        function plain() { try { g(); } catch (e) { /*plain*/e; } }
        function annotatedAny() { try { g(); } catch (e: any) { /*annotatedAny*/e; } }
        function annotatedUnknown() { try { g(); } catch (e: unknown) { /*annotatedUnknown*/e; } }
        function shadow(x: string | null) { try { g(); } catch (x) { /*shadow*/x; } }
        function objectPattern() { try { g(); } catch ({ message }) { /*objectPattern*/message; } }
        function arrayPattern() { try { g(); } catch ([first]) { /*arrayPattern*/first; } }
        function anyPattern() { try { g(); } catch ({ message }: any) { /*anyPattern*/message; } }
        function unknownPattern() { try { g(); } catch ({ message }: unknown) { /*unknownPattern*/message; } }
        function nestedPattern() { try { g(); } catch ({ a: { b } }) { /*nestedPattern*/b; } }
        function defaultPattern() { try { g(); } catch ({ a = 1 }) { /*defaultPattern*/a; } }
        const arrow = () => { try { g(); } catch (e) { /*arrow*/e; } };
        class C { m() { try { g(); } catch (e) { /*method*/e; } } }
        function logical() { try { g(); } catch (e) { e instanceof Error && /*logical*/e; } }
        function conditional() { try { g(); } catch (e) { typeof e === "string" ? /*conditional*/e : 0; } }
    "#;
    let (db, module) = narrowing_db(SOURCE);
    for (marker, expression, expected) in [
        ("plain", "e", UnknownKeyword),
        ("annotatedAny", "e", AnyKeyword),
        ("annotatedUnknown", "e", UnknownKeyword),
        ("shadow", "x", UnknownKeyword),
        // TypeScript reports error TS2339, because `unknown` has no property
        // `message`.
        ("objectPattern", "message", AnyKeyword),
        // TypeScript reports error TS2488, because `unknown` is not iterable.
        ("arrayPattern", "first", AnyKeyword),
        ("anyPattern", "message", AnyKeyword),
        ("unknownPattern", "message", AnyKeyword),
        ("nestedPattern", "b", AnyKeyword),
        ("defaultPattern", "a", AnyKeyword),
        ("arrow", "e", UnknownKeyword),
        ("method", "e", UnknownKeyword),
        ("conditional", "e", InferredTypeData::String),
    ] {
        assert_eq!(
            normalized_type_at(&db, module, SOURCE, marker, expression),
            expected,
            "{marker}"
        );
    }
    let logical = normalized_type_at(&db, module, SOURCE, "logical", "e");
    assert_eq!(variant_texts(&db, logical), ["instanceof Error"]);
}

/// Asserts the type of each `(marker, expression, expected)` read in `source`
/// by its members, as [`variant_texts`] formats them.
fn assert_texts(source: &str, reads: &[(&str, &str, &[&str])]) {
    let (db, module) = narrowing_db(source);
    let mismatches: Vec<_> = reads
        .iter()
        .filter_map(|(marker, expression, expected)| {
            let ty = normalized_type_at(&db, module, source, marker, expression);
            let actual = variant_texts(&db, ty);
            (actual != *expected)
                .then(|| format!("{marker}: expected {expected:?}, got {actual:?}"))
        })
        .collect();
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

// TypeScript 7.0.2 (`tsc --strict`) gives `string | null | undefined` at
// `coalesceTrue` and `null | undefined` at `coalesceFalse`. `x ?? y` is falsy
// when `x` is `""`, which isn't nullish, so Biome narrows neither operand.
#[test]
fn nullish_coalescing_conditions_narrow_neither_operand() {
    assert_texts(
        r#"
        function f(x: string | null | undefined, y: boolean) {
            if (x ?? y) { /*coalesceTrue*/x; } else { /*coalesceFalse*/x; }
        }
        "#,
        &[
            ("coalesceTrue", "x", &["null", "string", "undefined"]),
            // TypeScript: `null | undefined`.
            ("coalesceFalse", "x", &["null", "string", "undefined"]),
        ],
    );
}

// TypeScript 7.0.2 (`tsc --strict`) gives `string` at every read below. A
// variable that a destructuring default can supply keeps its declared type,
// which ignores the default.
#[test]
fn variables_that_a_destructuring_default_can_supply_keep_their_declared_type() {
    assert_texts(
        r#"
        function f(o: { a?: string | number }) { const { a = 0 } = o; if (typeof a === "string") /*typeOf*/a; }
        function g(o: { a?: string | null }) { const { a = null } = o; if (a !== null) /*notNull*/a; }
        "#,
        &[
            // TypeScript: `string`.
            ("typeOf", "a", &["number", "string"]),
            // TypeScript: `string`.
            ("notNull", "a", &["null", "string"]),
        ],
    );
}

// TypeScript 7.0.2 (`tsc --strict`) gives `string` at `typeOf` and `truthy`,
// and `void` at `typeOfElse`. A function whose return type is `void` can
// return any value, so Biome reads a narrowed `void` member as Unknown.
#[test]
fn void_members_make_narrowed_reads_unknown() {
    assert_texts(
        r#"
        function f(x: string | void) { if (typeof x === "string") /*typeOf*/x; else /*typeOfElse*/x; }
        function g(x: string | void) { if (x) /*truthy*/x; }
        "#,
        &[
            // TypeScript: `string`.
            ("typeOf", "x", &["unknown"]),
            // TypeScript: `void`.
            ("typeOfElse", "x", &["unknown"]),
            // TypeScript: `string`.
            ("truthy", "x", &["unknown"]),
        ],
    );
}

// TypeScript 7.0.2 (`tsc --strict`) gives `1` at `impossible`, where the test
// leaves `x` no value in the second branch. Biome reads `x` there as Unknown,
// which makes the whole expression Unknown.
#[test]
fn conditional_expressions_with_an_impossible_branch_are_unknown() {
    assert_texts(
        r#"
        function f(x: string) { const r = /*impossible*/x !== null ? 1 : x; }
        "#,
        &[
            // TypeScript: `1`.
            ("impossible", "x !== null ? 1 : x", &["unknown"]),
        ],
    );
}
