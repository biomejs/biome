---
"@biomejs/biome": patch
---

Fixed [#13633](https://github.com/biomejs/biome/issues/13633): the JavaScript formatter now applies `operatorLinebreak: "before"` to `&` in TypeScript intersection types, matching Prettier's `experimentalOperatorPosition: "start"`.

```diff
- export type GridCell = Phaser.GameObjects.GameObject &
-   Phaser.GameObjects.Components.Transform &
-   Phaser.GameObjects.Components.Visible;
+ export type GridCell = Phaser.GameObjects.GameObject
+   & Phaser.GameObjects.Components.Transform
+   & Phaser.GameObjects.Components.Visible;
```
