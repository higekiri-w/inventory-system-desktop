// src/routes/products/new.tsx

import { createFileRoute } from "@tanstack/react-router";
import { z } from "zod";

import { markReturnedFromFix } from "@/features/backup-restore/RestoreMissingProducts";
import { ProductFormPage } from "@/features/products/ProductFormPage";
import { parseProductListSearchFromReturnTo } from "@/features/products/lib/return-to";

// 再登録の 2 つは番号なので文字列だけを受ける（数値として読める手書きの URL は捨てる。先頭の 0 を落とさない）。
// 欄に入れる値は search で受けない（画面が、この組の行を保存した一覧から読む。51 UI-01b-D27）
const searchSchema = z.object({
  returnTo: z.string().optional().catch(undefined),
  reregisterCode: z.string().optional().catch(undefined),
  reregisterInstore: z.string().optional().catch(undefined),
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
      // 別の組で開き直したら、前の組の値を残さない
      key={`${search.reregisterCode ?? ""}/${search.reregisterInstore ?? ""}`}
      mode="create"
      returnTo={search.returnTo}
      reregister={
        search.reregisterCode !== undefined && search.reregisterInstore !== undefined
          ? { productCode: search.reregisterCode, instoreCode: search.reregisterInstore }
          : undefined
      }
      onNavigateToMissingList={() => {
        // 最後の 1 品を登録し直した訪問で、一覧が「0 件」を出す（68 §68.4）
        markReturnedFromFix();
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
