import { createFileRoute } from "@tanstack/react-router";
import { z } from "zod";

import { ProductImportPage } from "@/features/products/ProductImportPage";

// 「復元の後に直す品」の一覧の「商品 CSV で入れ直す」から移ったときの品（68 §68.4、60 UI-01c-D19）。
// 商品キーは番号なので文字列だけを受ける（先頭の 0 を落とさない。products/new の再登録と同じ）
const searchSchema = z.object({
  fixJanCode: z.string().optional().catch(undefined),
  fixJanName: z.string().optional().catch(undefined),
});

export const Route = createFileRoute("/products/import")({
  validateSearch: searchSchema,
  component: RouteComponent,
});

function RouteComponent() {
  const search = Route.useSearch();
  return (
    <ProductImportPage
      fixJan={
        search.fixJanCode !== undefined && search.fixJanName !== undefined
          ? { productCode: search.fixJanCode, name: search.fixJanName }
          : undefined
      }
    />
  );
}
