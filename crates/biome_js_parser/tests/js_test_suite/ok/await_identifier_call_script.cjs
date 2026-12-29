// SCRIPT
function f() {
  await(a);
  await[0];
  await.b;
  await?.b;
}
await(a);
function g() {
  await`x`;
  await + 1;
  await++;
  await
  ++x;
}
// SCRIPT
function f() {
  await / 2;
  await /= 2;
  await < 2;
  for (await of x);
  await--;
}
