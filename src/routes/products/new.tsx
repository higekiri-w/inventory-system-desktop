// src/routes/products/new.tsx

import { createFileRoute } from "@tanstack/react-router";
import { z } from "zod";

import { markReturnedFromReregister } from "@/features/backup-restore/RestoreMissingProducts";
import { ProductFormPage } from "@/features/products/ProductFormPage";
import { parseProductListSearchFromReturnTo } from "@/features/products/lib/return-to";

// 再登録の 3 つは番号なので文字列だけを受ける（数値として読める手書きの URL は捨てる。先頭の 0 を落とさない）
const searchSchema = z.object({
  returnTo: z.string().optional().catch(undefined),
  reregisterCode: z.string().optional().catch(undefined),
  reregisterInstore: z.string().optional().catch(undefined),
  reregisterJan: z.string().optional().catch(undefined),
});

export const Route = createFileRoute("/products/new")({
  validateSearch: searchSchema,
  component: RouteComponent,
});

function RouteComponent() {
  const search = Route.useSearch();
  const navigate = Route.useNavigate();

  return (
    <ProductFormPage
      mode="create"
      returnTo={search.returnTo}
      reregister={
        search.reregisterCode !== undefined && search.reregisterInstore !== undefined
          ? {
              productCode: search.reregisterCode,
              instoreCode: search.reregisterInstore,
              janCode: search.reregisterJan ?? null,
            }
          : undefined
      }
      onNavigateToMissingList={() => {
        // 最後の 1 品を登録し直した訪問で、一覧が「0 件」を出す（68 §68.4）
        markReturnedFromReregister();
        void navigate({ to: "/settings/backup" });
      }}
      onNavigateToList={(returnTo) => {
        void navigate({ to: "/products", search: parseProductListSearchFromReturnTo(returnTo) });
      }}
      onNavigateToProduct={(code, returnTo) => {
        void navigate({ to: "/products/$code/edit", params: { code }, search: { returnTo } });
      }}
    />
  );
}
