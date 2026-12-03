import { expect } from "vitest";

import { queryKeys } from "@/lib/query-keys";

export type InvalidationKey = readonly unknown[];

/**
 * D-052-C1〜C22、C23（D-141）、C24（D-143）、C25（D-163）、C26・C27（UI_TECH_STACK §2.5）を test 側へ独立転記した oracle。
 * production の invalidation-contract.ts を参照してはならない。
 */
export const d052InvalidationOracle = {
  productCreate: () => [
    queryKeys.productList.root(),
    queryKeys.lowStock(false),
    queryKeys.stockInquiryRoot(),
    queryKeys.pluDirty(),
    queryKeys.stockMovements.root(),
    queryKeys.stocktake.itemsRoot(),
    queryKeys.inventoryRecords.stocktakeDetailRoot(),
  ],
  // C23（D-141）: UI_TECH_STACK 冒頭の段落「商品の登録の entry に要再確認の一覧と商品フォームを足した別の entry」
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
  // C26: UI_TECH_STACK §2.5 の「C26 は SD の一括取込みの成功で、C10 の 3 key と控えの prefix と、C8 の key のうち
  // C10 と重ならないもの」から写す
  sdBulkImport: () => [
    ["daily-report-imports", "list"],
    ["daily-sales"],
    ["monthly-sales"],
    ["ej-records"],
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
  // C27: 同「C27 は手で選ぶ EJ の取込みの成功で、控えの prefix だけ」から写す
  ejImport: () => [["ej-records"]],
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
  registerSdScan: () => [queryKeys.pluSlotSummary(), queryKeys.pluDirty()],
  pluExportPrepare: () => [queryKeys.pluSlotSummary()],
  productPriceRevise: (productCode: string) => [
    ["product-list"],
    ["product-form", "product", { productCode }],
    ["plu-dirty"],
    ["price-revision"],
  ],
  supplierRename: () => [
    ["product-form"],
    ["price-revision"],
    ["suppliers"],
    ["product-list"],
    ["products", "low-stock", { includeDiscontinued: false }],
    ["stock-inquiry"],
    ["receivings"],
    ["inventory-records"],
  ],
  supplierMerge: () => [
    ["product-form"],
    ["price-revision"],
    ["suppliers"],
    ["product-list"],
    ["products", "low-stock", { includeDiscontinued: false }],
    ["stock-inquiry"],
    ["receivings"],
    ["inventory-records"],
  ],
  // C24: 79 UI-16-D10 の 8 つの key の列から写す（廃棄の C7 から disposals.root() を除いた集合）
  stockTransfer: () => [
    ["inventory-records"],
    ["product-list"],
    ["products", "low-stock", { includeDiscontinued: false }],
    ["stock-inquiry"],
    ["stock-movements"],
    ["product-form"],
    ["stocktake", "items"],
    ["stocktake", "recheck-list"],
  ],
  // C25: 65 §65.5b の成功の項の列から写す（入出庫履歴・記録の詳細・棚卸しの記録の詳細は inventory-records の下、
  // 在庫・在庫変動の履歴・商品・日次と月次の売上、作業画面の直近の一覧の 3 つの root）
  inventoryRecordCancel: () => [
    ["inventory-records"],
    ["stock-inquiry"],
    ["products", "low-stock", { includeDiscontinued: false }],
    ["stock-movements"],
    ["product-list"],
    ["product-form"],
    ["daily-sales"],
    ["monthly-sales"],
    ["stocktake", "items"],
    ["stocktake", "recheck-list"],
    ["receivings"],
    ["returns"],
    ["disposals"],
  ],
  // C28: UI_TECH_STACK §2.5 の「C28 は問屋の追加・変更の成功で…3 key」から写す
  wholesalerSave: () => [["wholesalers"], ["receivings"], ["inventory-records"]],
} satisfies Record<string, (...args: never[]) => InvalidationKey[]>;

function stableKey(key: InvalidationKey): string {
  return JSON.stringify(key);
}

export function expectExactInvalidations(
  calls: readonly unknown[][],
  expectedKeys: readonly InvalidationKey[],
): void {
  const actualKeys = calls.map((call) => {
    const filters = call[0] as { queryKey?: InvalidationKey } | undefined;
    if (filters?.queryKey === undefined) throw new Error("queryKey のない invalidate 呼出しです");
    return filters.queryKey;
  });

  expect(actualKeys.map(stableKey).sort()).toEqual(expectedKeys.map(stableKey).sort());
}
