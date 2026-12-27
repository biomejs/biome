/* should generate diagnostics */
import { createApp, defineComponent } from "vue";

defineComponent({});
createApp({ methods: { reset() {} } });
defineComponent({ ["expose"]: [] });
defineComponent({ ...options });

defineComponent({
  setup(_, { expose }) {
    return { expose };
  },
});

defineComponent({
  setup(_, ctx) {
    other.expose();
    ctx.emit("save");
    return { count: 0 };
  },
});

defineComponent({
  setup(_, { expose: share }) {
    function publish(share) { share(); }
    return { publish };
  },
});

defineComponent({
  setup() {
    function nested() { return () => null; }
    return { nested };
  },
});

defineComponent({
  setup() {
    const a = b, b = a;
    return a;
  },
});
