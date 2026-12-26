// 棚卸しの記録
import { R2, have } from "../shared";
import { moveStock, saveItem } from "./goods";
import type { Item, Stop } from "./types";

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
