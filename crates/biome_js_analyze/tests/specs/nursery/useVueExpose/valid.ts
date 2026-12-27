/* should not generate diagnostics */
import { defineComponent as component } from "vue";

component({
  setup(_, ctx) {
    (ctx.expose!)({});
  },
});

component({
  setup() {
    const render = (() => null) as () => null;
    return (render);
  },
});
