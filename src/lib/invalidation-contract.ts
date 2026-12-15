import { hashKey, partialMatchKey, type QueryClient, type QueryKey } from "@tanstack/react-query";

import { queryKeys } from "./query-keys";

export type InvalidationKey = QueryKey;

/** D-052-C1〜C22、C23（D-141）、C24（D-143）、C25（D-163）、C26・C27（D-121、UI-09c）、C28（D-178）: mutation 成功時に stale 化する consumer query の SSOT。C19 は欠番（D-168）。 */
export const invalidationContract = {
  productCreate: () => [
    queryKeys.productList.root(),
    queryKeys.lowStock(false),
    queryKeys.stockInquiryRoot(),
    queryKeys.pluDirty(),
    queryKeys.stockMovements.root(),
    queryKeys.stocktake.itemsRoot(),
    queryKeys.inventoryRecords.stocktakeDetailRoot(),
  ],
  // C23（D-188）: 色の追加で既存品にも店内コードを割り当てるため、商品群を再取得する。
  productCreateSharedJan: () => [
    queryKeys.productList.root(),
    queryKeys.lowStock(false),
    queryKeys.stockInquiryRoot(),
    queryKeys.pluDirty(),
    queryKeys.stockMovements.root(),
    queryKeys.stocktake.itemsRoot(),
    queryKeys.inventoryRecords.stocktakeDetailRoot(),
    queryKeys.productForm.root(),
    queryKeys.stocktake.recheckList(),
  ],
  productUpdate: (productCode: string) => [
    queryKeys.productList.root(),
    queryKeys.productForm.product(productCode),
    queryKeys.lowStock(false),
    queryKeys.stockInquiryRoot(),
    queryKeys.pluDirty(),
    queryKeys.pluSlotSummary(),
    queryKeys.stockMovements.root(),
    queryKeys.stocktake.itemsRoot(),
    queryKeys.stocktake.recheckList(),
  ],
  productImport: () => [
    queryKeys.productList.root(),
    queryKeys.lowStock(false),
    queryKeys.stockInquiryRoot(),
    queryKeys.pluDirty(),
    queryKeys.stockMovements.root(),
    queryKeys.stocktake.itemsRoot(),
    queryKeys.productForm.root(),
    queryKeys.inventoryRecords.stocktakeDetailRoot(),
    queryKeys.stocktake.recheckList(),
  ],
  receiving: () => [
    queryKeys.receivings.root(),
    queryKeys.inventoryRecords.root(),
    queryKeys.productList.root(),
    queryKeys.lowStock(false),
    queryKeys.stockInquiryRoot(),
    queryKeys.stockMovements.root(),
    queryKeys.productForm.root(),
    queryKeys.stocktake.itemsRoot(),
    queryKeys.stocktake.recheckList(),
  ],
  returnExchange: (stockApplied: boolean) => [
    queryKeys.returns.root(),
    queryKeys.inventoryRecords.root(),
    ...(stockApplied
      ? [
          queryKeys.productList.root(),
          queryKeys.lowStock(false),
          queryKeys.stockInquiryRoot(),
          queryKeys.stockMovements.root(),
          queryKeys.productForm.root(),
          queryKeys.stocktake.itemsRoot(),
          queryKeys.stocktake.recheckList(),
        ]
      : []),
  ],
  manualSale: (saleDate: string) => [
    queryKeys.inventoryRecords.root(),
    queryKeys.productList.root(),
    queryKeys.lowStock(false),
    queryKeys.stockInquiryRoot(),
    queryKeys.dailySales(saleDate),
    queryKeys.monthlySalesRoot(),
    queryKeys.stockMovements.root(),
    queryKeys.productForm.root(),
    queryKeys.stocktake.itemsRoot(),
    queryKeys.stocktake.recheckList(),
  ],
  disposal: () => [
    queryKeys.disposals.root(),
    queryKeys.inventoryRecords.root(),
    queryKeys.productList.root(),
    queryKeys.lowStock(false),
    queryKeys.stockInquiryRoot(),
    queryKeys.stockMovements.root(),
    queryKeys.productForm.root(),
    queryKeys.stocktake.itemsRoot(),
    queryKeys.stocktake.recheckList(),
  ],
  // D-052-C24（79 UI-16-D10）: 廃棄の C7 から disposals.root() を除いた集合
  stockTransfer: () => [
    queryKeys.inventoryRecords.root(),
    queryKeys.productList.root(),
    queryKeys.lowStock(false),
    queryKeys.stockInquiryRoot(),
    queryKeys.stockMovements.root(),
    queryKeys.productForm.root(),
    queryKeys.stocktake.itemsRoot(),
    queryKeys.stocktake.recheckList(),
  ],
  // C28（78 §78.7a、D-178）: 問屋の追加・変更。問屋の一覧、最近の入庫の問屋名、入庫の詳細の問屋名と
  // 棚卸しの記録の詳細の参考の差（今の境で求める）
  wholesalerSave: () => [
    queryKeys.wholesalers(),
    queryKeys.receivings.root(),
    queryKeys.inventoryRecords.root(),
  ],
  // D-052-C25（65 §65.5b）: 入出庫の記録の取消。作業画面の直近の一覧の 3 つの root は、どの種類の取消でも同じ集合
  inventoryRecordCancel: () => [
    queryKeys.receivings.root(),
    queryKeys.returns.root(),
    queryKeys.disposals.root(),
    queryKeys.inventoryRecords.root(),
    queryKeys.productList.root(),
    queryKeys.lowStock(false),
    queryKeys.stockInquiryRoot(),
    queryKeys.dailySalesRoot(),
    queryKeys.monthlySalesRoot(),
    queryKeys.stockMovements.root(),
    queryKeys.productForm.root(),
    queryKeys.stocktake.itemsRoot(),
    queryKeys.stocktake.recheckList(),
  ],
  csvImportCommit: () => [
    queryKeys.csvImportLists(),
    queryKeys.inventoryRecords.root(),
    queryKeys.dailySalesRoot(),
    queryKeys.lowStock(false),
    queryKeys.stockInquiryRoot(),
    queryKeys.productList.root(),
    queryKeys.monthlySalesRoot(),
    queryKeys.stockMovements.root(),
    queryKeys.productForm.root(),
    queryKeys.stocktake.itemsRoot(),
    queryKeys.stocktake.recheckList(),
  ],
  csvImportRollback: () => [
    queryKeys.csvImportLists(),
    queryKeys.inventoryRecords.root(),
    queryKeys.dailySalesRoot(),
    queryKeys.lowStock(false),
    queryKeys.stockInquiryRoot(),
    queryKeys.productList.root(),
    queryKeys.monthlySalesRoot(),
    queryKeys.stockMovements.root(),
    queryKeys.productForm.root(),
    queryKeys.stocktake.itemsRoot(),
    queryKeys.stocktake.recheckList(),
  ],
  dailyReportImport: () => [
    queryKeys.dailyReportImportLists(),
    queryKeys.dailySalesRoot(),
    queryKeys.monthlySalesRoot(),
  ],
  // C26（55 UI-07-D17）: SD の一括取込みの成功。日報（C10）に控えと Z004 の確定（C8）を足す（重ならない key だけ。
  // C10 は ej_records を書かないので変えない）
  sdBulkImport: () => [
    queryKeys.dailyReportImportLists(),
    queryKeys.dailySalesRoot(),
    queryKeys.monthlySalesRoot(),
    queryKeys.ejRecords.root(),
    queryKeys.csvImportLists(),
    queryKeys.inventoryRecords.root(),
    queryKeys.lowStock(false),
    queryKeys.stockInquiryRoot(),
    queryKeys.productList.root(),
    queryKeys.stockMovements.root(),
    queryKeys.productForm.root(),
    queryKeys.stocktake.itemsRoot(),
    queryKeys.stocktake.recheckList(),
  ],
  // C27（45 §45.6c）: 手で選ぶ EJ の取込みの成功。控えだけ（日報・在庫・売上を変えない）
  ejImport: () => [queryKeys.ejRecords.root()],
  stocktakeStart: () => [
    queryKeys.stocktake.status(),
    queryKeys.stocktake.itemsRoot(),
    queryKeys.inventoryRecords.root(),
    queryKeys.stocktake.recheckList(),
  ],
  stocktakeCountUpdate: () => [
    queryKeys.stocktake.itemsRoot(),
    queryKeys.productList.root(),
    queryKeys.lowStock(false),
    queryKeys.stockInquiryRoot(),
    queryKeys.stockMovements.root(),
    queryKeys.productForm.root(),
    queryKeys.stocktake.recheckList(),
  ],
  stocktakeComplete: () => [
    queryKeys.stocktake.status(),
    queryKeys.stocktake.itemsRoot(),
    queryKeys.stocktake.lastCompleted(),
    queryKeys.productList.root(),
    queryKeys.lowStock(false),
    queryKeys.stockInquiryRoot(),
    queryKeys.stockMovements.root(),
    queryKeys.productForm.root(),
    queryKeys.inventoryRecords.root(),
    queryKeys.stocktake.recheckList(),
  ],
  integrityFix: () => [
    queryKeys.productList.root(),
    queryKeys.lowStock(false),
    queryKeys.stockInquiryRoot(),
    queryKeys.stockMovements.root(),
    queryKeys.productForm.root(),
    queryKeys.stocktake.itemsRoot(),
    queryKeys.stocktake.recheckList(),
  ],
  thresholdSave: () => [
    queryKeys.thresholdSettings.settings(),
    queryKeys.lowStock(false),
    queryKeys.stockInquiryRoot(),
  ],
  pluExportConfirm: () => [
    queryKeys.pluDirty(),
    queryKeys.pluSlotSummary(),
    queryKeys.productList.root(),
    queryKeys.stockMovements.root(),
    queryKeys.productForm.root(),
    queryKeys.lowStock(false),
    queryKeys.stockInquiryRoot(),
  ],
  // C17（D-168）: SD の読取りの成功。占有の照合で最終照合日時と、missing・conflict の商品の未反映が変わりうる
  registerSdScan: () => [queryKeys.pluSlotSummary(), queryKeys.pluDirty()],
  pluExportPrepare: () => [queryKeys.pluSlotSummary()],
  productPriceRevise: (productCode: string) => [
    queryKeys.productList.root(),
    queryKeys.productForm.product(productCode),
    queryKeys.pluDirty(),
    queryKeys.priceRevision.root(),
  ],
  supplierRename: () => [
    queryKeys.productForm.root(),
    queryKeys.priceRevision.root(),
    queryKeys.suppliers.root(),
    queryKeys.productList.root(),
    queryKeys.lowStock(false),
    queryKeys.stockInquiryRoot(),
    queryKeys.receivings.root(),
    queryKeys.inventoryRecords.root(),
  ],
  supplierMerge: () => [
    queryKeys.productForm.root(),
    queryKeys.priceRevision.root(),
    queryKeys.suppliers.root(),
    queryKeys.productList.root(),
    queryKeys.lowStock(false),
    queryKeys.stockInquiryRoot(),
    queryKeys.receivings.root(),
    queryKeys.inventoryRecords.root(),
  ],
} satisfies Record<string, (...args: never[]) => InvalidationKey[]>;

export async function invalidateByContract(
  queryClient: QueryClient,
  keys: readonly InvalidationKey[],
): Promise<void> {
  await Promise.all(keys.map((queryKey) => queryClient.invalidateQueries({ queryKey })));
}

// D-191: C23 は C1 を含む。新商品の入庫では C4 と重なる対象も一度だけ再取得する。
export async function refreshAfterBatch(
  queryClient: QueryClient,
  source: "products" | "receiving" | "receivingWithProducts",
): Promise<void> {
  const keys = [
    ...(source === "products" ? [] : invalidationContract.receiving()),
    ...(source === "receiving" ? [] : invalidationContract.productCreateSharedJan()),
  ];
  const unique = new Map(keys.map((key) => [hashKey(key), key]));
  await Promise.all(
    [...unique.values()].map((queryKey) => {
      // 棚卸しの詳細は C4 の入出庫記録全体でも取得するため、子のキーでは再取得を始めない。
      const covered = keys.some(
        (key) => key.length < queryKey.length && partialMatchKey(queryKey, key),
      );
      return queryClient.invalidateQueries(
        { queryKey, refetchType: covered ? "none" : "active" },
        { throwOnError: true },
      );
    }),
  );
}
