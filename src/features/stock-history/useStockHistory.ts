// src/features/stock-history/useStockHistory.ts
//
// UI-06d 在庫の履歴の 2 つの読取り（履歴と、右の商品の今の在庫）。片方が失敗しても、もう片方は使える。
// 設計: docs/function-design/81-ui-stock-history.md UI-06d-D10

import { useQuery } from "@tanstack/react-query";

import { commands, type StockHistoryQuery } from "@/lib/bindings";
import { unwrapResult } from "@/lib/invoke";
import { queryKeys } from "@/lib/query-keys";

// どちらも staleTime: 0 で、画面に入るたびと、条件か商品が変わるたびに読み直す。queryFn が signal を読むと、
// 画面を離れたときに TanStack Query が読みかけの結果を捨てる（取り消した後に、前の一覧や在庫が届かない）。
export function useStockHistory(query: StockHistoryQuery) {
  return useQuery({
    queryKey: queryKeys.stockMovements.history(query),
    queryFn: async ({ signal }) => {
      const result = await unwrapResult(commands.listStockHistory(query), {
        source: "commands",
        cmd: "list_stock_history",
      });
      signal.throwIfAborted();
      return result;
    },
    staleTime: 0,
  });
}

export function useCurrentStock(productCode: string) {
  return useQuery({
    queryKey: queryKeys.stockMovements.currentStock(productCode),
    queryFn: async ({ signal }) => {
      const result = await unwrapResult(commands.getStockDetail(productCode), {
        source: "commands",
        cmd: "get_stock_detail",
      });
      signal.throwIfAborted();
      return result;
    },
    staleTime: 0,
  });
}
