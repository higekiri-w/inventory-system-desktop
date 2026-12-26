// 種を固定した乱数で、見えているボタン・欄・行を押す・打つ。record.mjs と組にして、19 本が通らない枝を比べる。
import assert from "node:assert";
import fs from "node:fs";
import { Window } from "happy-dom";

const html = fs.readFileSync(process.argv[2], "utf8");
const script = /<script>([\s\S]*)<\/script>/.exec(html);
let s = Number(process.env.SEED);
const rnd = (n) => {
  s = (s * 1103515245 + 12345) % 2147483648;
  return Math.floor((s / 2147483648) * n);
};
const errors = [];
console.error = (...a) => errors.push(a.join(" "));
const w = new Window({ url: "http://localhost/" });
w.addEventListener("error", (e) => errors.push(e.message));
w.document.write(html.replace(script[0], ""));
w.print = () => {};
new Function("window", "document", script[1])(w, w.document);

const d = w.document;
const menu = [...d.querySelectorAll("nav button")].map((b) => b.textContent);
// 種ごとに、左の目次を上から順に 2 回受け持つ。24 からは、目次に無くて乱数が届きにくい画面
const home = [...menu, ...menu, "link", "file", "regist", "sheet"][Number(process.env.SEED)];
const WORDS = [
  "",
  "1",
  "3",
  "0",
  "２",
  "99999",
  "1.5",
  "500",
  "23",
  "コットン糸",
  "かぎ針",
  "藤色",
];
WORDS.push("2900000000004", "2900000000999", "ない商品", "丸");
const seen = (e) => !e.closest("[hidden]") && !e.disabled;
/** 本物の browser と同じく、押し始めを止められなければ焦点が移り、その後に click が届く */
function push(e) {
  const down = new w.MouseEvent("mousedown", { bubbles: true, cancelable: true });
  if (e.dispatchEvent(down)) {
    if (e.tagName === "BUTTON") e.focus();
    else d.activeElement?.blur();
  }
  if (e.isConnected && seen(e)) e.click();
}
const nav = (n) => push([...d.querySelectorAll("nav button")].find((b) => b.textContent === n));
function go(to) {
  if (menu.includes(to)) return nav(to);
  if (to === "sheet") return d.getElementById("wpaper").click();
  const b = d.createElement("button");
  b.dataset.go = to;
  d.getElementById("bar").append(b);
  b.click();
  b.remove();
}
const press = (e, key, isComposing = false) =>
  e.dispatchEvent(
    new w.KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, isComposing }),
  );
/** 人が打つように、選ばれている所を 1 字ずつ置き換える。途中で欄が作り直されたら、続きは今焦点のある欄へ入る */
function type(text) {
  for (const c of text) {
    const e = d.activeElement;
    if (e?.tagName !== "INPUT" || e.readOnly || e.selectionStart === null) return;
    const [a, b] = [e.selectionStart, e.selectionEnd];
    e.value = e.value.slice(0, a) + c + e.value.slice(b);
    e.setSelectionRange(a + 1, a + 1);
    e.dispatchEvent(new w.InputEvent("input", { bubbles: true, inputType: "insertText", data: c }));
  }
}

go(home);
for (let k = 0; k < Number(process.env.STEPS); k++) {
  // happy-dom が WeakRef で触れた物は、同期の処理が続く間は捨てられない。操作ごとに 1 度切って、メモリを半分にする
  await new Promise(setImmediate);
  if (rnd(100) < 5) {
    go(rnd(5) ? home : menu[rnd(menu.length)]);
    continue;
  }
  const main = [...d.querySelectorAll("main")].find((x) => !x.hidden);
  if (main.id === "backup") {
    go(menu[rnd(menu.length)]); // 下絵と比べない画面
    continue;
  }
  const dialog = [...d.querySelectorAll("dialog")].find((x) => x.open);
  const roots = dialog ? [dialog] : [main, main, main, d.getElementById("bar")];
  const all = "button, input, select, tbody tr td:first-child";
  const v = [...roots[rnd(roots.length)].querySelectorAll(all)].filter(seen);
  if (!v.length) continue;
  // 確認の窓では、4 回に 3 回、答えて決めるほうへ進む。戻ってばかりだと、決めた後の画面を通らなくなる
  const on = dialog?.id === "cdlg" && rnd(4) > 0;
  const e = (on && dialog.querySelector(".need button, #cgo:not(:disabled)")) || v[rnd(v.length)];
  if (e.tagName === "INPUT") {
    e.focus();
    const text = WORDS[rnd(WORDS.length)];
    if (rnd(3) && e.type !== "date") {
      type(text);
    } else {
      e.value = text;
      e.dispatchEvent(new w.Event("input", { bubbles: true }));
    }
    const now = d.activeElement ?? e;
    if (rnd(4) === 0) press(now, rnd(2) ? "ArrowUp" : "ArrowDown");
    if (rnd(4) === 0) press(now, "Enter", true); // 変換中の Enter
    if (rnd(2)) press(now, "Enter");
  } else if (e.tagName === "SELECT") {
    e.value = e.options[rnd(e.options.length)].value;
    e.dispatchEvent(new w.Event("change", { bubbles: true }));
  } else {
    push(e);
  }
}
assert.deepEqual(errors, []);
process.exit(0);
