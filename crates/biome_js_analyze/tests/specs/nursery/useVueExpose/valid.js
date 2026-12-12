/* should not generate diagnostics */
import { createApp, defineComponent } from "vue";

defineComponent({ expose: [] });
defineComponent({ "expose": ["reset"], methods: { reset() {} } });
const expose = ["save"];
defineComponent({ expose });

defineComponent({
  setup(_, { expose }) {
    expose();
    return { count: 0 };
  },
});

defineComponent({
  setup: function (_, { expose: share }) {
    share({ reset() {} });
  },
});

defineComponent({ setup: (_, ctx) => ctx.expose({}) });
defineComponent({ setup(_, ctx) { ctx["expose"](); } });
defineComponent({
  setup(_, { expose }) {
    function publish() { expose({}); }
    publish();
  },
});

defineComponent({ setup() { return () => null; } });
defineComponent({ setup: () => function () {} });
defineComponent({
  setup: function render(_, ctx) {
    if (ctx?.expose) return render;
    return null;
  },
});
defineComponent({
  setup() {
    function render() {}
    return render;
  },
});
defineComponent({
  setup() {
    const render = function () {};
    const alias = render;
    if (enabled) return alias;
  },
});

const app = createApp({ expose: [] });
app.mixin({ methods: { save() {} } });
createApp(App);
export default { methods: { reset() {} } };
