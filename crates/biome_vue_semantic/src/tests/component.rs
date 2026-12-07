use super::js_model;
use crate::{
    Access, ComponentKind, DefaultSource, DefaultSources, EmitForm, JsNodeId, Namespace,
    OpenReason, PropForm, PropType, RefSite, Resolution, Tri, component_model,
};
use biome_js_parser::JsParserOptions;
use biome_js_semantic::{SemanticModelOptions, semantic_model};
use biome_js_syntax::JsSyntaxKind;
use biome_languages::JsFileSource;

fn setup_ts() -> JsFileSource {
    JsFileSource::ts().with_embedding_kind(*JsFileSource::vue_setup().as_embedding_kind())
}

#[test]
fn plain_file_without_vue_has_no_components() {
    let model = js_model(
        "export default { props: ['a'] }; defineComponent({});",
        JsFileSource::js_module(),
    );
    assert_eq!(model.components().count(), 0);
}

#[test]
fn define_component_in_js_file() {
    let model = js_model(
        r#"import { defineComponent } from "vue";
export const A = defineComponent({
  name: "MyButton",
  inheritAttrs: false,
  props: { label: String, size: { type: [Number, String], required: true, default: 1 } },
  emits: ["click"],
  data() { return { count: 0, user: { name: "" } }; },
  computed: { double() { return this.count * 2; }, full: { get() {}, set(v) {} } },
  methods: { reset(a, ...rest) {} },
  mounted() {},
});"#,
        JsFileSource::js_module(),
    );
    insta::assert_snapshot!(model.to_string());
}

#[test]
fn create_app_and_vue_global() {
    let model = js_model(
        "Vue.createApp({ props: ['a', 'b'], methods: { go() {} } });",
        JsFileSource::js_module(),
    );
    let component = model.components().next().expect("a component");
    assert_eq!(component.kind(), ComponentKind::CreateApp);
    let props: Vec<_> = component
        .props()
        .map(|prop| prop.name().to_string())
        .collect();
    assert_eq!(props, ["a", "b"]);
    assert_eq!(
        component.props().next().unwrap().form(),
        Some(PropForm::ArrayString)
    );
}

#[test]
fn options_export_only_in_vue_files() {
    let code = "export default { props: { a: Boolean } }";
    assert_eq!(js_model(code, JsFileSource::vue()).components().count(), 1);
    assert_eq!(
        js_model(code, JsFileSource::js_module())
            .components()
            .count(),
        0
    );
}

#[test]
fn definitions_written_in_place() {
    fn in_place(code: &str, source: JsFileSource) -> Vec<bool> {
        js_model(code, source)
            .components()
            .map(|component| component.is_defined_in_place())
            .collect()
    }
    let vue_import = r#"import { createApp, defineComponent } from "vue";"#;
    let js = |calls: &str| format!("{vue_import} {calls}");

    assert_eq!(
        in_place(
            &js("createApp({}); createApp(App); createApp(App, { msg: 'hi' });"),
            JsFileSource::js_module()
        ),
        [true, false, false]
    );
    assert_eq!(
        in_place(
            &js(
                "defineComponent({}); defineComponent(() => () => null); defineComponent(setup, {}); defineComponent(() => () => null, options); defineComponent(Foo);"
            ),
            JsFileSource::js_module()
        ),
        [true, true, true, true, false]
    );
    assert_eq!(in_place("export default {}", JsFileSource::vue()), [true]);
    assert_eq!(
        in_place("export default options", JsFileSource::vue()),
        [false]
    );
    assert_eq!(in_place("const count = 0;", setup_ts()), [true]);
}

#[test]
fn default_export_of_the_plain_block() {
    let model = js_model(
        r#"import { defineComponent } from "vue";
const Helper = defineComponent({});
export default defineComponent({ components: { Helper } });"#,
        JsFileSource::vue(),
    );
    let defaults: Vec<_> = model
        .components()
        .map(|component| component.is_default_export())
        .collect();
    assert_eq!(defaults, [false, true]);

    let model = js_model("export default { name: 'A' }", JsFileSource::vue());
    assert!(
        model
            .components()
            .next()
            .expect("a component")
            .is_default_export()
    );
}

#[test]
fn every_prop_form_has_the_same_shape() {
    let options = js_model(
        "export default { props: { enabled: { type: Boolean, default: true } } }",
        JsFileSource::vue(),
    );
    let with_defaults = js_model(
        "withDefaults(defineProps<{ enabled?: boolean }>(), { enabled: true })",
        setup_ts(),
    );
    let destructured = js_model(
        "const { enabled = true } = defineProps<{ enabled?: boolean }>()",
        setup_ts(),
    );
    let expected = [
        DefaultSource::Inline,
        DefaultSource::WithDefaults,
        DefaultSource::Destructure,
    ];
    for (model, source) in [options, with_defaults, destructured].iter().zip(expected) {
        let component = model.components().next().expect("a component");
        let prop = component.props().next().expect("a prop");
        assert_eq!(prop.name(), "enabled");
        assert!(prop.types() == PropType::Boolean);
        let defaults: Vec<_> = prop.defaults().collect();
        assert_eq!(defaults.len(), 1);
        assert_eq!(defaults[0].source(), source);
    }
}

#[test]
fn external_default_sources_follow_the_define_props_call() {
    for (code, expected) in [
        ("defineProps<{ a?: string }>()", DefaultSources::empty()),
        (
            "const props = defineProps<{ a?: string }>()",
            DefaultSources::empty(),
        ),
        (
            "withDefaults(defineProps<{ a?: string }>(), {})",
            DefaultSource::WithDefaults.into(),
        ),
        (
            "const { a } = defineProps<{ a?: string }>()",
            DefaultSource::Destructure.into(),
        ),
        (
            "const { a } = withDefaults(defineProps<{ a?: string }>(), {})",
            DefaultSource::WithDefaults | DefaultSource::Destructure,
        ),
    ] {
        let model = js_model(code, setup_ts());
        let component = model.components().next().expect("a component");
        let prop = component.props().next().expect("a prop");
        assert_eq!(prop.external_default_sources(), expected, "`{code}`");
    }

    let model = js_model(
        "export default { props: { a: { type: String } } }",
        JsFileSource::vue(),
    );
    let component = model.components().next().expect("a component");
    let prop = component.props().next().expect("a prop");
    assert!(prop.external_default_sources().is_empty());
}

#[test]
fn unreadable_with_defaults_leaves_the_defaults_incomplete() {
    for (code, complete) in [
        (
            "withDefaults(defineProps<{ a?: string }>(), { a: '' })",
            true,
        ),
        (
            "withDefaults(defineProps<{ a?: string }>(), { a: '' } as const)",
            true,
        ),
        ("withDefaults(defineProps<{ a?: string }>())", true),
        ("const { a = '' } = defineProps<{ a?: string }>()", true),
        (
            "withDefaults(defineProps<{ a?: string }>(), defaults)",
            false,
        ),
        (
            "withDefaults(defineProps<{ a?: string }>(), makeDefaults())",
            false,
        ),
        (
            "withDefaults(defineProps<{ a?: string }>(), { ...defaults })",
            false,
        ),
        (
            "withDefaults(defineProps<{ a?: string }>(), { [key]: '' })",
            false,
        ),
    ] {
        let model = js_model(code, setup_ts());
        let component = model.components().next().expect("a component");
        let prop = component.props().next().expect("a prop");
        assert_eq!(prop.has_complete_defaults(), complete, "`{code}`");
    }
}

#[test]
fn unreadable_prop_options_leave_the_defaults_incomplete() {
    for (code, complete) in [
        ("export default { props: { a: { type: String } } }", true),
        ("export default { props: { a: { ...shared } } }", false),
        ("export default { props: { a: { [key]: 1 } } }", false),
    ] {
        let model = js_model(code, JsFileSource::vue());
        let component = model.components().next().expect("a component");
        let prop = component.props().next().expect("a prop");
        assert_eq!(prop.has_complete_defaults(), complete, "`{code}`");
    }
}

#[test]
fn define_model_declares_a_prop() {
    let runtime = js_model(
        r#"defineModel("count", { type: Number, default: 0 })"#,
        setup_ts(),
    );
    let component = runtime.components().next().expect("a component");
    let model = component.models().next().expect("a model");
    assert_eq!(model.name(), "count");
    assert!(model.types() == PropType::Number);
    assert_eq!(model.form(), Some(PropForm::Options));
    let defaults: Vec<_> = model.defaults().collect();
    assert_eq!(defaults.len(), 1);
    assert_eq!(defaults[0].source(), DefaultSource::Inline);

    let typed = js_model(r#"defineModel<string>({ default: "" })"#, setup_ts());
    let component = typed.components().next().expect("a component");
    let model = component.models().next().expect("a model");
    assert_eq!(model.name(), "modelValue");
    assert!(model.types() == PropType::String);
    assert_eq!(model.form(), Some(PropForm::TypeMember));
    assert_eq!(model.defaults().count(), 1);

    let both = js_model(r#"defineModel<string>({ type: Number })"#, setup_ts());
    let component = both.components().next().expect("a component");
    let model = component.models().next().expect("a model");
    assert!(model.types() == PropType::Number);
    assert_eq!(model.form(), Some(PropForm::Options));
}

#[test]
fn callable_type_literal_is_a_function() {
    let model = js_model(
        "defineProps<{ call?: { (): void }; make?: { new (): object }; both?: { (): void; size: number } }>()",
        setup_ts(),
    );
    let component = model.components().next().expect("a component");
    let types: Vec<_> = component.props().map(|prop| prop.types()).collect();
    assert!(types[0] == PropType::Function);
    assert!(types[1] == PropType::Function);
    assert!(types[2] == PropType::Function | PropType::Object);
}

#[test]
fn script_setup_macros() {
    let model = js_model(
        r#"import { ref, computed, onMounted, watch } from "vue";
interface Props { title: string; items?: string[] }
const props = withDefaults(defineProps<Props>(), { items: () => [] });
const emit = defineEmits<{ change: [id: number]; (e: "close" | "open"): void }>();
const model = defineModel<string>("value");
defineSlots<{ default(props: {}): any; header: any }>();
defineOptions({ name: "MyList", inheritAttrs: false });
const count = ref(0);
const double = computed(() => count.value * 2);
onMounted(() => {});
watch(count, () => {});
"#,
        setup_ts(),
    );
    insta::assert_snapshot!(model.to_string());
}

#[test]
fn mixins_option_range() {
    let source = "export default { name: 'A', mixins: [m] }";
    let model = js_model(source, JsFileSource::vue());
    let component = model.components().next().unwrap();
    let range = component.mixins_range().unwrap();
    assert_eq!(&source[range], "mixins: [m]");

    let model = js_model("export default { extends: m }", JsFileSource::vue());
    let component = model.components().next().unwrap();
    assert_eq!(component.mixins_range(), None);
}

#[test]
fn unreadable_declarations_open_the_namespace() {
    let spread = js_model(
        "export default { props: { ...shared, a: String }, mixins: [m] }",
        JsFileSource::vue(),
    );
    let component = spread.components().next().unwrap();
    assert!(
        component
            .open_reasons(Namespace::Binding)
            .contains(OpenReason::Spread)
    );
    assert!(
        component
            .open_reasons(Namespace::Emit)
            .contains(OpenReason::Extends)
    );

    let imported_type = js_model(
        r#"import type { Props } from "./props"; defineProps<Props>()"#,
        setup_ts(),
    );
    let component = imported_type.components().next().unwrap();
    assert!(
        component
            .open_reasons(Namespace::Binding)
            .contains(OpenReason::UnresolvedType)
    );
    assert!(component.is_complete(Namespace::Emit));
}

#[test]
fn setup_function_return_members() {
    let model = js_model(
        r#"import { defineComponent, onMounted } from "vue";
defineComponent({
  props: ["a"],
  setup(props, { emit }) {
    onMounted(() => {});
    const count = 1;
    return { count, reset() {}, label: "x" };
  },
});"#,
        JsFileSource::js_module(),
    );
    let component = model.components().next().unwrap();
    let names: Vec<_> = component
        .setup_bindings()
        .map(|symbol| symbol.name().to_string())
        .collect();
    assert_eq!(names, ["count", "reset", "label"]);
    assert_eq!(component.hooks().count(), 1);
    assert_eq!(component.props().next().unwrap().required(), Tri::No);
}

#[test]
fn vue_2_lifecycle_option_names() {
    let model = js_model(
        r#"import { defineComponent } from "vue";
defineComponent({
  beforeDestroy() {},
  destroyed: () => {},
});"#,
        JsFileSource::js_module(),
    );
    let component = model.components().next().unwrap();
    let names: Vec<_> = component
        .hooks()
        .map(|symbol| symbol.name().to_string())
        .collect();
    assert_eq!(names, ["beforeDestroy", "destroyed"]);
}

#[test]
fn script_mode_file_with_vue_global() {
    let model = js_model(
        "Vue.createApp({ props: ['key'] });",
        JsFileSource::js_script(),
    );
    let component = model.components().next().expect("a component");
    assert_eq!(component.props().next().unwrap().name(), "key");
}

#[test]
fn component_call_inside_script_setup() {
    let model = js_model(
        r#"import { defineComponent } from "vue";
defineProps(["outer"]);
const Child = defineComponent({ props: ["inner"] });"#,
        JsFileSource::vue_setup(),
    );
    let kinds: Vec<_> = model
        .components()
        .map(|component| {
            (
                component.kind(),
                component
                    .props()
                    .map(|prop| prop.name().to_string())
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    assert_eq!(
        kinds,
        [
            (ComponentKind::Setup, vec!["outer".to_string()]),
            (ComponentKind::DefineComponent, vec!["inner".to_string()]),
        ]
    );
}

#[test]
fn non_literal_declarations_open_the_namespace() {
    for code in [
        "export default { props: shared }",
        "export default { data() { return state } }",
        "export default { data }",
        "export default { computed: { [key]() {} } }",
        "export default { methods: { [key]() {} } }",
        "export default { setup() { return toRefs(state) } }",
        "export default { setup: sharedSetup }",
        "export default { setup }",
    ] {
        let model = js_model(code, JsFileSource::vue());
        let component = model.components().next().expect("a component");
        assert!(
            component
                .open_reasons(Namespace::Binding)
                .contains(OpenReason::NonLiteral),
            "`{code}` should leave the bindings open"
        );
    }
    let closed = js_model(
        "export default { props: { title: String }, data() { return { a: 1 } }, setup() { return { b: 2 } } }",
        JsFileSource::vue(),
    );
    assert!(
        closed
            .components()
            .next()
            .unwrap()
            .is_complete(Namespace::Binding)
    );
}

#[test]
fn shorthand_prop_is_a_prop_of_unknown_type() {
    let model = js_model("export default { props: { size } }", JsFileSource::vue());
    let component = model.components().next().unwrap();
    let prop = component.props().next().expect("a prop");
    assert_eq!(prop.name(), "size");
    assert!(prop.types() == PropType::Unknown);
    assert!(component.is_complete(Namespace::Binding));
}

#[test]
fn inline_function_prop_names_no_type() {
    for code in [
        "export default { props: { title() {} } }",
        "export default { props: { title: () => {} } }",
    ] {
        let model = js_model(code, JsFileSource::vue());
        let component = model.components().next().unwrap();
        let prop = component.props().next().expect("a prop");
        assert_eq!(prop.name(), "title", "`{code}`");
        assert!(prop.types().is_empty(), "`{code}` should name no type");
        assert!(component.is_complete(Namespace::Binding), "`{code}`");
    }
}

#[test]
fn type_option_held_by_a_variable_is_unknown() {
    for code in [
        "export default { props: { title: { type } } }",
        "export default { props: { title: { type: function Title() {} } } }",
    ] {
        let model = js_model(code, JsFileSource::vue());
        let component = model.components().next().unwrap();
        let prop = component.props().next().expect("a prop");
        assert!(prop.types() == PropType::Unknown, "`{code}`");
    }
}

#[test]
fn define_model_options_describe_its_prop() {
    let model = js_model(
        r#"const a = defineModel();
const b = defineModel("b", { type: Boolean, required: true });
const c = defineModel<string>("c");
const d = defineModel(Number);"#,
        setup_ts(),
    );
    let component = model.components().next().unwrap();
    let models: Vec<_> = component.models().collect();
    assert_eq!(models[0].name(), "modelValue");
    assert_eq!(models[0].form(), None);
    assert!(models[0].types().is_empty());
    assert_eq!(models[1].name(), "b");
    assert_eq!(models[1].form(), Some(PropForm::Options));
    assert!(models[1].types() == PropType::Boolean);
    assert_eq!(models[1].required(), Tri::Yes);
    assert_eq!(models[2].form(), Some(PropForm::TypeMember));
    assert!(models[2].types() == PropType::String);
    assert_eq!(models[3].form(), Some(PropForm::Constructor));
    assert!(models[3].types() == PropType::Number);
}

#[test]
fn runtime_type_range_covers_the_type_as_written() {
    let code = "defineProps({ a: Object as PropType<A>, b: { type: (Array), default: null }, c: { default: 1 }, d: String })";
    let model = js_model(code, setup_ts());
    let component = model.components().next().unwrap();
    let types: Vec<_> = component
        .props()
        .map(|prop| prop.runtime_type_range().map(|range| &code[range]))
        .collect();
    assert_eq!(
        types,
        [
            Some("Object as PropType<A>"),
            Some("(Array)"),
            None,
            Some("String")
        ]
    );

    let model = js_model("defineProps<{ a: object }>()", setup_ts());
    let prop = model.components().next().unwrap().props().next().unwrap();
    assert_eq!(prop.runtime_type_range(), None);
}

#[test]
fn types_the_model_cannot_list_open_the_namespace() {
    for code in [
        "interface Base { a: string } interface Props extends Base { b: string } defineProps<Props>()",
        "defineProps<{ [key: string]: string }>()",
        "type A = B; type B = A; defineProps<A>()",
        "defineProps<A & B>()",
    ] {
        let model = js_model(code, setup_ts());
        let component = model.components().next().expect("a component");
        assert!(
            component
                .open_reasons(Namespace::Binding)
                .contains(OpenReason::UnresolvedType),
            "`{code}` should leave the bindings open"
        );
    }
}

#[test]
fn method_signature_in_props_type_is_a_function_prop() {
    let model = js_model("defineProps<{ onClose(): void }>()", setup_ts());
    let component = model.components().next().unwrap();
    let prop = component.props().next().expect("a prop");
    assert_eq!(prop.name(), "onClose");
    assert!(prop.types() == PropType::Function);
    assert!(component.is_complete(Namespace::Binding));
}

#[test]
fn slots_option_declares_the_members_of_its_slots_type() {
    let plain_ts = JsFileSource::ts().with_embedding_kind(*JsFileSource::vue().as_embedding_kind());
    let model = js_model(
        r#"import { defineComponent, SlotsType } from "vue";
type Slots = { default: { msg: string }; "item-row"(props: {}): any };
export default defineComponent({ slots: Object as SlotsType<Slots> });"#,
        plain_ts,
    );
    let component = model.components().next().expect("a component");
    let slots: Vec<_> = component
        .slots()
        .map(|slot| slot.name().to_string())
        .collect();
    assert_eq!(slots, ["default", "item-row"]);
    assert!(component.is_complete(Namespace::Slot));

    for code in [
        "export default { slots: Object }",
        "export default { slots: Object as SlotsType<Imported> }",
        "export default { slots: Object as Other<{ a: any }> }",
        "export default { slots: Object as SlotsType<{ [name: string]: any }> }",
        "export default { slots: Object as SlotsType<{ [SLOT_NAME]: any }> }",
    ] {
        let model = js_model(code, plain_ts);
        let component = model.components().next().expect("a component");
        assert!(
            component
                .open_reasons(Namespace::Slot)
                .contains(OpenReason::UnresolvedType),
            "`{code}` should leave the slots open"
        );
    }
}

/// Returns the name of each emit of each component, the number of its uses,
/// and whether those are all of its uses.
fn emit_uses(code: &str, source: JsFileSource) -> Vec<(String, usize, bool)> {
    js_model(code, source)
        .components()
        .flat_map(|component| {
            component
                .emits()
                .map(|emit| {
                    (
                        emit.name().to_string(),
                        emit.uses().count(),
                        emit.has_complete_uses(),
                    )
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

#[test]
fn emit_calls_are_uses_of_the_event() {
    let uses = emit_uses(
        r#"import { defineComponent } from "vue";
defineComponent({
  emits: ["a", "b", "c", "d"],
  setup(props, context) { context.emit("a"); },
  methods: { go() { this.$emit("b"); other.$emit("c"); } },
});
defineComponent({
  emits: ["a", "b"],
  setup(props, { emit: send }) { send?.("a"); },
});"#,
        JsFileSource::js_module(),
    );
    assert_eq!(
        uses,
        [
            ("a".into(), 1, true),
            ("b".into(), 1, true),
            ("c".into(), 0, true),
            ("d".into(), 0, true),
            ("a".into(), 1, true),
            ("b".into(), 0, true),
        ]
    );
}

#[test]
fn template_literals_without_substitutions_name_events() {
    let uses = emit_uses(
        r#"import { defineComponent } from "vue";
defineComponent({
  emits: [`a`, "b"],
  methods: { go() { this.$emit(`b`); this.$emit(``); } },
});"#,
        JsFileSource::js_module(),
    );
    assert_eq!(uses, [("a".into(), 0, true), ("b".into(), 1, true)]);

    for (emits, call) in [
        ("[`a${x}`]", "this.$emit('a')"),
        ("['a']", "this.$emit(`a${x}`)"),
        ("['a']", "this.$emit(tag`a`)"),
    ] {
        let code = format!(
            r#"import {{ defineComponent }} from "vue";
defineComponent({{ emits: {emits}, methods: {{ go() {{ {call}; }} }} }});"#
        );
        let model = js_model(&code, JsFileSource::js_module());
        let component = model.components().next().expect("a component");
        let is_open = !component.is_complete(Namespace::Emit)
            || component.emits().any(|emit| !emit.has_complete_uses());
        assert!(is_open, "{emits} {call}");
    }
}

#[test]
fn function_type_declares_events() {
    for code in [
        r#"defineEmits<(e: "a" | "b", value: number) => void>()"#,
        r#"defineEmits<((e: "a" | "b", value: number) => void)>()"#,
        r#"type Emits = (e: "a" | "b", value: number) => void;
defineEmits<Emits>()"#,
    ] {
        let model = js_model(code, setup_ts());
        let component = model.components().next().expect("a component");
        let emits: Vec<_> = component
            .emits()
            .map(|emit| (emit.name().to_string(), emit.payload_params(), emit.form()))
            .collect();
        assert_eq!(
            emits,
            [
                ("a".into(), Some(1), Some(EmitForm::FunctionType)),
                ("b".into(), Some(1), Some(EmitForm::FunctionType)),
            ],
            "{code}"
        );
        assert!(component.is_complete(Namespace::Emit), "{code}");
    }

    let model = js_model("defineEmits<(e: string) => void>()", setup_ts());
    let component = model.components().next().expect("a component");
    assert_eq!(component.emits().count(), 0);
    assert!(
        component
            .open_reasons(Namespace::Emit)
            .contains(OpenReason::UnresolvedType)
    );
}

#[test]
fn emit_function_used_without_a_call_opens_the_uses() {
    for setup in [
        "setup(props, { emit }) { return { notify: enabled ? emit : noop }; }",
        "setup(props, { emit }) { register(() => emit); }",
        "setup(props, { emit }) { register(emit); }",
        "setup(props, context) { register(() => context); }",
        "setup(props, context) { register(context.emit); }",
        "mounted() { register(() => this.$emit); }",
        "mounted() { const vm = this; vm.$emit('a'); }",
        "mounted() { this.$emit(name); }",
        "setup: sharedSetup",
    ] {
        let code = format!(
            r#"import {{ defineComponent }} from "vue";
defineComponent({{ emits: ["a"], {setup} }});"#
        );
        assert_eq!(
            emit_uses(&code, JsFileSource::js_module()),
            [("a".into(), 0, false)],
            "{setup}"
        );
    }
}

#[test]
fn template_option_opens_the_uses() {
    let uses = emit_uses(
        r#"import { defineComponent } from "vue";
defineComponent({ emits: ["a"], template: `<button @click="$emit('a')" />` });"#,
        JsFileSource::js_module(),
    );
    assert_eq!(uses, [("a".into(), 0, false)]);
}

#[test]
fn script_block_read_without_its_file_has_open_uses() {
    let uses = emit_uses(r#"defineEmits(["a"])"#, setup_ts());
    assert_eq!(uses, [("a".into(), 0, false)]);
    let uses = emit_uses(r#"export default { emits: ["a"] }"#, JsFileSource::vue());
    assert_eq!(uses, [("a".into(), 0, false)]);
}

#[test]
fn data_function_range_covers_each_function_form() {
    for (code, function) in [
        (
            "export default { data() { return {}; } }",
            "data() { return {}; }",
        ),
        (
            "export default { data: function () { return {}; } }",
            "function () { return {}; }",
        ),
        ("export default { data: (vm) => ({}) }", "(vm) => ({})"),
    ] {
        let model = js_model(code, JsFileSource::vue());
        let component = model.components().next().expect("a component");
        let range = component.data_function_range().expect("a data function");
        assert_eq!(&code[range], function);
    }
}

#[test]
fn data_function_range_is_absent_without_a_function() {
    for code in [
        "export default { data: { a: 1 } }",
        "export default { data: createData }",
        "export default { computed: {} }",
    ] {
        let model = js_model(code, JsFileSource::vue());
        let component = model.components().next().expect("a component");
        assert_eq!(component.data_function_range(), None, "{code}");
    }
}

#[test]
fn options_object_range_covers_the_object_literal() {
    for (code, source, object) in [
        (
            "export default ({ name: 'A' })",
            JsFileSource::vue(),
            "{ name: 'A' }",
        ),
        (
            r#"import { defineComponent } from "vue";
defineComponent((props) => {}, { props: ["a"] });"#,
            JsFileSource::js_module(),
            r#"{ props: ["a"] }"#,
        ),
        (
            r#"import { createApp } from "vue";
createApp({ data() {} }, rootProps);"#,
            JsFileSource::js_module(),
            "{ data() {} }",
        ),
    ] {
        let model = js_model(code, source);
        let component = model.components().next().expect("a component");
        let range = component.options_object_range().expect("an options object");
        assert_eq!(&code[range], object);
    }

    for (code, source) in [
        ("export default options", JsFileSource::vue()),
        ("defineOptions({ name: 'A' })", setup_ts()),
        (
            r#"import { createApp } from "vue";
createApp(App);"#,
            JsFileSource::js_module(),
        ),
    ] {
        let model = js_model(code, source);
        let component = model.components().next().expect("a component");
        assert_eq!(component.options_object_range(), None, "{code}");
    }
}

#[test]
fn setup_function_range_covers_each_function_form() {
    for (code, source, function) in [
        (
            "export default { setup() { return {}; } }",
            JsFileSource::vue(),
            "setup() { return {}; }",
        ),
        (
            "export default { setup: function (props) {} }",
            JsFileSource::vue(),
            "function (props) {}",
        ),
        (
            "export default { setup: (props, context) => {} }",
            JsFileSource::vue(),
            "(props, context) => {}",
        ),
        (
            r#"import { defineComponent } from "vue";
defineComponent((props, context) => {}, { props: ["a"] });"#,
            JsFileSource::js_module(),
            "(props, context) => {}",
        ),
        (
            r#"import { defineComponent } from "vue";
defineComponent(function (props) {}, { setup() {} });"#,
            JsFileSource::js_module(),
            "function (props) {}",
        ),
    ] {
        let model = js_model(code, source);
        let component = model.components().next().expect("a component");
        let range = component.setup_function_range().expect("a setup function");
        assert_eq!(&code[range], function);
    }
}

#[test]
fn setup_function_range_is_absent_without_a_function() {
    for (code, source) in [
        ("export default { setup: sharedSetup }", JsFileSource::vue()),
        (
            r#"import { defineComponent } from "vue";
defineComponent(sharedSetup, { setup() {} });"#,
            JsFileSource::js_module(),
        ),
        ("export default { computed: {} }", JsFileSource::vue()),
        ("const a = 1;", setup_ts()),
        (
            r#"import { defineComponent } from "vue";
defineComponent({ props: ["a"] });"#,
            JsFileSource::js_module(),
        ),
    ] {
        let model = js_model(code, source);
        let component = model.components().next().expect("a component");
        assert_eq!(component.setup_function_range(), None, "{code}");
    }
}

#[test]
fn render_option_range_covers_the_member() {
    let code = "export default { name: 'A', render() { return null; } }";
    let model = js_model(code, JsFileSource::vue());
    let component = model.components().next().expect("a component");
    let range = component.render_range().expect("a render option");
    assert_eq!(&code[range], "render() { return null; }");

    let model = js_model("export default { name: 'A' }", JsFileSource::vue());
    let component = model.components().next().expect("a component");
    assert_eq!(component.render_range(), None);
}

#[test]
fn model_option_with_an_object_value_is_recorded() {
    let code = r#"import { defineComponent, createApp } from "vue";
defineComponent({ model: { prop: "checked", event: "change" } });
createApp({ model: ({}) });
defineComponent({ model() { return {}; } });
const model = {};
defineComponent({ model });
"#;
    let model = js_model(code, JsFileSource::js_module());
    let ranges: Vec<_> = model
        .components()
        .map(|component| component.model_option_range().map(|range| &code[range]))
        .collect();
    assert_eq!(
        ranges,
        [
            Some(r#"model: { prop: "checked", event: "change" }"#),
            Some("model: ({})"),
            None,
            None,
        ]
    );
}

#[test]
fn model_option_in_define_options_is_recorded() {
    let code = "defineOptions({ model: { prop: \"checked\" } });\n";
    let model = js_model(code, setup_ts());
    let component = model.components().next().unwrap();
    assert_eq!(
        component.model_option_range().map(|range| &code[range]),
        Some("model: { prop: \"checked\" }")
    );
}

#[test]
fn options_object_range_is_recorded() {
    let code = r#"import { defineComponent, createApp } from "vue";
defineComponent({ name: "A" });
defineComponent((props) => {}, ({ props: ["a"] }));
createApp({ data() {} });
const options = {};
defineComponent(options);
"#;
    let model = js_model(code, JsFileSource::js_module());
    let ranges: Vec<_> = model
        .components()
        .map(|component| component.options_range().map(|range| &code[range]))
        .collect();
    assert_eq!(
        ranges,
        [
            Some(r#"{ name: "A" }"#),
            Some(r#"{ props: ["a"] }"#),
            Some("{ data() {} }"),
            None,
        ]
    );

    let code = "defineOptions({ name: \"A\" });\ndefineOptions({ inheritAttrs: false });\n";
    let model = js_model(code, setup_ts());
    let component = model.components().next().unwrap();
    assert_eq!(
        component.options_range().map(|range| &code[range]),
        Some("{ name: \"A\" }")
    );

    let code = "const a = 1;\n";
    let model = js_model(code, setup_ts());
    let component = model.components().next().unwrap();
    assert_eq!(component.options_range(), None);
}

#[test]
fn object_literal_data_lists_its_members() {
    let model = js_model(
        r#"import { defineComponent } from "vue";
defineComponent({
  data() {
    return {
      user: { name: "", address: { city: "" } },
      settings: { ...defaults, theme: "dark" },
      list: [],
      empty: {},
    };
  },
});"#,
        JsFileSource::js_module(),
    );
    let component = model.components().next().unwrap();
    let data: Vec<_> = component
        .data()
        .map(|symbol| {
            (
                symbol.name().to_string(),
                symbol.has_known_members(),
                symbol
                    .members()
                    .map(|member| member.name().to_string())
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    assert_eq!(
        data,
        [
            ("user".into(), true, vec!["name".into(), "address".into()]),
            ("settings".into(), false, vec!["theme".into()]),
            ("list".into(), false, vec![]),
            ("empty".into(), true, vec![]),
        ]
    );
    let user = component.data().next().unwrap();
    let address = user.members().nth(1).unwrap();
    assert!(address.has_known_members());
    assert_eq!(address.members().next().unwrap().name(), "city");
}

#[test]
fn names_written_as_strings_in_options_are_references() {
    let model = js_model(
        r#"import { defineComponent } from "vue";
defineComponent({
  data() {
    return { count: 0, user: { name: "" } };
  },
  methods: { onCount() {} },
  watch: { count: "onCount", "user.name": "missing", other() {} },
  expose: ["count", "hidden"],
});"#,
        JsFileSource::js_module(),
    );
    let references: Vec<_> = model
        .references()
        .filter(|reference| reference.site() == RefSite::OptionName)
        .map(|reference| {
            (
                reference.name().to_string(),
                reference.path().map(str::to_string).collect::<Vec<_>>(),
                reference.access(),
                reference.resolution() == Resolution::Unresolved,
            )
        })
        .collect();
    assert_eq!(
        references,
        [
            ("count".into(), vec![], Access::Read, false),
            ("onCount".into(), vec![], Access::Call, false),
            ("user".into(), vec!["name".into()], Access::Read, false),
            ("missing".into(), vec![], Access::Call, true),
            ("other".into(), vec![], Access::Read, true),
            ("count".into(), vec![], Access::Read, false),
            ("hidden".into(), vec![], Access::Read, true),
        ]
    );
}

#[test]
fn declarations_and_components_point_to_their_nodes() {
    let source = setup_ts();
    let code = r#"const props = withDefaults(defineProps<{ title: string; onPick(): void }>(), { title: "a" });
const emit = defineEmits(["change"]);
const label = computed(() => props.title);
watch(label, () => {});"#;
    let parsed = biome_js_parser::parse(code, source, JsParserOptions::default());
    let root = parsed.tree();
    let js = semantic_model(&root, SemanticModelOptions::from(&source));
    let model = component_model(&root, &js, source);

    let nodes = model.resolve_js_nodes(&root, None);
    let node_of = |id: JsNodeId| nodes.get(id).cloned().expect("a resolved node");

    let component = model.components().next().expect("a component");
    assert_eq!(
        node_of(component.js_node()).text_trimmed_range(),
        component.range()
    );
    let declarations: Vec<_> = component
        .declarations()
        .map(|symbol| {
            let node = node_of(symbol.js_node().expect("a node"));
            assert_eq!(node.text_trimmed_range(), symbol.declaration_range());
            (symbol.name().to_string(), node.kind())
        })
        .collect();
    assert_eq!(
        declarations,
        [
            ("props".into(), JsSyntaxKind::JS_VARIABLE_STATEMENT),
            ("emit".into(), JsSyntaxKind::JS_VARIABLE_STATEMENT),
            ("label".into(), JsSyntaxKind::JS_VARIABLE_STATEMENT),
            (
                "title".into(),
                JsSyntaxKind::TS_PROPERTY_SIGNATURE_TYPE_MEMBER
            ),
            (
                "onPick".into(),
                JsSyntaxKind::TS_METHOD_SIGNATURE_TYPE_MEMBER
            ),
            ("change".into(), JsSyntaxKind::JS_STRING_LITERAL_EXPRESSION),
            ("watch".into(), JsSyntaxKind::JS_CALL_EXPRESSION),
        ]
    );

    let title = component.props().next().expect("a prop");
    let default = title.defaults().next().expect("a default");
    let default = node_of(default.js_node());
    assert_eq!(
        default.text_trimmed_range(),
        title.defaults().next().unwrap().range()
    );
    assert_eq!(default.text_trimmed().to_string(), "\"a\"");
}

#[test]
fn interface_that_extends_lists_its_own_members() {
    let model = js_model(
        "interface Base { size?: number }
interface Props extends Base { title: string }
defineProps<Props>()",
        setup_ts(),
    );
    let component = model.components().next().expect("a component");
    let props: Vec<_> = component
        .props()
        .map(|prop| prop.name().to_string())
        .collect();
    assert_eq!(props, ["title"]);
    assert_eq!(
        component.open_reasons(Namespace::Binding),
        OpenReason::UnresolvedType
    );
}

#[test]
fn option_functions_and_runtime_types_point_to_their_nodes() {
    let source = JsFileSource::vue();
    let code = r#"export default {
  props: { size: { type: [Number, String] } },
  emits: { change: (value) => true },
  data() { return {}; },
  computed: { double: { get() { return 2; } } },
  render() { return null; },
  setup(props) {},
};"#;
    let parsed = biome_js_parser::parse(code, source, JsParserOptions::default());
    let root = parsed.tree();
    let js = semantic_model(&root, SemanticModelOptions::from(&source));
    let model = component_model(&root, &js, source);
    let nodes = model.resolve_js_nodes(&root, None);
    let text_of = |id: Option<JsNodeId>| {
        let node = nodes.get(id.expect("a node")).expect("a resolved node");
        node.text_trimmed().to_string()
    };

    let component = model.components().next().expect("a component");
    let size = component.props().next().expect("a prop");
    assert_eq!(text_of(size.runtime_type_node()), "[Number, String]");
    let change = component.emits().next().expect("an emit");
    assert_eq!(text_of(change.validator_node()), "(value) => true");
    let double = component.computed().next().expect("a computed property");
    assert_eq!(text_of(double.getter_node()), "get() { return 2; }");
    assert_eq!(
        text_of(component.data_function_node()),
        "data() { return {}; }"
    );
    assert_eq!(
        text_of(component.render_node()),
        "render() { return null; }"
    );
    assert_eq!(text_of(component.setup_function_node()), "setup(props) {}");
}

/// Returns, for each computed property of the first component, its name and
/// whether its value is a function.
fn computed_values(code: &str, source: JsFileSource) -> Vec<(String, Tri)> {
    let model = js_model(code, source);
    let component = model.components().next().expect("a component");
    component
        .computed()
        .map(|computed| (computed.name().to_string(), computed.value_is_function()))
        .collect()
}

#[test]
fn computed_values_follow_what_the_getter_returns() {
    let values = computed_values(
        r#"import { defineComponent } from "vue";
defineComponent({
  props: { label: String, onPick: Function, either: [String, Function], loose: null },
  data() { return { text: "", handler() {}, form: { name: "" }, validator: null }; },
  computed: {
    literal() { return 42; },
    empty() { return; },
    object: { get: () => ({}) },
    arrow: () => "a",
    fromData() { return this.text; },
    fromDataFunction() { return this.handler; },
    fromObjectData() { return this.form; },
    fromProp() { return this.label; },
    fromFunctionProp() { return this.onPick; },
    fromMixedProp() { return this.either; },
    fromUntypedProp() { return this.loose; },
    fromMethod() { return this.go; },
    fromMethodCall() { return this.go(); },
    fromComputed() { return this.literal; },
    fromComputedCall() { return this.literal(); },
    branches() { return this.ok ? "a" : 1; },
    mixed() { return this.text || (() => {}); },
    returnsFunction() { return () => {}; },
    variable() { const value = "a"; return value; },
    reassigned() { let value = "a"; value = foo; return value; },
    unknownCall() { return foo(); },
    arrowThis: () => this.text,
    cycle() { return this.cycle; },
    reassignedData() { return this.validator; },
  },
  methods: { go() { return 1; }, setValidator(fn) { this.validator = fn; } },
});"#,
        JsFileSource::js_module(),
    );
    let values: Vec<_> = values
        .iter()
        .map(|(name, value)| (name.as_str(), *value))
        .collect();
    assert_eq!(
        values,
        [
            ("literal", Tri::No),
            ("empty", Tri::No),
            ("object", Tri::No),
            ("arrow", Tri::No),
            ("fromData", Tri::No),
            ("fromDataFunction", Tri::Yes),
            ("fromObjectData", Tri::No),
            ("fromProp", Tri::No),
            ("fromFunctionProp", Tri::Yes),
            ("fromMixedProp", Tri::Unknown),
            ("fromUntypedProp", Tri::Unknown),
            ("fromMethod", Tri::Yes),
            ("fromMethodCall", Tri::No),
            ("fromComputed", Tri::No),
            ("fromComputedCall", Tri::Unknown),
            ("branches", Tri::No),
            ("mixed", Tri::Unknown),
            ("returnsFunction", Tri::Yes),
            ("variable", Tri::No),
            ("reassigned", Tri::Unknown),
            ("unknownCall", Tri::Unknown),
            ("arrowThis", Tri::Unknown),
            ("cycle", Tri::Unknown),
            ("reassignedData", Tri::Unknown),
        ]
    );
}

#[test]
fn data_values_are_unknown_when_uses_are_incomplete() {
    // A script block read without its template may have its data assigned
    // from the template.
    let values = computed_values(
        r#"export default {
  data() { return { text: "" }; },
  computed: { fromData() { return this.text; } },
}"#,
        JsFileSource::vue(),
    );
    assert_eq!(values, [("fromData".to_string(), Tri::Unknown)]);
}

#[test]
fn computed_values_of_open_components_are_unknown() {
    let values = computed_values(
        r#"export default {
  mixins: [other],
  computed: { fromMember() { return this.text; }, literal() { return 1; } },
}"#,
        JsFileSource::vue(),
    );
    assert_eq!(
        values,
        [
            ("fromMember".to_string(), Tri::Unknown),
            ("literal".to_string(), Tri::No),
        ]
    );
}

#[test]
fn computed_values_in_script_setup() {
    let values = computed_values(
        r#"import { computed } from "vue";
const count = computed(() => 1);
const label = computed({ get: () => "a", set: (value) => {} });
const handler = computed(() => () => {});
const unknown = computed(() => count.value);
const fromThis = computed(function () { return this.count; });"#,
        setup_ts(),
    );
    let values: Vec<_> = values
        .iter()
        .map(|(name, value)| (name.as_str(), *value))
        .collect();
    assert_eq!(
        values,
        [
            ("count", Tri::No),
            ("label", Tri::No),
            ("handler", Tri::Yes),
            ("unknown", Tri::Unknown),
            ("fromThis", Tri::Unknown),
        ]
    );
}

#[test]
fn references_point_to_the_node_of_their_name() {
    let source = JsFileSource::vue();
    let code = r#"import { useTemplateRef } from "vue";
export default {
  props: ["title"],
  emits: ["change"],
  watch: { title: "onTitle" },
  expose: ["reset"],
  setup() { useTemplateRef("input"); },
  methods: {
    onTitle() { this.$emit("change", this.title); },
    reset() { this.$refs.input.focus(); this.title = ""; },
  },
};"#;
    let parsed = biome_js_parser::parse(code, source, JsParserOptions::default());
    let root = parsed.tree();
    let js = semantic_model(&root, SemanticModelOptions::from(&source));
    let model = component_model(&root, &js, source);
    let nodes = model.resolve_js_nodes(&root, None);

    let mut references: Vec<_> = model
        .references()
        .map(|reference| {
            let id = reference.js_node().expect("a node");
            let node = nodes.get(id).expect("a resolved node");
            assert_eq!(node.text_trimmed_range(), reference.range());
            // The node leads back to the reference.
            assert_eq!(nodes.id(node), Some(id));
            assert_eq!(
                model.data.js_nodes[id.index()].reference,
                Some(reference.id())
            );
            (
                reference.range().start(),
                node.text_trimmed().to_string(),
                reference.site(),
                node.kind(),
            )
        })
        .collect();
    references.sort_by_key(|(start, ..)| *start);
    let references: Vec<_> = references
        .into_iter()
        .map(|(_, text, site, kind)| (text, site, kind))
        .collect();
    assert_eq!(
        references,
        [
            (
                "title".into(),
                RefSite::OptionName,
                JsSyntaxKind::JS_LITERAL_MEMBER_NAME
            ),
            (
                "\"onTitle\"".into(),
                RefSite::OptionName,
                JsSyntaxKind::JS_STRING_LITERAL_EXPRESSION
            ),
            (
                "\"reset\"".into(),
                RefSite::OptionName,
                JsSyntaxKind::JS_STRING_LITERAL_EXPRESSION
            ),
            (
                "\"input\"".into(),
                RefSite::TemplateRefKey,
                JsSyntaxKind::JS_STRING_LITERAL_EXPRESSION
            ),
            (
                "\"change\"".into(),
                RefSite::EventName,
                JsSyntaxKind::JS_STRING_LITERAL_EXPRESSION
            ),
            ("title".into(), RefSite::Identifier, JsSyntaxKind::JS_NAME),
            (
                "input".into(),
                RefSite::TemplateRefKey,
                JsSyntaxKind::JS_NAME
            ),
            ("title".into(), RefSite::Identifier, JsSyntaxKind::JS_NAME),
        ]
    );
}

#[test]
fn bindings_point_to_the_node_of_their_name() {
    let source = setup_ts();
    let code = r#"import { ref } from "vue";
const props = defineProps<{ title: string }>();
function reset() {}"#;
    let parsed = biome_js_parser::parse(code, source, JsParserOptions::default());
    let root = parsed.tree();
    let js = semantic_model(&root, SemanticModelOptions::from(&source));
    let model = component_model(&root, &js, source);
    let nodes = model.resolve_js_nodes(&root, None);

    let component = model.components().next().expect("a component");
    let names: Vec<_> = component
        .setup_bindings()
        .map(|symbol| {
            let node = nodes
                .get(symbol.name_node().expect("a name node"))
                .expect("a resolved node");
            assert_eq!(node.text_trimmed_range(), symbol.range());
            (symbol.name().to_string(), node.kind())
        })
        .collect();
    assert_eq!(
        names,
        [
            ("ref".into(), JsSyntaxKind::JS_IDENTIFIER_BINDING),
            ("props".into(), JsSyntaxKind::JS_IDENTIFIER_BINDING),
            ("reset".into(), JsSyntaxKind::JS_IDENTIFIER_BINDING),
        ]
    );

    // The name of a prop is part of the syntax of its declaration.
    let title = component.props().next().expect("a prop");
    assert_eq!(title.name_node(), None);
}
