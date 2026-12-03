import { describe, expect, it } from "vitest";

import { d052InvalidationOracle } from "@/test/invalidation-oracle";

import { invalidationContract } from "./invalidation-contract";

describe("UI-07 D-052 invalidation SSOT shape", () => {
  it("REQ-907 B-I1 / REQ-908 I1: defines all 27 mutation entries exactly once against the independent oracle", () => {
    expect(Object.keys(invalidationContract).sort()).toEqual(
      [
        "productCreate",
        "productCreateSharedJan",
        "productUpdate",
        "productImport",
        "receiving",
        "returnExchange",
        "manualSale",
        "disposal",
        "csvImportCommit",
        "csvImportRollback",
        "dailyReportImport",
        "sdBulkImport",
        "ejImport",
        "stocktakeStart",
        "stocktakeCountUpdate",
        "stocktakeComplete",
        "integrityFix",
        "thresholdSave",
        "pluExportConfirm",
        "registerSdScan",
        "pluExportPrepare",
        "productPriceRevise",
        "supplierRename",
        "supplierMerge",
        "stockTransfer",
        "inventoryRecordCancel",
        "wholesalerSave",
      ].sort(),
    );
    const actualEntries = [
      invalidationContract.productCreate(),
      invalidationContract.productCreateSharedJan(),
      invalidationContract.productUpdate("P-001"),
      invalidationContract.productImport(),
      invalidationContract.receiving(),
      invalidationContract.returnExchange(true),
      invalidationContract.returnExchange(false),
      invalidationContract.manualSale("2026-07-23"),
      invalidationContract.disposal(),
      invalidationContract.csvImportCommit(),
      invalidationContract.csvImportRollback(),
      invalidationContract.dailyReportImport(),
      invalidationContract.sdBulkImport(),
      invalidationContract.ejImport(),
      invalidationContract.stocktakeStart(),
      invalidationContract.stocktakeCountUpdate(),
      invalidationContract.stocktakeComplete(),
      invalidationContract.integrityFix(),
      invalidationContract.thresholdSave(),
      invalidationContract.pluExportConfirm(),
      invalidationContract.registerSdScan(),
      invalidationContract.pluExportPrepare(),
      invalidationContract.productPriceRevise("P-001"),
      invalidationContract.supplierRename(),
      invalidationContract.supplierMerge(),
      invalidationContract.stockTransfer(),
      invalidationContract.inventoryRecordCancel(),
      invalidationContract.wholesalerSave(),
    ];
    const expectedEntries = [
      d052InvalidationOracle.productCreate(),
      d052InvalidationOracle.productCreateSharedJan(),
      d052InvalidationOracle.productUpdate("P-001"),
      d052InvalidationOracle.productImport(),
      d052InvalidationOracle.receiving(),
      d052InvalidationOracle.returnExchange(true),
      d052InvalidationOracle.returnExchange(false),
      d052InvalidationOracle.manualSale("2026-07-23"),
      d052InvalidationOracle.disposal(),
      d052InvalidationOracle.csvImportCommit(),
      d052InvalidationOracle.csvImportRollback(),
      d052InvalidationOracle.dailyReportImport(),
      d052InvalidationOracle.sdBulkImport(),
      d052InvalidationOracle.ejImport(),
      d052InvalidationOracle.stocktakeStart(),
      d052InvalidationOracle.stocktakeCountUpdate(),
      d052InvalidationOracle.stocktakeComplete(),
      d052InvalidationOracle.integrityFix(),
      d052InvalidationOracle.thresholdSave(),
      d052InvalidationOracle.pluExportConfirm(),
      d052InvalidationOracle.registerSdScan(),
      d052InvalidationOracle.pluExportPrepare(),
      d052InvalidationOracle.productPriceRevise("P-001"),
      d052InvalidationOracle.supplierRename(),
      d052InvalidationOracle.supplierMerge(),
      d052InvalidationOracle.stockTransfer(),
      d052InvalidationOracle.inventoryRecordCancel(),
      d052InvalidationOracle.wholesalerSave(),
    ];

    // returnExchange は stockApplied の true と false の両方を比べる（引数の取り違えを捕まえる。D-148 (4)）
    expect(actualEntries).toHaveLength(28);
    expect(actualEntries.map((entry) => entry.map((key) => JSON.stringify(key)).sort())).toEqual(
      expectedEntries.map((entry) => entry.map((key) => JSON.stringify(key)).sort()),
    );
    for (const entry of actualEntries) {
      expect(entry.length).toBeGreaterThan(0);
      expect(new Set(entry.map((key) => JSON.stringify(key))).size).toBe(entry.length);
    }
  });

  it("REQ-401 U5: C26 is the duplicate-free union of C10, the receipts prefix and C8 (55 UI-07-D17)", () => {
    const keys = (entry: readonly (readonly unknown[])[]) =>
      entry.map((key) => JSON.stringify(key));
    const union = new Set([
      ...keys(d052InvalidationOracle.dailyReportImport()),
      ...keys(d052InvalidationOracle.ejImport()),
      ...keys(d052InvalidationOracle.csvImportCommit()),
    ]);
    expect(keys(d052InvalidationOracle.sdBulkImport()).sort()).toEqual([...union].sort());
    expect(keys(invalidationContract.sdBulkImport()).sort()).toEqual([...union].sort());
  });
});
