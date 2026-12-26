// assert の比べる関数に画面の部品が渡ったら、部品ごとに 1 つの短い字へ置き換えて、元の関数へ渡す。比べる決まりは持たない。
// 元のままだと、落ちたときに Node が部品の中身を全部書き出そうとして 10GB を超えて使い、PC ごと止まる。
// 検査の本文より先に読む（record.mjs・open.mjs・names.mjs）。後に読むと、本文の `const eq = assert.equal` が元の関数を持つ。
// ponytail: 見るのは、引数と、配列の中の部品だけ。ほかの物（{ a: 部品 } や NodeList）に入れて比べる検査が出たら足す
import assert from "node:assert";

const isPart = (v) => typeof v?.nodeType === "number";
const names = new WeakMap();
let count = 0;
const nameOf = (v) => {
  if (!names.has(v)) names.set(v, ++count);
  const at = ["id", "class"].find((k) => v.getAttribute?.(k));
  const tag = String(v.nodeName).toLowerCase();
  return `<${tag}${at ? ` ${at}="${v.getAttribute(at)}"` : ""}> #${names.get(v)}`;
};
const swapped = (values) => {
  let found = false;
  const copies = new Map(); // 左右が同じ配列なら、写しも同じ物にする
  const swap = (v) => {
    if (isPart(v)) {
      found = true;
      return nameOf(v);
    }
    if (!Array.isArray(v)) return v;
    if (!copies.has(v)) {
      const copy = Object.setPrototypeOf([], Object.getPrototypeOf(v));
      copies.set(v, copy);
      // 欠けた位置と、足されたプロパティも、そのまま写す
      const all = Object.getOwnPropertyDescriptors(v);
      for (const d of Object.values(all)) if ("value" in d) d.value = swap(d.value);
      Object.defineProperties(copy, all);
    }
    return copies.get(v);
  };
  const copy = values.map(swap);
  return found ? copy : values;
};
for (const name of ["equal", "strictEqual", "deepEqual", "deepStrictEqual"])
  for (const key of [name, `not${name[0].toUpperCase()}${name.slice(1)}`]) {
    const was = assert[key];
    assert[key] = (...args) => was(...swapped(args.slice(0, 2)), ...args.slice(2));
  }
