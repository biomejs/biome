function Component({ show, fn }) {
  return (
    // biome-ignore lint/a11y/useKeyWithClickEvents: test
    <div onClick={fn} />
  );
}

const arrow = (fn) => (
  // biome-ignore lint/a11y/useKeyWithClickEvents: test
  <div onClick={fn} />
);

const logical = (show, fn) => (
  <div>
    {show && (
      // biome-ignore lint/a11y/useKeyWithClickEvents: test
      <div onClick={fn} />
    )}
  </div>
);

function FragmentComponent() {
  return (
    // biome-ignore lint/complexity/noUselessFragments: test
    <>
      <div />
    </>
  );
}
