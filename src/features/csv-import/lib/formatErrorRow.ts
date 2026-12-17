// src/features/csv-import/lib/formatErrorRow.ts
//
// ErrorRow.error_type → Badge variant + 日本語ラベル変換純関数。
// 設計: docs/function-design/55-ui-csv-import.md §55.5 ErrorRowsTable 描画ロジック

/// shadcn/ui Badge の variant 型 (本機能で使う 3 種に限定)。
export type ErrorBadgeVariant = "secondary" | "destructive" | "outline";

export interface ErrorRowDisplay {
  variant: ErrorBadgeVariant;
  label: string;
}

/// ③で足した 3 種の名前（D-188）。preview の表と取込みの記録の詳細（65）が同じ名前を使う。既存の 4 種は画面ごとの言葉のまま
export const ALLOCATION_ERROR_LABELS = {
  possible_offset: "相殺の疑い",
  undecidable: "この行は決められない",
  assignment_mismatch: "復元後の割当不一致",
} as const;

/// BIZ-03 ErrorRow.error_type の 7 値（pos-tables §12a）を UI 表示用 Badge variant + 日本語ラベルに変換。
/// 想定外の値は outline + "その他" にフォールバック (BIZ-03 が新規 type を追加した場合の防御)。
/// 設計: 55-ui-csv-import.md §55.5 error_type 表
export function formatErrorRow(errorType: string): ErrorRowDisplay {
  switch (errorType) {
    case "unmatched_product":
      return { variant: "secondary", label: "未登録 JAN" };
    case "invalid_format":
      return { variant: "destructive", label: "フォーマット異常" };
    case "invalid_jan":
      return { variant: "outline", label: "JAN 不正" };
    case "invalid_number":
      return { variant: "outline", label: "数値不正" };
    case "possible_offset":
    case "undecidable":
    case "assignment_mismatch":
      return { variant: "outline", label: ALLOCATION_ERROR_LABELS[errorType] };
    default:
      return { variant: "outline", label: "その他" };
  }
}
