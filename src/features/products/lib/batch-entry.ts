import {
  commands,
  type BatchConfirmation,
  type BatchProduct,
  type Department,
  type DraftLine,
  type DraftNewProduct,
  type ProductWithRelations,
} from "@/lib/bindings";
import { isInvokeError, unwrapResult } from "@/lib/invoke";
import { describeError } from "@/lib/describe-error";
import { createPrefixedIdempotencyKey } from "@/lib/request-helpers";
import { ITEM_QUANTITY_FIELD, parseQuantityInput, parseCostInput } from "@/lib/unit-quantity";
import { suggestPluTarget } from "./jan-code";
import { buildCreateProductRequest } from "./product-form-request";
import type { UseProductFormOptionsResult } from "../hooks/useProductFormOptions";

export function describeBatchError(error: unknown): string {
  const message = describeError(error);
  const candidates = isInvokeError(error) && error.cmdError.jan_candidates;
  if (!candidates) return message;
  const names = candidates.map((p) => p.name + "（" + p.product_code + "）").join("、");
  return message + "。現在の候補は" + (names || "ありません") + "。";
}

export type EntryRow = DraftLine & {
  new_product: DraftNewProduct;
  shelf?: string | null;
  syncTouched?: boolean;
  pluTouched?: boolean;
};
export function newEntry(previous?: EntryRow, jan = "", from?: ProductWithRelations): EntryRow {
  const prior = previous?.new_product;
  const unit = from?.stock_unit ?? previous?.stock_unit ?? "pcs";
  return {
    row_id: createPrefixedIdempotencyKey("line"),
    auto_numbers: [],
    product_code: null,
    product_name: "",
    stock_unit: unit,
    quantity: "",
    cost_price: "",
    shelf: null,
    new_product: {
      jan_code: jan,
      no_jan: false,
      department_id: from?.department_id ?? prior?.department_id ?? null,
      selling_price: "",
      normal_cost: "",
      manual_cost: false,
      maker_code: "",
      supplier_id: from?.supplier_id ?? prior?.supplier_id ?? null,
      tax_rate: from?.tax_rate ?? prior?.tax_rate ?? "10",
      pos_stock_sync: unit !== "m",
      plu_target: suggestPluTarget(jan),
      editing: true,
    },
  };
}

export function batchSupplierError(
  rows: EntryRow[],
  query: UseProductFormOptionsResult["suppliersQuery"],
): string | null {
  for (const [index, row] of rows.entries()) {
    const id = row.new_product.supplier_id;
    if (id === null) continue;
    const label = `${String(index + 1)}行目の取引先`;
    if (query.isPending)
      return label + "を読み込んでいます。少し待ってからもう一度お試しください。";
    if (query.isError) return label + "を確認できません。取引先の読み込みを再試行してください。";
    if (!query.data.some((s) => s.id === id)) {
      return label + "が一覧にありません。「メーカー品番・取引先」で選び直してください。";
    }
  }
  return null;
}

export function buildProducts(
  rows: EntryRow[],
  departments: Department[],
  suppliersQuery: UseProductFormOptionsResult["suppliersQuery"],
  receiving: boolean,
): BatchProduct[] {
  const supplierError = batchSupplierError(rows, suppliersQuery);
  if (supplierError) throw new Error(supplierError);
  return rows.map((row, i) => {
    const p = row.new_product;
    const reason = (message: string) => new Error(`${String(i + 1)}行目 ${message}`);
    if (!p.no_jan && !p.jan_code.trim())
      throw reason("現物のJANを入力するか、番号なしを選んでください");
    if (receiving) {
      const quantity = parseQuantityInput(row.quantity, row.stock_unit, ITEM_QUANTITY_FIELD);
      if (quantity.error) throw reason(quantity.error);
      if (typeof parseCostInput(row.cost_price) !== "number")
        throw reason("実原価を確認してください");
    }
    const { request, errors } = buildCreateProductRequest(
      {
        name: row.product_name,
        janCode: p.jan_code,
        departmentId: p.department_id,
        supplierId: p.supplier_id,
        makerCode: p.maker_code,
        stockUnit: row.stock_unit,
        taxRate: p.tax_rate,
        posStockSync: p.pos_stock_sync,
        pluTarget: p.plu_target,
        sellingPrice: p.selling_price,
        costPrice: p.normal_cost,
        initialStock: receiving ? "0" : (row.shelf ?? "0"),
      },
      departments,
      row.row_id,
    );
    if (!request) throw reason(Object.values(errors).join(" "));
    return {
      row_id: row.row_id,
      no_jan: p.no_jan,
      jan_code: request.jan_code,
      name: request.name,
      supplier_id: request.supplier_id,
      department_id: request.department_id,
      maker_code: request.maker_code,
      selling_price: request.selling_price,
      cost_price_centi: request.cost_price_centi,
      stock_unit: request.stock_unit,
      tax_rate: request.tax_rate,
      initial_stock: receiving || row.shelf == null ? null : request.initial_stock,
      plu_target: request.plu_target,
      pos_stock_sync: request.pos_stock_sync,
    };
  });
}

export interface GroupCheck {
  confirmation: BatchConfirmation;
  existing: ProductWithRelations[];
  names: string[];
}
export async function checkGroups(rows: EntryRow[]): Promise<GroupCheck[]> {
  const groups = new Map<string, EntryRow[]>();
  for (const row of rows) {
    const jan = row.new_product.jan_code.trim();
    if (jan) groups.set(jan, [...(groups.get(jan) ?? []), row]);
  }
  const checks: GroupCheck[] = [];
  for (const [jan, entries] of groups) {
    const found = await unwrapResult(commands.lookupProductNumber(jan), {
      source: "commands",
      cmd: "lookup_product_number",
    });
    const existing = found.filter((p) => p.jan_code === jan);
    if (existing.length || entries.length > 1)
      checks.push({
        existing,
        names: entries.map((r) => r.product_name),
        confirmation: {
          jan_code: jan,
          existing: existing.map((p) => p.product_code),
          rows: entries.map((r) => r.row_id),
        },
      });
  }
  return checks;
}
