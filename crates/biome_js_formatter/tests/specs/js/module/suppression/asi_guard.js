foo();
(
  // biome-ignore format: test
  (a)  +  b
);

foo();
(/* biome-ignore format: test */ (a)  .  b);

foo();
(/* biome-ignore format: test */ a  +  b) || c;
