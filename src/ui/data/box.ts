// 仕入れの記録
import { R2, dkey, have } from "../shared";
import { SCENE } from "../state";
import { moveStock, product } from "./goods";
import type { Delivery, Item, Line, Received } from "./types";

export const ln = (i: Item, arrived: number | null, o: Partial<Line> = {}): Line => ({
  i,
  arrived,
  slip: null,
  put: 0,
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
  wait(name, n, { put: n, log: [a, a + n], ...o });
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

/** 途中の仕入れを残す。商品が 1 つも無ければ一覧から外す。相手を選んだだけの仕入れは残らない */
export const keepDelivery = (d: Delivery) => {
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
/** 在庫に入れる。n は 1 行ずつの入れる数 */
export const receive = (d: Delivery, rows: { l: Line; n: number }[]): Received[] =>
  rows.map(({ l, n }) => {
    const a = have(l.i);
    moveStock(l.i, { w: "今日 仕入れた", n, d, l });
    const b = have(l.i);
    l.i.draft = false;
    l.log = [a, b];
    l.put = R2(l.put + n);
    return { name: l.i.name, a, b };
  });
