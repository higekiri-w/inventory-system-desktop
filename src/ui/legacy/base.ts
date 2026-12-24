// @ts-nocheck 下絵のまま。JSX に替えるときに外す
import { deliveries } from "../data/box";
import { reg } from "../data/config";
import { all, depts } from "../data/goods";
import { days } from "../data/sales";
import { amount, digits, have, R2 } from "../shared";
import { S } from "../state";

export const words1 = (t) =>
  (t ?? "")
    .split(" ")
    .map((x) => `<span class="nw">${x}</span>`)
    .join(" ");
S.dv = deliveries[0] ?? { house: "", day: "", lines: [] };
S.cur = 0;
export const $ = (id) => document.getElementById(id);
// 店主が決めることにだけ印を付ける。届くのを待つだけのものには付けない。
export const mark = (t) =>
  /(足りない|多い|返す|替える|数え直す|上がった|まだ|もう一度数える|ですか|違う)$/.test(t)
    ? `<span class="mk">${t}</span>`
    : t;
export const btn = (act, label, cls = "") =>
  `<button type="button" data-act="${act}" class="${cls}">${label}</button>`;
export const undo = (act = "undo") => btn(act, "選び直す", "undo");
export const ask = (title, ...rest) =>
  `<div class="ask"><strong>${mark(title)}</strong>${rest.join("")}</div>`;
export const told = (text, act) => `<div class="ask"><p>${text}</p>${act ?? ""}</div>`;
export const table = (heads, rows) =>
  `<table class="res"><colgroup><col>${heads
    .slice(1)
    .map(() => `<col class="r2">`)
    .join(
      "",
    )}</colgroup><thead><tr>${heads.map((h) => `<th>${h}</th>`).join("")}</tr></thead><tbody>${rows.map(([n, ...v]) => `<tr><th scope="row">${n}</th>${v.length < heads.length - 1 ? `<td colspan="${heads.length - 1}">${v[0]}</td>` : v.map((x) => `<td>${x}</td>`).join("")}</tr>`).join("")}</tbody></table>`;
export const sentText = (one) =>
  reg.ok
    ? `レジも${one ? `${one.price}円に` : ""}変わりました。`
    : "レジには、つながると届きます。";
// ここから「商品」の画面。探す・絞る・並べるは、上の1か所にまとめる。
export const untagged = () => all().filter((i) => i.tagWait);
export const clashes = () => all().filter((i) => i.clash);
S.split = null;
export const partsOf = (i) => (i.parts ?? []).filter((x) => !x.gone && x !== i);
// 1回の操作で動いた分は ms にまとめて持ち、取り消すときも一緒に戻す
export const msOf = (i, m) => m.ms ?? [[i, m]];
export const deptName = (i) => depts[i.group.split(" ")[0]] ?? "";
export const yen = (n) => `${n < 0 ? "−" : ""}${Math.abs(n).toLocaleString("ja-JP")}円`;
export const row = (i) => i && [...$("tlist").children].find((r) => r.dataset.name === i.name);
export const inst = (n) => !!n && n.startsWith("24");
export const mk = (t, on = true) => (on ? `<span class="mk">${t}</span>` : t);
export const ymd = (y, m, d) => `${y}-${String(m).padStart(2, "0")}-${String(d).padStart(2, "0")}`;
export const serName = (i) => (i.color && i.size ? `${i.group} ${i.size}` : i.group);
export const serKey = (i) => `${i.supplier}|${serName(i)}|${i.color ? "c" : "s"}|${i.unit}`;
export const mates = (i) => all().filter((x) => serKey(x) === serKey(i) && (!x.gone || x === i));
// 売れ方: この3か月に売れた数。知らせる数のおすすめは、2週間ぶん
export const paceMemo = new Map();
export const pace = (i) => {
  if (!paceMemo.has(i.name)) {
    const from = new Date(2026, 8, 23);
    paceMemo.set(
      i.name,
      days.reduce(
        (n, x) =>
          new Date(x.y, x.m - 1, x.d) < from
            ? n
            : n +
              x.bills.reduce(
                (a, b) => a + b.lines.reduce((c, l) => c + (l.name === i.name ? l.n : 0), 0),
                0,
              ),
        0,
      ),
    );
  }
  return paceMemo.get(i.name);
};
export const daysLeft = (i) => (pace(i) ? Math.floor((have(i) / pace(i)) * 90) : Infinity);
export const withZero = (names, rows) => [
  ...names.map((n) => rows.find((r) => r[0] === n) ?? [n, 0]),
  ...rows.filter((r) => !names.includes(r[0])),
];
export const JANS = { ウール毛糸: "2900000000201", はさみ: "2900000000202" };
// ここから「1つずつ登録」の画面。似た商品があれば、内容を写して打つ量を減らす。
export const UNITS = ["個", "枚", "本", "m", "袋", "箱", "組", "セット", "玉", "丁"];
export const rval = (id) => $(id).value.normalize("NFKC").trim();
export const rtitle = () =>
  [rval("rname"), rval("rsize"), rval("rcolor")].filter(Boolean).join(" ");
export const tile = (act, t, i) =>
  `<button type="button" data-act="${act}">${i}<span>${t}</span></button>`;
export const sw = (act, t, on) =>
  `<button type="button" role="switch" aria-checked="${!!on}" data-act="${act}">${t}<span class="sw"></span></button>`;
export const slim2 = (rows) =>
  `<dl class="slim">${rows.map(([a, b]) => `<div><dt>${a}</dt><dd>${b}</dd></div>`).join("")}</dl>`;
export const versusNew = (i) =>
  slim2([
    ["商品", `${i.name}${i.gone ? "（廃番）" : ""}`],
    ["売価", `${i.price}円`],
    ["店の在庫", `${have(i)}${i.unit}`],
  ]);
export const dname = (x) =>
  `${x.y === 2026 ? "" : `${x.y}年`}${x.m}月${x.d}日（${"日月火水木金土"[new Date(x.y, x.m - 1, x.d).getDay()]}）`;
export const BNAME = { swap: "交換", back: "返品" };
export const lword = (b, l) => (!b.kind ? "" : l.n < 0 ? "戻った" : "渡した");
export const sneed = (b) =>
  b.ask === "unknown" && !(b.answer === "order" || b.answer === "other" || b.item)
    ? "商品が不明"
    : b.ask === "short" && !b.answer
      ? "在庫と合わない"
      : b.ask === "short" && b.answer === "shop" && b.shelf === undefined
        ? "棚の数を見る"
        : "";
export const clock = () => {
  const t = new Date();
  return `${t.getHours()}時${String(t.getMinutes()).padStart(2, "0")}分`;
};
export const sign = (n) => `${n > 0 ? "＋" : n < 0 ? "−" : ""}${Math.abs(n)}`;
export const esc = (v) => v.replace(/[&<>"]/g, (c) => `&#${c.charCodeAt(0)};`);
export const LINKGO = document.createElement("button");
export const neg = (n) => `${n}`.replace("-", "−");
// エラーは打った欄のすぐ下に出す。下の帯には、合計と結果だけを出す。
export function err(input, text) {
  const at = input.closest(".form")
    ? (input.closest(".step") ?? input)
    : (input.closest(".two") ?? input.closest(".step") ?? input.closest("label") ?? input);
  if (at.nextElementSibling?.className === "err") at.nextElementSibling.remove();
  input.classList.toggle("bad", !!text);
  if (text) {
    at.insertAdjacentHTML(
      "afterend",
      `<p class="err" role="alert"><span class="ng">${text}</span></p>`,
    );
    input.focus();
  }
}
export const stepper = (html) =>
  `<span class="step"><button type="button" data-step="-1" aria-label="1減らす">−</button>${html}<button type="button" data-step="1" aria-label="1増やす">＋</button></span>`;
export const bump = (box, n) => {
  if (box.dataset.u === "m") box.value = R2(Math.max(0, (amount(box.value, "m") || 0) + n / 10));
  else box.value = Math.max(0, (+digits(box.value) || 0) + n);
  box.dispatchEvent(new window.Event("input", { bubbles: true }));
};
// 道筋で戻ったときは、絞り込みや打ちかけをそのまま残す
export function init() {
  document.addEventListener("click", (e) => {
    const n = e.target.dataset?.step;
    if (n) bump(e.target.closest(".step").querySelector("input"), +n);
  });
  document.addEventListener("keydown", (e) => {
    if (
      e.target.closest?.(".step") &&
      e.target.tagName === "INPUT" &&
      (e.key === "ArrowUp" || e.key === "ArrowDown")
    ) {
      e.preventDefault();
      bump(e.target, e.key === "ArrowUp" ? 1 : -1);
    }
  });
}
