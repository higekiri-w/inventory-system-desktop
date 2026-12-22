// UI-06d 在庫の履歴の URL search（81 §81.3、DSR-15）

import { defaultParseSearch, defaultStringifySearch } from "@tanstack/react-router";
import { describe, expect, it } from "vitest";

import {
  cutKeyword,
  formatHistoryDay,
  normalizeStockHistorySearch,
  stockHistorySearchSchema,
  toStockHistoryQuery,
} from "./types";

const TODAY = "2026-12-22";

function normalize(raw: Record<string, unknown>) {
  return normalizeStockHistorySearch(stockHistorySearchSchema.parse(raw), TODAY);
}

describe("stock-history search (UI-06d / REQ-303)", () => {
  it("stock-history search: 不正な値は既定に戻り、数字だけの検索語と商品コードは文字のまま往復する", () => {
    expect(
      stockHistorySearchSchema.parse({
        q: 123,
        kind: "sale_auto",
        period: "year",
        month: "2026-13",
        product: "",
        page: "0",
        selected: "42",
      }),
    ).toEqual({
      q: undefined,
      kind: undefined,
      period: undefined,
      month: undefined,
      product: undefined,
      page: undefined,
      selected: undefined,
    });
    expect(normalize({})).toEqual({
      q: undefined,
      kind: undefined,
      period: "30days",
      month: "2026-12",
      product: undefined,
      page: 1,
      canReadAll: false,
    });
    for (const selected of ["movement-0", "sale-1", "count-7x", "movement-"]) {
      expect(stockHistorySearchSchema.parse({ selected }).selected).toBeUndefined();
    }

    const search = {
      q: "4900000000017",
      kind: "stocktaken",
      period: "month",
      month: "2026-02",
      product: "0012",
      page: 12,
      selected: "movement-42",
    };
    expect(
      stockHistorySearchSchema.parse(defaultParseSearch(defaultStringifySearch(search))),
    ).toEqual(search);
  });

  it("UI-06d: 検索語は先頭の 100 字で切り、2 つで 1 字の片割れを残さない", () => {
    expect(cutKeyword("あ".repeat(100))).toBe("あ".repeat(100));
    expect(cutKeyword("あ".repeat(101))).toBe("あ".repeat(100));
    // 「𠮷」は UTF-16 で 2 つ分
    expect(cutKeyword(`${"あ".repeat(98)}𠮷い`)).toBe(`${"あ".repeat(98)}𠮷`);
    expect(cutKeyword(`${"あ".repeat(99)}𠮷`)).toBe("あ".repeat(99));
    // 切った後の字は、URL の schema を必ず通る
    expect(stockHistorySearchSchema.parse({ q: cutKeyword("あ".repeat(101)) }).q).toHaveLength(100);
    expect(stockHistorySearchSchema.parse({ q: "あ".repeat(101) }).q).toBeUndefined();
  });

  it("UI-06d: 期間の「すべて」は商品か検索語があるときだけ効き、空白だけの検索語は無いのと同じ", () => {
    expect(normalize({ period: "all" })).toMatchObject({ period: "30days", canReadAll: false });
    expect(normalize({ period: "all", q: " 　" })).toMatchObject({
      q: undefined,
      period: "30days",
    });
    expect(normalize({ period: "all", q: "毛糸" })).toMatchObject({ period: "all" });
    expect(normalize({ period: "all", product: "P-1" })).toMatchObject({ period: "all" });
  });

  it("UI-06d / AC1: 期間は今日を含めて数え、終わりを切るのは月を選んだときだけ", () => {
    const range = (raw: Record<string, unknown>) => {
      const { date_from, date_to } = toStockHistoryQuery(normalize(raw), TODAY);
      return [date_from, date_to];
    };
    expect(range({ period: "today" })).toEqual(["2026-12-22", null]);
    expect(range({ period: "7days" })).toEqual(["2026-12-16", null]);
    expect(range({})).toEqual(["2026-11-23", null]);
    expect(range({ period: "month" })).toEqual(["2026-12-01", "2026-12-31"]);
    expect(range({ period: "month", month: "2024-02" })).toEqual(["2024-02-01", "2024-02-29"]);
    expect(range({ period: "all", q: "毛糸" })).toEqual([null, null]);
  });

  it("UI-06d: 日は「12月22日」、今年でない日には年を付ける", () => {
    expect(formatHistoryDay("2026-01-05", TODAY)).toBe("1月5日");
    expect(formatHistoryDay("2025-12-22", TODAY)).toBe("2025年12月22日");
    expect(formatHistoryDay("2027-01-05", TODAY)).toBe("2027年1月5日");
  });
});
