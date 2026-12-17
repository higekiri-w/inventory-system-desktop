// src/lib/allocation-cause.ts
//
// 店内コードの割当の問題の原因（36 §21.2 の AllocationCause）を、利用者に見せる文にする。
// 整合性チェック（75）と棚卸しの読取り（73）が同じ文を使う（色だけに頼らない）。

import type { AllocationCause, AllocationIssue } from "@/lib/bindings";

export const ALLOCATION_CAUSE_LABELS: Record<AllocationCause, string> = {
  product_missing: "予約はありますが、発行先の商品がありません",
  reservation_missing: "商品に番号はありますが、予約がありません",
  assignment_mismatch: "予約の発行先と商品の割当が合いません",
  instore_code_missing: "同じ元JAN の仲間がいますが、店内コードがありません",
  sales_number_missing: "元JAN も店内コードもありません",
  number_conflict: "ほかの品の番号と同じです",
  pair_conflict: "ほかの店内コードと仲間番号・枝番が同じです",
};

/** 品名（無ければ商品キー）・番号・原因・相手の 1 文 */
export function describeAllocationIssue(issue: AllocationIssue): string {
  const product = issue.product_name ?? issue.product_code;
  const number = issue.number === null ? "" : `・番号 ${issue.number}`;
  const counterpart = issue.counterpart === null ? "" : `（相手: ${issue.counterpart}）`;
  return `${product}（商品コード ${issue.product_code}${number}）: ${ALLOCATION_CAUSE_LABELS[issue.cause]}${counterpart}`;
}
