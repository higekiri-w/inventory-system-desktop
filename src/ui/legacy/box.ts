// @ts-nocheck 下絵のまま。使う組（home・goods・take・hist）が JSX に替わったら消す
import { boxlist, brows, newBox, resetBox } from "../box";
import type { Item } from "../data/types";
import { deliveries } from "../data/box";
import { reg } from "../data/config";
import { all, saveItem } from "../data/goods";
import { days } from "../data/sales";
import { dkey, have } from "../shared";
import { S } from "../state";
import { $ } from "./base";
import { kadd } from "./bulk";
export {
  boxfoot,
  boxlist,
  brows,
  dnow,
  ended,
  moves,
  open,
  openBox,
  paint,
  pending,
  resetBox,
  select,
  waits,
} from "../box";

S.result = null;
S.bgone = null;
export const cap = (t, v, cls = "") =>
  `<span class="n ${cls}"><span class="cap">${t}</span>${v}</span>`;
export const pair = (a, b, before, after) =>
  a === b
    ? `${a}`
    : `${cap(before, a, "from")}<span class="ar" aria-hidden="true">→</span>${cap(after, b)}`;
export const tagless = (i) =>
  i.tagWait ||
  deliveries.some((d) => d.lines.some((l) => l.i === i && l.priceChoice === "change" && !l.tagged));
export const unsent = (i: Item): boolean => !i.clash && i.reg !== i.price && !tagless(i);
export const onceN = (i: Item): number => i.once.n ?? i.once.l.put;
export const onceSold = (i) =>
  days
    .filter((x) => x.y === 2026 && x.m * 100 + x.d > dkey(i.once.day))
    .reduce(
      (n, x) =>
        n +
        x.bills.reduce(
          (a, b) =>
            a +
            b.lines.reduce(
              (c, l) => c + ((b.item?.name ?? l.name) === i.name && b.answer !== "order" ? l.n : 0),
              0,
            ),
          0,
        ),
      0,
    );
export const onceDue = (i: Item): boolean => i.once && onceN(i) > 0 && onceSold(i) >= onceN(i);
S.onceBack = null;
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
export const flush = (): void => {
  if (reg.ok)
    all()
      .filter((i) => unsent(i) && i.price > 0)
      .forEach((i) => {
        saveItem(i, { reg: i.price });
      });
};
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
export const settleClash = (i: Item, useReg: boolean): void => {
  if (useReg) {
    saveItem(i, { price: i.clash, reg: i.clash, tagWait: have(i) > 0 });
    S.back = null;
  }
  saveItem(i, { clash: null });
};

/** バックアップから戻した後。開いていた仕入れがもう無ければ、替える */
export function forget(): void {
  if (deliveries.includes(S.dv)) return;
  resetBox();
  brows();
}
/** この画面へ移ってきたとき */
export function arrive(t: HTMLElement): void {
  S.bgone = null;
  boxlist();
  $("bnewbox").focus();
}

export function init() {
  $("bnew").addEventListener("click", () => kadd(S.dv));
  $("bnewbox").addEventListener("click", newBox);
}
