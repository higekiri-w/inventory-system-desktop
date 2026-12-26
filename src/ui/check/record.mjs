// node --import で先に読む。検査が押す・打つ・移るたびに、画面全体の DOM と、起きたことを 1 行ずつ残す。
import { createHash } from "node:crypto";
import fs from "node:fs";
import { Window } from "happy-dom";
import "./assert.mjs";

const out = fs.openSync(process.env.REC, "w");
const full = Number(process.env.FULL ?? -1); // この番号の 1 行だけ、中身を全部書く
const calls = []; // 前の 1 行の後に、画面が browser に頼んだこと
let depth = 0;
let step = 0;

// 時計は、操作のたびに 20 秒進める（下絵と移植で同じ時刻になる）
const RealDate = Date;
const now = () => RealDate.UTC(2026, 11, 22, 6, 20) + step * 20_000;
globalThis.Date = class extends RealDate {
  constructor(...a) {
    if (a.length) super(...a);
    else super(now());
  }
  static now() {
    return now();
  }
};

const attrs = (e) =>
  Array.from(e.attributes, ({ name, value }) => {
    if (name === "class") return [name, value.trim().split(/\s+/).join(" ")];
    if (name === "style") {
      // 書き方だけの違い（区切りの前後の空白、終わりの「;」、0 の単位）はそろえる。値どうしの間の空白は残す
      const css = value
        .replace(/\s*([:;,])\s*/g, "$1")
        .replace(/;$/, "")
        .trim();
      return [name, css.replace(/(?<![\d.])0px\b/g, "0")];
    }
    return [name, value];
  });
const tag = (e, a) =>
  `<${e.tagName.toLowerCase()}${a
    .sort((p, q) => (p[0] < q[0] ? -1 : 1))
    .map(([k, v]) => ` ${k}=${JSON.stringify(v)}`)
    .join("")}>`;

/** 許す違いは 1 つだけ: <body> の直下の、ほかの属性の無い <div id="root">。無いものとして中を読む */
const isRoot = (e) =>
  e.tagName === "DIV" &&
  e.parentElement?.tagName === "BODY" &&
  e.id === "root" &&
  e.attributes.length === 1;
/** id の無い要素は、親からの順番で名指す */
const where = (e) => {
  if (isRoot(e)) return where(e.parentElement);
  if (e.closest("main#backup")) return "backup";
  if (e.id || !e.parentElement) return e.id || e.tagName;
  return `${where(e.parentElement)}>${[...e.parentElement.children].indexOf(e)}`;
};
// 比べないのは、改行を含む半角の空白だけの文字。下絵の静的な HTML の字下げで、両隣が行の中に並ぶ所は無く、表示に出ない。
// 全角の空白と、改行の無い空白は比べる。続いた半角の空白は 1 つにそろえる
function inside(node, focused = node.ownerDocument.activeElement, indent = "\n") {
  let s = "";
  let text = "";
  const flush = () => {
    if (text && !/^[ \t\r]*\n[ \t\r\n]*$/.test(text))
      s += indent + JSON.stringify(text.replace(/[ \t\r\n]+/g, " "));
    text = "";
  };
  for (const c of node.childNodes) {
    const type = c.nodeType;
    if (type === 3) text += c.data;
    if (type !== 1) continue;
    const name = c.tagName;
    // バックアップの画面は店のデータにつないだので、下絵と比べない（restore.test.ts が見る）
    if (name === "SCRIPT" || (name === "MAIN" && c.id === "backup")) continue;
    flush();
    if (isRoot(c)) {
      s += inside(c, focused, indent);
      continue;
    }
    const a = attrs(c);
    if (name === "INPUT" || name === "SELECT") a.push(["~value", c.value]);
    if (focused === c) {
      a.push(["~focus", ""]);
      if (name === "INPUT") a.push(["~select", `${c.selectionStart}-${c.selectionEnd}`]);
    }
    s += indent + tag(c, a) + inside(c, focused, indent + " ");
  }
  flush();
  return s;
}

const owner = (name, of = "dialog") => {
  let p = Window.prototype;
  const w = new Window();
  p = w.document.createElement(of);
  while (p && !Object.hasOwn(p, name)) p = Object.getPrototypeOf(p);
  if (!p) throw new Error(`happy-dom に ${name} が無い`);
  return p;
};
for (const [name, of] of [
  ["scrollIntoView"],
  ["showModal"],
  ["show"],
  ["close"],
  ["select", "input"],
]) {
  const p = owner(name, of);
  const real = p[name];
  p[name] = function (...a) {
    calls.push(`${name} ${where(this)} ${JSON.stringify(a)}`);
    return real.apply(this, a);
  };
}
const scroller = owner("scrollTop");
const top = Object.getOwnPropertyDescriptor(scroller, "scrollTop");
Object.defineProperty(scroller, "scrollTop", {
  ...top,
  set(v) {
    calls.push(`scrollTop ${where(this)} ${v}`);
    top.set.call(this, v);
  },
});
// 本物の browser と同じく、隠れている所と閉じた窓の中へは焦点が移らない
const focusable = owner("focus");
const focus = focusable.focus;
focusable.focus = function (...a) {
  for (let e = this; e; e = e.parentElement) {
    if (e.hidden || (e.tagName === "DIALOG" && !e.open)) {
      calls.push(`隠れた所への focus ${where(this)}`);
      return;
    }
  }
  focus.apply(this, a);
};
// happy-dom は、class の無い要素から class を外しても class="" を付ける。本物の browser は付けない
const tokens = Object.getPrototypeOf(new Window().document.body.classList);
const drop = tokens.remove;
tokens.remove = function (...a) {
  if (this.value) drop.apply(this, a);
};
// happy-dom の insertAdjacentHTML は、足す先を見ずに読むので、tbody に足す tr と td が消える。本物の browser は残す
const adder = owner("insertAdjacentHTML");
const adjacent = adder.insertAdjacentHTML;
adder.insertAdjacentHTML = function (at, text) {
  if (this.tagName !== "TBODY" || at !== "beforeend") return adjacent.call(this, at, text);
  const box = this.ownerDocument.createElement("tbody");
  box.innerHTML = text;
  while (box.firstChild) this.appendChild(box.firstChild);
};
// 印刷と読み直しは、画面に跡が残らないので、頼んだことを記録する
Object.defineProperty(Window.prototype, "print", {
  configurable: true,
  get() {
    const f = this.printBy;
    return f && ((...a) => (calls.push("print"), f.apply(this, a)));
  },
  set(f) {
    this.printBy = f;
  },
});
Object.getPrototypeOf(new Window().location).reload = function () {
  calls.push(`reload ${this.hash}`); // 実際には読み直さない。hash は、次に開く見本の場面
};
// 画面の処理の中の例外は、happy-dom が window の error にする。1 つでもあれば、どの検査も落とす
const errors = [];
process.on("exit", () => {
  if (!errors.length) return;
  console.error("画面の処理で例外:", ...errors);
  process.exitCode = 1;
});
const target = owner("dispatchEvent");
const dispatch = target.dispatchEvent;
target.dispatchEvent = function (e) {
  if (e.type === "error" && this.document) errors.push(e.error ?? e.message);
  const at = this.nodeType === 1 ? where(this) : this.nodeName; // 押すと描き直されて、外れる物がある
  depth++;
  try {
    return dispatch.call(this, e);
  } finally {
    depth--;
    const body = this.ownerDocument?.body;
    if (!depth && body?.querySelector("main")) {
      const line = [
        `${e.type} ${e.key ?? ""} ${at} 止めた ${e.defaultPrevented}`,
        calls.splice(0),
        tag(body, attrs(body)) + inside(body),
      ];
      const text = JSON.stringify(line);
      const short = createHash("sha1").update(text).digest("base64");
      fs.writeSync(out, (step === full ? text : short) + "\n");
      step++;
    }
  }
};
