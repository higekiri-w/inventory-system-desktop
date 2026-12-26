// assert の比べる関数に画面の部品が渡ったら、部品どうしは「同じ物か」で比べ、違えば短い文で落とす。
// 元のままだと、落ちたときに Node が部品の中身を全部書き出そうとして 10GB を超えて使い、PC ごと止まる。
// 検査の本文より先に読む（record.mjs・open.mjs・names.mjs）。後に読むと、本文の `const eq = assert.equal` が元の関数を持つ。
// ponytail: 見るのは、引数と、配列の中の部品だけ。ほかの物（{ a: 部品 } や NodeList）に入れて比べる検査が出たら足す
import assert from "node:assert";
import { inspect } from "node:util";

const isPart = (v) => typeof v === "object" && v !== null && "nodeType" in v;
const has = (v) => isPart(v) || (Array.isArray(v) && v.some(has));
const show = (v) => {
  if (Array.isArray(v)) return `[${v.map(show).join(", ")}]`;
  if (!isPart(v)) return inspect(v, { depth: 0 });
  const at = ["id", "class"].find((k) => v.getAttribute?.(k));
  return `<${v.nodeName.toLowerCase()}${at ? ` ${at}="${v.getAttribute(at)}"` : ""}>`;
};
for (const [yes, no, deep] of [
  ["equal", "notEqual", false],
  ["strictEqual", "notStrictEqual", false],
  ["deepEqual", "notDeepEqual", true],
  ["deepStrictEqual", "notDeepStrictEqual", true],
]) {
  const real = assert[yes];
  const passes = (a, b) => {
    try {
      real(a, b);
      return true;
    } catch {
      return false;
    }
  };
  const same = (a, b) => {
    if (isPart(a) || isPart(b)) return a === b;
    if (deep && Array.isArray(a) && Array.isArray(b))
      return a.length === b.length && a.every((v, k) => same(v, b[k]));
    return deep ? passes(a, b) : a === b;
  };
  for (const name of [yes, no]) {
    const was = assert[name];
    assert[name] = function check(...args) {
      const [a, b, why] = args;
      if (!has(a) && !has(b)) return was(...args);
      if (same(a, b) === (name === yes)) return;
      const what = name === yes ? "画面の部品が違う" : "画面の部品が同じ";
      const message = `${why ? `${why}: ` : ""}${what}: ${show(a)} と ${show(b)}`;
      throw new assert.AssertionError({ message, stackStartFn: check });
    };
  }
}
