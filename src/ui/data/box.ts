// 仕入れの記録
import { R2, dkey, have } from "../shared";
import { SCENE } from "../state";
import { moveStock, product, saveItem } from "./goods";
import { lateCut } from "./regist";
import type { Change, Delivery, Item, Line, Received } from "./types";

export const ln = (i: Item, arrived: number | null, o: Partial<Line> = {}): Line => ({
  i,
  arrived,
  slip: null,
  put: 0,
  added: 0,
  choice: null,
  settled: false,
  oldCost: null,
  priceChoice: null,
  tagged: false,
  log: null,
  ...o,
});
// 見本。slip は伝票の数で、届いた数と違うときだけ持つ。put は在庫に入れた数、log は入れたときの前後
const wait = (name: string, n: number, o?: Partial<Line>) => ln(product(name), n, o);
const put = (name: string, n: number, a: number, o?: Partial<Line>) =>
  wait(name, n, { put: n, added: n, log: [a, a + n], ...o });
export const deliveries: Delivery[] =
  SCENE === "empty"
    ? []
    : [
        {
          house: "みどり糸店",
          day: "12月22日",
          lines: [
            wait("コットン糸 赤", 2, { slip: 3 }),
            wait("コットン糸 青", 4, { slip: 3 }),
            wait("コットン糸 白", 3),
            wait("ファスナー 20cm 紺", 10, { oldCost: 90 }),
          ],
        },
        { house: "みどり糸店", day: "12月21日", lines: [put("Dカン 15mm 10個入り", 3, 0)] },
        {
          house: "さくら手芸",
          day: "12月19日",
          lines: [
            put("綿テープ 2cm 生成り", 5, 3, { slip: 6, choice: "slip" }),
            put("丸ゴム 黒", 10, 2),
          ],
        },
        {
          house: "みどり糸店",
          day: "12月10日",
          old: true,
          lines: [put("かぎ針 3号", 3, 2), put("コットン糸 白", 3, 3)],
        },
        { house: "ひかり産業", day: "12月4日", old: true, lines: [put("丸ゴム 黒", 5, 1)] },
        {
          house: "さくら手芸",
          day: "11月28日",
          old: true,
          lines: [
            put("綿テープ 2cm 生成り", 5, 0),
            put("ファスナー 20cm 白", 5, 3),
            put("かぎ針 5号", 2, 0),
          ],
        },
      ];

// ---- 数の決まり
export const short = (l: Line): number =>
  l.slip !== null && l.arrived !== null && l.arrived < l.slip ? R2(l.slip - l.arrived) : 0;
export const over = (l: Line): number =>
  l.slip !== null && l.arrived !== null && l.arrived > l.slip ? R2(l.arrived - l.slip) : 0;
/** 在庫に入れてよい数。余りは、買い取ると決めるまで入れない */
export const target = (l: Line): number =>
  l.arrived === null ? l.put : over(l) && l.choice !== "buy" ? (l.slip ?? 0) : l.arrived;
export const pending = (l: Line): number => R2(target(l) - l.put);
export const moves = (d: Delivery) => d.lines.filter((l) => pending(l) !== 0);
/** 問屋の年内の境より後に届いた分は、伝票の日付が境までかを聞く。境が変わると、聞き直す */
export const yearOf = (d: Delivery) => {
  const cut = lateCut(d.house);
  return {
    cut,
    asks: cut < 31 && dkey(d.day) > 1200 + cut,
    v: d.year?.[0] === cut ? d.year[1] : undefined,
  };
};
/** 届いた日か、その後に数えた商品は、これから足す分をもう数えたかを聞く。at が変わると、聞き直す */
export const countOf = (d: Delivery, l: Line) => {
  const { count, countId, day } = l.i;
  const at = [l.put, target(l), countId].join("|");
  const asks =
    pending(l) > 0 && count !== null && dkey(day.replace("今日", "12月22日")) >= dkey(d.day);
  return { asks, at, v: asks && l.counted?.[0] === at ? l.counted[1] : undefined };
};
/** 在庫に足す数。もう数えた分は足さず、減らすときは前に足した分までにする */
export const adds = (d: Delivery, l: Line) =>
  countOf(d, l).v === "yes" ? 0 : Math.max(pending(l), -l.added);
/** この行の売価。値札を替えるまでは、打った売価 */
export const priceOf = (l: Line) => (l.price === undefined ? l.i.price : l.price);
/** 仕入れで変える前の売価 */
const priceWas = (i: Item) => (i.priceWas === undefined ? i.price : i.priceWas);
/** 値札を替えた。仕入れで商品の売価を変えるのは、ここだけ。入れ終えた行の売価は窓で確かめたので、次の仕入れでは比べない */
export const saveTag = (l: Line) => {
  const { i } = l;
  const price = priceOf(l);
  const was = priceWas(i);
  const wait = !l.put || pending(l) !== 0;
  saveItem(i, {
    price,
    tagWait: false,
    ...(wait && { priceWas: was === price ? undefined : was }),
  });
  saveLine(l, { price: undefined, tagged: true });
};
/** 在庫に入れる商品 */
export const incoming = (d: Delivery) => {
  const year = yearOf(d);
  return moves(d).map((l) => ({
    who: l,
    no: l.i.no,
    was: { have: have(l.i), price: priceWas(l.i) },
    to: {
      n: pending(l),
      add: adds(d, l),
      counted: countOf(d, l).v,
      price: priceOf(l),
      cost: l.i.cost,
      inYear: year.asks && year.v ? year.v === "yes" : l.inYear,
    },
  })) satisfies Change<Line>[];
};

/** 途中の仕入れを残す。商品が 1 つも無ければ一覧から外す。相手を選んだだけの仕入れは残らない */
const keepDelivery = (d: Delivery) => {
  const k = deliveries.indexOf(d);
  if (d.lines.length && k < 0) deliveries.unshift(d);
  if (!d.lines.length && k >= 0) deliveries.splice(k, 1);
};
export const removeDelivery = (d: Delivery) => {
  const at = deliveries.indexOf(d);
  deliveries.splice(at, 1);
  return at;
};
export const restoreDelivery = (d: Delivery, at: number) => {
  deliveries.splice(at, 0, d);
};
/** 届いた日の順の所へ戻す */
export const insertDelivery = (d: Delivery) => {
  deliveries.unshift(d);
  deliveries.sort((a, b) => dkey(b.day) - dkey(a.day));
};
export const saveDelivery = (d: Delivery, v: Partial<Delivery>) => {
  Object.assign(d, v);
};
/** 行を足し、足した行の番号を返す */
export const addLine = (d: Delivery, l: Line) => {
  d.lines.push(l);
  keepDelivery(d);
  return d.lines.length - 1;
};
export const dropLine = (d: Delivery, k: number) => {
  d.lines.splice(k, 1);
  keepDelivery(d);
};
/** 仕入れの 1 行を直す。画面は行へ直接書かず、いつもここを通す */
export const saveLine = (l: Line, v: Partial<Line>) => {
  Object.assign(l, v);
};
/** 在庫に入れる。取り消す関数も返す */
export const receive = (d: Delivery, list: ReturnType<typeof incoming>) => {
  const was = list.map(({ who: { i, put, added, log, inYear } }) => {
    const { draft, base, moves, priceWas } = i;
    return { line: { put, added, log, inYear }, item: { draft, base, moves, priceWas } };
  });
  const done = list.map(({ who: l, to: { n, add, inYear } }): Received => {
    const a = have(l.i);
    moveStock(l.i, { w: "今日 仕入れた", n: add, got: n, d, l });
    const b = have(l.i);
    Object.assign(l.i, { draft: false, priceWas: undefined });
    const put = R2(l.put + n);
    saveLine(l, { put, added: R2(l.added + add), log: [a, b], counted: undefined, inYear });
    return { name: l.i.name, a, b };
  });
  const undo = () => {
    list.forEach(({ who: l }, k) => {
      saveLine(l, was[k].line);
      Object.assign(l.i, was[k].item);
    });
  };
  return { done, undo };
};
