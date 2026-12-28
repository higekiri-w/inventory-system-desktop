// 在庫の履歴を読む所と、行の形（UI-HIST-D1〜D7）
import type { StockHistoryRow } from "../../lib/bindings";
import { UNIT } from "./goods";

/** 裏側の整数を、画面の数に。m の商品は cm で来る */
const shownIn = (unit: StockHistoryRow["stock_unit"], n: number) => (unit === "m" ? n / 100 : n);

/** 1 商品の、今日の `list_stock_history` の行を受けて「今日、2玉届いて、1玉捨てました。」を返す。届いた分も捨てた分も無ければ空の字（UI-HIST-D7） */
export function todayText(rows: StockHistoryRow[]): string {
  const sum = (group: StockHistoryRow["group"]) => {
    const v = rows.filter((r) => r.group === group);
    const n = v.reduce((a, r) => a + Math.abs(r.item.movement?.quantity ?? 0), 0);
    return n ? `${shownIn(v[0].stock_unit, n)}${UNIT[v[0].stock_unit]}` : "";
  };
  const [got, lost] = [sum("received"), sum("disposed")];
  if (!got && !lost) return "";
  return `今日、${got && `${got}届${lost ? "いて、" : "きました。"}`}${lost && `${lost}捨てました。`}`;
}
