// @vitest-environment happy-dom
// 在庫の履歴（REQ-303・REQ-208、56 の UI-HIST-D1〜D7）
import { expect, it } from "vitest";
import type { StockHistoryGroup, StockHistoryRow } from "../../lib/bindings";
import { todayText } from "../data/hist";

/** 裏側の 1 行。数える物（数を直した・棚卸しで数えた）は、増減を持たない */
const row = (
  group: StockHistoryGroup,
  n: number,
  stock_unit: StockHistoryRow["stock_unit"] = "ball",
): StockHistoryRow => {
  const count = group === "adjusted" || group === "stocktaken";
  return {
    ...{ group, product_code: "P1", product_name: "糸", stock_unit },
    item: {
      ...{ kind: count ? "count" : "movement", business_date: "2026-12-28", saved_at: "" },
      movement: count
        ? null
        : {
            ...{
              id: 1,
              product_code: "P1",
              movement_type: "receiving",
              quantity: n,
              stock_after: 0,
            },
            ...{ reference_type: null, reference_id: null, source: null, note: null },
            created_at: "",
          },
      count: count ? { id: 1, count_value: n, stock_unit, stocktake_id: null, source: null } : null,
    },
  };
};

it.each<[string, StockHistoryRow[]]>([
  ["今日、2玉届いて、1玉捨てました。", [row("disposed", -1), row("received", 2)]],
  ["今日、5玉届きました。", [row("received", 2), row("received", 3)]],
  ["今日、3玉捨てました。", [row("disposed", -1), row("disposed", -2)]],
  // cm の整数のまま足してから直す（0.1m と 0.2m は、小数で足すと 0.30000000000000004m）
  [
    "今日、0.3m届いて、1.5m捨てました。",
    [row("received", 10, "m"), row("received", 20, "m"), row("disposed", -150, "m")],
  ],
  // 文にするのは、届いた分と捨てた分だけ
  ["", [row("adjusted", 5), row("stocktaken", 5), row("transferred", -1), row("registered", 2)]],
  ["", []],
])("REQ-303 / UI-HIST-D7: 今日の出入りの文「%s」", (text, rows) => {
  expect(todayText(rows)).toBe(text);
});
