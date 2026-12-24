// レジへ送る売価と、今回だけ安い原価。仕入れ・商品・ホーム・設定・レジの画面が使う
import { dkey, have } from "../shared";
import { S } from "../state";
import { deliveries } from "./box";
import { reg } from "./config";
import { all, saveItem } from "./goods";
import { days } from "./sales";
import type { Item, Stop } from "./types";

/** 打ち間違いらしい売価。空の売価は比べない */
export const priceStop = (
  was: number | null | undefined,
  now: number | null,
  cost: number,
): Stop | undefined => {
  if (now === null) return undefined;
  const why = now < cost ? ["売価が原価より安い"] : [];
  if (was && now >= was * 2) why.unshift(`売価が今の${Math.floor((now / was) * 10) / 10}倍`);
  if (was && now * 2 <= was) why.unshift("売価が今の半分以下");
  return why.length ? { why: why.join("。"), at: [was, now, cost] } : undefined;
};
/** 仕入れの中で売価を変える。変える前の売価は商品に残し、元に戻ったら忘れる */
export const setPrice = (i: Item, price: number | null): void => {
  const was = i.priceWas === undefined ? i.price : i.priceWas;
  saveItem(i, { price, priceWas: price === was ? undefined : was });
};

/** 新しい売価の値札がまだ */
const tagless = (i: Item) =>
  !!i.tagWait ||
  deliveries.some((d) => d.lines.some((l) => l.i === i && l.priceChoice === "change" && !l.tagged));
/** 今の売価が、まだレジに届いていない */
export const unsent = (i: Item): boolean => !i.clash && i.reg !== i.price && !tagless(i);
export function flush(): void {
  if (!reg.ok) return;
  for (const i of all()) if (unsent(i) && (i.price ?? 0) > 0) saveItem(i, { reg: i.price });
}
/** レジと違う売価を、どちらかに決める */
export function settleClash(i: Item, useReg: boolean): void {
  if (useReg) {
    saveItem(i, { price: i.clash, reg: i.clash, tagWait: have(i) > 0 });
    S.back = null;
  }
  saveItem(i, { clash: null });
}
/** 今回だけ安い原価で仕入れた数 */
export const onceN = (i: Item): number => i.once?.n ?? i.once?.l?.put ?? 0;
const soldAfter = (i: Item, day: number) =>
  days
    .filter((x) => x.y === 2026 && x.m * 100 + x.d > day)
    .flatMap((x) => x.bills.filter((b) => b.answer !== "order"))
    .flatMap((b) => b.lines.filter((l) => (b.item?.name ?? l.name) === i.name))
    .reduce((n, l) => n + l.n, 0);
/** 安く仕入れた分が、もう売り切れた */
export const onceDue = (i: Item): boolean =>
  !!i.once && onceN(i) > 0 && soldAfter(i, dkey(i.once.day)) >= onceN(i);
