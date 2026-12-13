// src/features/products/hooks/useRestoredPrevious.ts
//
// 51 §7.5 Create 2a（UI-01b-D27）: 復元の後の再登録は、復元の前の値の 1 組（43 §43.9 の `previous`）を
// 保存した一覧から開くたびに読み、欄に入れた状態で開く。値は route の search で受けない。

import { useEffect, useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";

import { parseRestoreMissingProducts } from "@/features/backup-restore/RestoreMissingProducts";
import { commands } from "@/lib/bindings";
import { unwrapResult } from "@/lib/invoke";
import { queryKeys } from "@/lib/query-keys";
import { formatCostInput, formatQuantityInput } from "@/lib/unit-quantity";
import { createProductFormDefaults, type ProductFormValues } from "../lib/product-form-request";
import type { UseProductFormOptionsResult } from "./useProductFormOptions";

export function useRestoredPrevious(
  reregister: { productCode: string; instoreCode: string } | undefined,
  options: UseProductFormOptionsResult,
  /** 復元の前の値を、読込み値として form に入れる（1 回だけ呼ぶ） */
  apply: (values: ProductFormValues) => void,
) {
  // 開くたびに読む（前の読取りの結果を使い回さない）
  const query = useQuery({
    queryKey: queryKeys.productForm.restoreMissingList(),
    queryFn: () =>
      unwrapResult(commands.getSettings(), { source: "commands", cmd: "get_settings" }),
    enabled: reregister !== undefined,
    staleTime: 0,
    refetchOnMount: "always",
    gcTime: 0,
    retry: 0,
  });
  // 43 §43.9 の行の形の決まりに合わない一覧は null（読取りの失敗。既定の値で黙って開かない）
  const rows = useMemo(
    // 直前の画面のキャッシュを初期値にしない。再取得失敗時も古い値を入れない。
    () =>
      query.isFetchedAfterMount && query.isSuccess
        ? parseRestoreMissingProducts(query.data)
        : undefined,
    [query.isFetchedAfterMount, query.isSuccess, query.data],
  );
  // search の組に当たる行の 1 組（行が無い・値が無ければ通常の新規と同じ初期値で開く）
  const previous =
    rows?.find(
      (row) =>
        row.product_code === reregister?.productCode && row.instore_code === reregister.instoreCode,
    )?.previous ?? null;
  // 値は、部門・取引先の候補がそろってから 1 回だけ入れる（読み直しで利用者の入力を上書きしない）
  const [applied, setApplied] = useState(false);
  // 前の名前が今の候補に無い部門と、利用者がまだ選んでいない取引先
  const [missingDepartmentName, setMissingDepartmentName] = useState<string | null>(null);
  const [supplierPending, setSupplierPending] = useState(false);
  const { departments, departmentsQuery, suppliersQuery } = options;
  // 再取得が終わるまで待ち、失敗時に残る古い同名の取引先を選ばない。
  const isLoading = departmentsQuery.isLoading || suppliersQuery.isFetching;
  const suppliers = suppliersQuery.isSuccess ? options.suppliers : undefined;
  useEffect(() => {
    if (previous === null || applied || isLoading) return;
    // 名前で今の候補を引く（ID は戻したデータで別の物を指しうる）。無ければ未選択で開く（別の値に寄せない。D-127）
    const department = departments.find((candidate) => candidate.name === previous.department_name);
    const supplier = suppliers?.find((candidate) => candidate.name === previous.supplier_name);
    apply({
      ...createProductFormDefaults,
      janCode: previous.jan_code ?? "",
      name: previous.name,
      departmentId: department?.id ?? null,
      sellingPrice: String(previous.selling_price),
      costPrice: formatCostInput(previous.cost_price_centi),
      taxRate: previous.tax_rate,
      stockUnit: previous.stock_unit,
      // 負の数もそのまま入れる（0 に寄せない。0 以上に直すまで検証が保存を止める）
      initialStock: formatQuantityInput(previous.stock_quantity, previous.stock_unit),
      makerCode: previous.maker_code ?? "",
      supplierId: supplier?.id ?? null,
      posStockSync: previous.pos_stock_sync,
    });
    setMissingDepartmentName(department === undefined ? previous.department_name : null);
    setSupplierPending(previous.supplier_name !== null && supplier === undefined);
    setApplied(true);
  }, [previous, applied, isLoading, departments, suppliers, apply]);

  return {
    previous,
    /** 一覧を読んでいる・値を入れ終えていない（form を出さない） */
    isLoading:
      reregister !== undefined &&
      (!query.isFetchedAfterMount || query.isPending || (previous !== null && !applied)),
    /** 読取りの失敗（`getSettings` の失敗、形が違う一覧）。form を出さない */
    isUnreadable:
      reregister !== undefined && ((query.isFetchedAfterMount && query.isError) || rows === null),
    error: query.isError ? query.error : null,
    refetch: query.refetch,
    missingDepartmentName,
    /** 前の取引先の名前が今の候補に無い（か、候補を取得できない）。利用者が選ぶまで保存しない */
    supplierPending,
    markSupplierChosen: () => {
      setSupplierPending(false);
    },
  };
}
