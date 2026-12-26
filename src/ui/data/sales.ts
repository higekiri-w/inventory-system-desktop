// 会計と日報の記録
import { have } from "../shared";
import { all, moveStock, unmove } from "./goods";
import type { Bill, Day, Item, Move } from "./types";

export const bills: Bill[] = [];
export const today: Day = { y: 2026, m: 12, d: 22, bills, printed: null };
export const past: Day[] = [];
export const days = [today];

/** 会計の 1 件を直す。画面は会計へ直接書かず、いつもここを通す */
const saveBill = (b: Bill, v: Partial<Bill>) => {
  Object.assign(b, v);
};
/** 会計の確かめに答える。答えを替えたら、前の答えで動かした在庫を戻してから動かす */
export function settle(b: Bill, answer: string | null, item?: Item) {
  if (b.moved) {
    const { i, n, ms } = b.moved;
    i.base += n;
    i.moves = i.moves.filter((m) => !ms.includes(m));
  }
  const hit = answer === "item" ? (item ?? null) : null;
  saveBill(b, { moved: null, answer, item: hit, shelf: undefined });
  const i =
    hit ??
    (b.ask === "short" && answer === "shop" ? all().find((x) => x.name === b.lines[0].name) : null);
  if (!i) return;
  const n = b.lines[0].n;
  const m: Move = { w: "今日 売れた", n: -n };
  moveStock(i, m);
  saveBill(b, { moved: { i, n, ms: [m] } });
}
/** 売れた事実は動かさず、棚で見た数に在庫を合わせる */
export function shelve(b: Bill, shelf: number) {
  if (!b.moved) return;
  const { i, n, ms } = b.moved;
  const m: Move = { w: "今日 棚の数に合わせた", n: shelf - have(i) };
  if (m.n) moveStock(i, m);
  saveBill(b, { moved: { i, n: n - m.n, ms: [...ms, m] }, shelf });
}
/** 戻った商品を、売り物にしない */
export function spoil(b: Bill, i: Item, n: number) {
  const m: Move = { w: "今日 廃棄・破損", n };
  moveStock(i, m);
  saveBill(b, { spoil: { i, m } });
}
export function unspoil(b: Bill) {
  if (b.spoil) unmove([[b.spoil.i, b.spoil.m]]);
  saveBill(b, { spoil: null });
}
/** 商品の名を直したら、前の会計の行も同じ商品のまま続ける */
export const renameSold = (was: string, name: string) => {
  for (const x of days)
    for (const b of x.bills) for (const l of b.lines) if (l.name === was) l.name = name;
};

/** 日報を刷った時刻と、刷った中身。月の紙は「年-月」で持つ */
export const monthPrinted: Partial<Record<string, Day["printed"]>> = {};
export const savePrinted = (at: string, x: Day, body: string) => {
  x.printed = { at, body };
};
export const saveMonthPrinted = (at: string, month: string) => {
  monthPrinted[month] = { at };
};

/** 売れ方: この 3 か月に売れた数。知らせる数のおすすめは、2 週間ぶん */
export const paceMemo = new Map<string, number>();
export const pace = (i: Item) => {
  const known = paceMemo.get(i.name);
  if (known !== undefined) return known;
  const from = new Date(2026, 8, 23);
  const n = days
    .filter((x) => new Date(x.y, x.m - 1, x.d) >= from)
    .flatMap((x) => x.bills)
    .flatMap((b) => b.lines)
    .reduce((sum, l) => sum + (l.name === i.name ? l.n : 0), 0);
  paceMemo.set(i.name, n);
  return n;
};
export const daysLeft = (i: Item) => (pace(i) ? Math.floor((have(i) / pace(i)) * 90) : Infinity);
/** 店主が会計で確かめること */
export const sneed = (b: Bill) =>
  b.ask === "unknown" && !(b.answer === "order" || b.answer === "other" || b.item)
    ? "商品が不明"
    : b.ask === "short" && !b.answer
      ? "在庫と合わない"
      : b.ask === "short" && b.answer === "shop" && b.shelf === undefined
        ? "棚の数を見る"
        : "";
