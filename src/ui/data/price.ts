// レジへ送る売価と、今回だけ安い原価。仕入れ・商品・ホーム・設定・レジの画面が使う
import { dkey, have, yen } from "../shared";
import { S } from "../state";
import { reg } from "./config";
import { all, saveItem } from "./goods";
import { days } from "./sales";
import type { Item, Stop } from "./types";

/** 打ち間違いらしい売価。空の売価は比べない。0円からは倍率を出せないので、値で言う */
export const priceStop = (
  was: number | null | undefined,
  now: number | null,
  cost: number,
): Stop | undefined => {
  if (now === null) return undefined;
  const why = now < cost ? [`売価が原価の${yen(cost)}より安い`] : [];
  if (was === 0 && now > 0) why.unshift(`売価が0円から${yen(now)}に上がる`);
  if (was && now >= was * 2) why.unshift(`売価が今の${Math.floor((now / was) * 10) / 10}倍`);
  if (was && now * 2 <= was) why.unshift("売価が今の半分以下");
  return why.length ? { why: why.join("。"), at: [was, now, cost] } : undefined;
};

/** 止めないが、知らせる値下げ */
export const priceDown = (was: number | null | undefined, now: number | null, cost: number) =>
  now !== null && now < (was ?? 0) && !priceStop(was, now, cost) ? ["売価が下がる"] : [];

/** レジへ送れる。値札が済み、食い違いも残っていない。after は、これから決める分 */
const ready = (i: Item, after: Partial<Item> = {}) => {
  const { clash, tagWait } = { ...i, ...after };
  return !clash && !tagWait;
};
/** 今の売価が、まだレジに届いていない */
export const unsent = (i: Item): boolean => i.reg !== i.price && ready(i);
/** つながっていれば、レジの売価が今の売価と同じになる */
const reaches = (i: Item, after?: Partial<Item>) =>
  i.reg === i.price || (ready(i, after) && (i.price ?? 0) > 0);
/** 今、レジの売価が変わる。送る処理も、窓と結果の文も、これで決める */
export const sends = (i: Item, after?: Partial<Item>): boolean =>
  reg.ok && i.reg !== i.price && reaches(i, after);
export function flush(): void {
  for (const i of all()) if (sends(i)) saveItem(i, { reg: i.price });
}
/** レジの売価が、どの商品も今の売価と同じ */
export const matched = (): boolean => all().every((i) => i.reg === i.price);
/** レジの売価が、この商品の全部で今の売価に変わる。1 つでも送らない商品があれば、変わったと言わない */
export const allReach = (v: Item[], after?: Partial<Item>): boolean =>
  v.some((i) => i.reg !== i.price) && v.every((i) => reaches(i, after));
export const sentText = (v: Item[], one?: Item): string =>
  !allReach(v)
    ? ""
    : reg.ok
      ? `レジも${one ? `${one.price}円に` : ""}変わりました。`
      : "レジには、つながると届きます。";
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
