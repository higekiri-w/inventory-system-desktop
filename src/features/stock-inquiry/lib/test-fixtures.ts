// src/features/stock-inquiry/lib/test-fixtures.ts
//
// Vitest 用 factory。詳細（StockDetail）を生成する。商品と部門の factory は
// `@/features/products/lib/test-fixtures` にある。
// 設計: docs/function-design/58-ui-stock-inquiry.md §58.6

import type { StockDetail } from "@/lib/bindings";
import { makeMockProductWithRelations } from "@/features/products/lib/test-fixtures";

/** StockDetail の factory。product は named field（flatten ではない）。 */
export function makeMockStockDetail(overrides: Partial<StockDetail> = {}): StockDetail {
  return {
    product: makeMockProductWithRelations(),
    last_receiving_date: "2026-03-20",
    last_sale_date: "2026-03-22",
    ...overrides,
  };
}
