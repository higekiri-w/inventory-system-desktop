// 右の枠の幅を、開き直しても覚える（D-208）。下絵には無いので、アプリだけで見る
import assert from "node:assert";
import { open } from "./open.mjs";

/** store は localStorage の代わり。始めの値を入れて開き、右の枠の幅と、残った値を返す */
async function start(store, width = 1920) {
  const x = await open("", undefined, width, store);
  const now = () => Number(x.$("grip").getAttribute("aria-valuenow"));
  const press = (key) =>
    x.$("grip").dispatchEvent(new x.w.KeyboardEvent("keydown", { key, bubbles: true }));
  return { now, press };
}
const KEY = "inventory.paneWidth.v1";
const box = (v) => {
  const m = new Map(v === undefined ? [] : [[KEY, v]]);
  return { m, getItem: (k) => m.get(k) ?? null, setItem: (k, x) => void m.set(k, x) };
};
for (const [v, want] of [
  [undefined, 360],
  ["400", 400],
  ["280", 280],
  ["480", 480],
  ["279", 360],
  ["481", 360],
  ["", 360],
  ["abc", 360],
  ["-400", 360],
  ["400.4", 400],
]) {
  const s = box(v);
  assert.strictEqual((await start(s)).now(), want, `覚えた値「${v}」`);
  assert.strictEqual(s.m.get(KEY), v, "開いただけでは書かない");
}
const s = box();
(await start(s)).press("ArrowLeft");
assert.strictEqual(s.m.get(KEY), "376");
assert.strictEqual((await start(s)).now(), 376, "開き直しても同じ");
const small = await start(s, 960);
assert.strictEqual(small.now(), 320, "狭い窓で出せる幅まで");
small.press("ArrowLeft");
assert.strictEqual(s.m.get(KEY), "376", "出せない幅へ押しても、覚えた幅は残る");
const stop = () => {
  throw new Error("使えない");
};
const none = await start({ getItem: stop, setItem: stop });
none.press("ArrowLeft");
assert.strictEqual(none.now(), 376, "覚えられなくても動く");
process.exit(0);
