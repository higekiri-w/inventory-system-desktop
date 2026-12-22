// src/routes/inventory/history.tsx
//
// UI-06d 在庫の履歴 route。
// 設計: docs/function-design/81-ui-stock-history.md

import { createFileRoute } from "@tanstack/react-router";

import {
  StockHistoryPage,
  type StockHistoryPageProps,
} from "@/features/stock-history/StockHistoryPage";
import { stockHistorySearchSchema } from "@/features/stock-history/types";

export const Route = createFileRoute("/inventory/history")({
  validateSearch: stockHistorySearchSchema,
  component: RouteComponent,
});

function RouteComponent() {
  const search = Route.useSearch();
  const navigate = Route.useNavigate();

  const handleSearchChange: StockHistoryPageProps["onSearchChange"] = (updater, options) => {
    void navigate({ search: updater, ...options });
  };

  return <StockHistoryPage search={search} onSearchChange={handleSearchChange} />;
}
