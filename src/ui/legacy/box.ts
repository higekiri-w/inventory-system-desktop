// @ts-nocheck 移した先と、ホーム・商品・棚卸しがまだ使う文字列の版。集めるときに消す
import { newBox, onceDue, onceN, unsent } from "../box";
import { all } from "../data/goods";
import { S } from "../state";
import { $ } from "./base";
import { kadd } from "./bulk";
export * from "../box";

const cap = (t, v, cls = "") => `<span class="n ${cls}"><span class="cap">${t}</span>${v}</span>`;
export const pair = (a, b, before, after) =>
  a === b
    ? `${a}`
    : `${cap(before, a, "from")}<span class="ar" aria-hidden="true">→</span>${cap(after, b)}`;
export const onceRows = () =>
  (S.onceBack
    ? `<li><div class="what"><b>${S.onceBack.i.name}の原価</b><p>いつもの${S.onceBack.i.cost}円に戻しました。</p></div><button class="plain" data-once="undo">取り消す</button></li>`
    : "") +
  all()
    .filter(onceDue)
    .map(
      (i) =>
        `<li><div class="what"><b>${i.name}の原価</b><p>安く仕入れた${onceN(i)}${i.unit}が売れました。<br>今 ${i.cost}円、いつも ${i.once.cost}円</p></div><button class="plain" data-once="${i.name}">${i.once.cost}円に戻す</button></li>`,
    )
    .join("");
export const regRow = (i) =>
  i.clash
    ? []
    : [
        [
          "レジの売価",
          i.reg === i.price
            ? `${i.reg}円`
            : i.reg
              ? unsent(i)
                ? `<span class="ng">${i.reg}円のまま</span>`
                : `${i.reg}円のまま`
              : `<span class="ng">まだない</span>`,
        ],
      ];

export function init() {
  $("bnew").addEventListener("click", () => kadd(S.dv));
  $("bnewbox").addEventListener("click", newBox);
}
