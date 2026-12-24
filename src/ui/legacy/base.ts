// @ts-nocheck 下絵のまま。JSX に替えるときに外す
import { deliveries } from "../data/box";
import { amount, digits, have, R2 } from "../shared";
import { S } from "../state";
export { sentText } from "../data/config";
export { clashes, deptName, mates, msOf, partsOf, serKey, serName, untagged } from "../data/goods";
export { daysLeft, pace, paceMemo, sneed } from "../data/sales";
export {
  $,
  BNAME,
  clock,
  dname,
  inst,
  JANS,
  lword,
  neg,
  row,
  rtitle,
  rval,
  sign,
  UNITS,
  withZero,
  yen,
  ymd,
} from "../shared";

export const words1 = (t) =>
  (t ?? "")
    .split(" ")
    .map((x) => `<span class="nw">${x}</span>`)
    .join(" ");
S.dv = deliveries[0] ?? { house: "", day: "", lines: [] };
S.cur = 0;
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
S.split = null;
export const mk = (t, on = true) => (on ? `<span class="mk">${t}</span>` : t);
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
export const esc = (v) => v.replace(/[&<>"]/g, (c) => `&#${c.charCodeAt(0)};`);
export const LINKGO = document.createElement("button");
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
