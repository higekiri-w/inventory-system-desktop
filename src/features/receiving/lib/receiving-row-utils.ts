import type { ProductStockUnit, ProductWithRelations } from "@/lib/bindings";
import { createPrefixedIdempotencyKey } from "@/lib/request-helpers";
import {
  entryQuantityStep,
  formatCostInput,
  formatQuantityInput,
  ITEM_QUANTITY_FIELD,
  parseQuantityInput,
} from "@/lib/unit-quantity";
import type { ReceivingRow } from "../types";

// UI-02-D6: 入庫は途中の文字列も保存する。加算できないときは変更しない。
export function nextQuantity(text: string, unit: ProductStockUnit): string | null {
  const { value } = parseQuantityInput(text, unit, ITEM_QUANTITY_FIELD);
  if (value === null) return null;
  const next = value + entryQuantityStep(unit);
  return next <= ITEM_QUANTITY_FIELD.max ? formatQuantityInput(next, unit) : null;
}

export function productToReceivingRow(product: ProductWithRelations): ReceivingRow {
  return {
    rowId: createPrefixedIdempotencyKey("item"),
    autoNumbers: [],
    productCode: product.product_code,
    productName: product.name,
    stockUnit: product.stock_unit,
    quantity: "1",
    costPrice: formatCostInput(product.cost_price_centi),
  };
}

export function addProductToRows(
  rows: ReceivingRow[],
  product: ProductWithRelations,
  autoNumber?: string,
): ReceivingRow[] {
  const previous = rows.find((row) => row.productCode === product.product_code);
  const quantity = previous ? nextQuantity(previous.quantity, previous.stockUnit) : "1";
  if (quantity === null) return rows;
  const row = previous ?? productToReceivingRow(product);
  const autoNumbers =
    autoNumber && !row.autoNumbers.includes(autoNumber)
      ? [...row.autoNumbers, autoNumber]
      : row.autoNumbers;
  const updated = { ...row, quantity, autoNumbers };
  return previous ? rows.map((r) => (r === previous ? updated : r)) : [...rows, updated];
}

export function updateReceivingRow(
  rows: ReceivingRow[],
  productCode: string,
  patch: Partial<Pick<ReceivingRow, "quantity" | "costPrice">>,
): ReceivingRow[] {
  return rows.map((row) => (row.productCode === productCode ? { ...row, ...patch } : row));
}

export function removeReceivingRow(rows: ReceivingRow[], productCode: string): ReceivingRow[] {
  return rows.filter((row) => row.productCode !== productCode);
}
