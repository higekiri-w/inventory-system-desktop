import type { ReturnCreateRequest, ReturnItemInput } from "@/lib/bindings";
import { createPrefixedIdempotencyKey } from "@/lib/request-helpers";
import { ITEM_QUANTITY_FIELD, parseQuantityInput } from "@/lib/unit-quantity";
import type {
  ReturnExchangeFormErrors,
  ReturnExchangeFormValues,
  ReturnExchangeRow,
} from "../types";

export { getLocalDateString } from "@/lib/request-helpers";

export interface BuildReturnExchangeRequestResult {
  request: ReturnCreateRequest | null;
  errors: ReturnExchangeFormErrors;
  signature: string;
}

export interface ReceiptPathInput {
  receiptImagePath: string | null;
}

export function createReturnExchangeIdempotencyKey(): string {
  return createPrefixedIdempotencyKey("return");
}

function rowKey(row: Pick<ReturnExchangeRow, "productCode" | "direction">): string {
  return `${row.productCode}:${row.direction}`;
}

function normalizeRows(rows: ReturnExchangeRow[]) {
  return rows.map((row) => ({
    product_code: row.productCode,
    direction: row.direction,
    quantity: row.quantity.trim(),
    register_processed: row.registerProcessed,
  }));
}

export function buildReturnExchangeSignature(
  values: ReturnExchangeFormValues,
  receiptImagePath: string | null,
): string {
  return JSON.stringify({
    return_date: values.returnDate.trim(),
    return_type: values.returnType,
    receipt_image_path: receiptImagePath,
    note: values.note.trim(),
    items: normalizeRows(values.rows),
  });
}

export function buildReturnExchangeRequest(
  values: ReturnExchangeFormValues,
  idempotencyKey: string,
  receipt: ReceiptPathInput,
): BuildReturnExchangeRequestResult {
  const errors: ReturnExchangeFormErrors = {};
  const rowErrors: Record<string, string> = {};
  const rowAnswerErrors: Record<string, string> = {};
  const returnDate = values.returnDate.trim();
  const note = values.note.trim();

  if (returnDate === "") errors.returnDate = "返品日は必須です";
  if (values.rows.length === 0) errors.items = "明細が1件以上必要です";

  const hasIn = values.rows.some((row) => row.direction === "in");
  const hasOut = values.rows.some((row) => row.direction === "out");
  if (values.returnType === "return" && hasOut) {
    errors.items = "返品では渡し明細を指定できません";
  }
  if (values.returnType === "exchange" && (!hasIn || !hasOut)) {
    errors.items = "交換では戻り明細と渡し明細がそれぞれ必要です";
  }

  const items: ReturnItemInput[] = [];
  for (const row of values.rows) {
    const quantity = parseQuantityInput(row.quantity, row.stockUnit, ITEM_QUANTITY_FIELD);
    if (quantity.error !== null) rowErrors[rowKey(row)] = quantity.error;
    // UI-03-D25: 行の答えは既定を置かず、答えていない行は true / false のどちらにも寄せない
    if (row.registerProcessed === null) {
      rowAnswerErrors[rowKey(row)] = "レジで読んだかを選んでください";
      continue;
    }
    items.push({
      product_code: row.productCode,
      direction: row.direction,
      quantity: quantity.value ?? 0,
      register_processed: row.registerProcessed,
    });
  }

  if (Object.keys(rowErrors).length > 0) errors.rows = rowErrors;
  if (Object.keys(rowAnswerErrors).length > 0) errors.rowAnswers = rowAnswerErrors;

  const signature = buildReturnExchangeSignature(values, receipt.receiptImagePath);
  if (Object.keys(errors).length > 0) {
    return { request: null, errors, signature };
  }

  return {
    request: {
      idempotency_key: idempotencyKey,
      return_type: values.returnType,
      return_date: returnDate,
      receipt_image_path: receipt.receiptImagePath,
      note: note === "" ? null : note,
      items,
    },
    errors,
    signature,
  };
}
