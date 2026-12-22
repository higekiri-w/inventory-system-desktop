// src/features/stock-history/types.ts
//
// UI-06d 在庫の履歴の URL search と、list_stock_history の条件への変換。
// 設計: docs/function-design/81-ui-stock-history.md §81.3

import { z } from "zod";

import { addDays } from "@/features/daily-sales/lib/date-nav";
import type { StockHistoryGroup, StockHistoryQuery, StockHistoryRow } from "@/lib/bindings";
import { utf16String } from "@/lib/utf16-string";

/** 「何があったか」の言葉（UI-06d-D2。分類は BIZ が決める） */
export const STOCK_HISTORY_GROUP_LABELS = {
  sold: "売れた",
  received: "仕入れた",
  returned: "返品・交換",
  disposed: "廃棄・破損",
  transferred: "詰め替え・切り分け",
  adjusted: "数を直した",
  stocktaken: "棚卸し",
  registered: "登録したときの数",
} as const satisfies Record<StockHistoryGroup, string>;

export const STOCK_HISTORY_GROUPS = Object.keys(STOCK_HISTORY_GROUP_LABELS) as StockHistoryGroup[];

export const STOCK_HISTORY_PERIOD_LABELS = {
  today: "今日",
  "7days": "7日",
  "30days": "30日",
  month: "月を選ぶ",
  all: "すべて",
} as const;

export type StockHistoryPeriod = keyof typeof STOCK_HISTORY_PERIOD_LABELS;

export const STOCK_HISTORY_PERIODS = Object.keys(
  STOCK_HISTORY_PERIOD_LABELS,
) as StockHistoryPeriod[];

const DEFAULT_PERIOD: StockHistoryPeriod = "30days";

/** 1 ページの行の数（BIZ の上限。UI-06d-D6） */
const PER_PAGE = 200;

/** 検索語の長さの上限（UTF-16 の数え方） */
const KEYWORD_MAX = 100;

/** 検索語を上限で切る。上限をまたぐ「𠮷」のような字は、片割れを残さず落とす */
export function cutKeyword(keyword: string): string {
  return keyword.length <= KEYWORD_MAX
    ? keyword
    : keyword.slice(0, KEYWORD_MAX).replace(/[\uD800-\uDBFF]$/, "");
}

export const stockHistorySearchSchema = z.object({
  q: utf16String({ max: KEYWORD_MAX }).optional().catch(undefined),
  kind: z.enum(STOCK_HISTORY_GROUPS).optional().catch(undefined),
  period: z.enum(STOCK_HISTORY_PERIODS).optional().catch(undefined),
  month: z
    .string()
    .regex(/^\d{4}-(0[1-9]|1[0-2])$/)
    .optional()
    .catch(undefined),
  product: utf16String({ min: 1 }).optional().catch(undefined),
  page: z.coerce.number().int().positive().optional().catch(undefined),
  // 変動と計数は別々に番号を振るので、種類と ID の組にする（UI-06d-D7）
  selected: z
    .string()
    .regex(/^(movement|count)-[1-9]\d*$/)
    .optional()
    .catch(undefined),
});

export type StockHistorySearch = z.output<typeof stockHistorySearchSchema>;

export interface NormalizedStockHistorySearch {
  q?: string;
  kind?: StockHistoryGroup;
  period: StockHistoryPeriod;
  month: string;
  product?: string;
  page: number;
  /** 期間で「すべて」を選べるか（商品か検索語があるときだけ） */
  canReadAll: boolean;
}

export function normalizeStockHistorySearch(
  search: StockHistorySearch,
  today: string,
): NormalizedStockHistorySearch {
  const q = search.q?.trim() ? search.q.trim() : undefined;
  const canReadAll = q !== undefined || search.product !== undefined;
  const period = search.period ?? DEFAULT_PERIOD;
  return {
    q,
    kind: search.kind,
    period: period === "all" && !canReadAll ? DEFAULT_PERIOD : period,
    month: search.month ?? today.slice(0, 7),
    product: search.product,
    page: search.page ?? 1,
    canReadAll,
  };
}

export function isDefaultFilter(search: NormalizedStockHistorySearch): boolean {
  return (
    search.q === undefined &&
    search.kind === undefined &&
    search.product === undefined &&
    search.period === DEFAULT_PERIOD
  );
}

/** 今日を含む期間は、始まりだけを決める（先の日付で入れた記録も見せる） */
function periodRange(
  { period, month }: NormalizedStockHistorySearch,
  today: string,
): Pick<StockHistoryQuery, "date_from" | "date_to"> {
  switch (period) {
    case "today":
      return { date_from: today, date_to: null };
    case "7days":
      return { date_from: addDays(today, -6), date_to: null };
    case "30days":
      return { date_from: addDays(today, -29), date_to: null };
    case "month": {
      const [year, monthNumber] = month.split("-").map(Number);
      const lastDay = new Date(year, monthNumber, 0).getDate();
      return { date_from: `${month}-01`, date_to: `${month}-${String(lastDay)}` };
    }
    case "all":
      return { date_from: null, date_to: null };
  }
}

export function toStockHistoryQuery(
  search: NormalizedStockHistorySearch,
  today: string,
): StockHistoryQuery {
  return {
    product_code: search.product ?? null,
    keyword: search.q ?? null,
    ...periodRange(search, today),
    group: search.kind ?? null,
    page: search.page,
    per_page: PER_PAGE,
  };
}

/** 行の印（URL の selected と同じ形） */
export function stockHistoryRowId({ item }: StockHistoryRow): string {
  return `${item.kind}-${String(item.movement?.id ?? item.count?.id)}`;
}

/** `12月22日`。今年でない日には年を付ける */
export function formatHistoryDay(date: string, today: string): string {
  const [year, month, day] = date.split("-").map(Number);
  const monthDay = `${String(month)}月${String(day)}日`;
  return date.slice(0, 4) === today.slice(0, 4) ? monthDay : `${String(year)}年${monthDay}`;
}
