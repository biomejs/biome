// https://github.com/biomejs/biome/issues/13633
export type GridCell = Phaser.GameObjects.GameObject & Phaser.GameObjects.Components.Transform & Phaser.GameObjects.Components.Visible;

type Short = A & B & C;
type Leading = & Aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa & Bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb & Ccccccccccccccccccccccccccc;

// Object types keep `&` inline.
type Objects = { aaaaaaaaaaaaaaaaaaaaaaaa: string } & { bbbbbbbbbbbbbbbbbbbbbbbbbbbbbb: string; cccccccc: number };
type ObjectFirst = { aaaaaaaaaaaaaaaaaaaaaaaa: string } & Bbbbbbbbbbbbbbbbbbbbbbbbbbbbbb & Cccccccccccccccccccccccccc & Ddddddd;
type ObjectLast = Aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa & Bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb & { cccccccccccccccc: number; dddddddd: string };
type ObjectMiddle = Aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa & { bbbbbbbbbbbbbbbbbbbbbbb: string; cccccccccccccccc: number } & Ddddddddddddddd;

function f(a: Aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa & Bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb & Ccccccccccccccccccccccccccc) {}
type InUnion = Xxxxxxxxxxxxxxxxxxxxxxxxx | (Aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa & Bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb & Ccccccc);

type BlockComment = Aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa & /* c */ Bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb & Ccccccccccccccccccccccccccc;
type LineCommentAfter = Aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa & // c
  Bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb & Ccccccccccccccccccccccccccc;
// Prettier prints `& // c` here, which moves the comment when formatted again.
type OwnLineComment = Aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa
  // c
  & Bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb & Ccccccccccccccccccccccccccc;
