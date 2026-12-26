import { deliveries, ln } from "../../data/box";
import { product } from "../../data/goods";
import type { Delivery, Line } from "../../data/types";
import { SCENE } from "../../state";

// 見本。slip は伝票の数で、届いた数と違うときだけ持つ。put は在庫に入れた数、log は入れたときの前後
const wait = (name: string, n: number, o?: Partial<Line>) => ln(product(name), n, o);
const put = (name: string, n: number, a: number, o?: Partial<Line>) =>
  wait(name, n, { put: n, added: n, log: [a, a + n], ...o });
const list: Delivery[] =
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

deliveries.push(...list);
