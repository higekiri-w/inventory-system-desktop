// 棚卸しの記録
import { R2, have } from "../shared";
import { everything, items, more, moveStock, saveItem } from "./goods";
import type { Item, Stop } from "./types";

// 途中まで数えた見本
const prev = [2, 3, 4, 2, 0, null, 5, 3, 2, 6, 2, 9, 10, 6, 20, 2, 8];
everything().forEach((i, k) => {
  i.prev = prev[k];
});
if (items.length) {
  Object.assign(more[0], { count: 4, app: 4, day: "12月21日" });
  Object.assign(more[2], {
    count: 6,
    app: 6,
    day: "12月21日",
    again: "数えた日に、1本売れています。",
  });
  Object.assign(more[5], { count: 12, app: 12, day: "12月21日" });
}

/** アプリに在庫が残っているのに「在庫なし」 */
export const zeroStop = (i: Item): Stop | undefined =>
  have(i) > 0 ? { why: `アプリでは、まだ${have(i)}${i.unit}あります`, at: [have(i)] } : undefined;

let counts = 0;
/** 数えた数を残し、在庫をその数に合わせる。app は、数えた時のアプリの数 */
export const saveCount = (i: Item, count: number, app: number) => {
  const n = R2(count - have(i));
  saveItem(i, { app, count, day: "今日", again: "", countId: ++counts });
  if (n) moveStock(i, { w: "今日 棚卸しで数えた", n });
};
/** 「まだ数えていない」に戻す */
export const forgetCount = (i: Item) => {
  saveItem(i, { count: null, app: null, day: "", again: "" });
};
