// src/features/csv-import/types.ts
//
// UI-07 CSV取込み画面の state machine 型定義 (6 variant discriminated union + 10 action)。
// 設計: docs/function-design/55-ui-csv-import.md §55.2

import { z } from "zod";
import type { ImportResult, PreviewData, RowAnswer, UnresolvedRow } from "@/lib/bindings";
import type { InvokeError } from "@/lib/invoke";

/// `/csv-import` のタブ（初期選択だけを決める search `tab`）の値の集合。route と画面はここから導く。
/// 設計: 55-ui-csv-import.md §55.11 / UI_TECH_STACK.md UI-STATE-D2
export const CSV_IMPORT_TAB_VALUES = ["daily-report", "z004"] as const;

export type CsvImportTab = (typeof CSV_IMPORT_TAB_VALUES)[number];

/// 欠落・ほかの値は既定（日報取込み）に落とす
export const csvImportSearchSchema = z.object({
  tab: z.enum(CSV_IMPORT_TAB_VALUES).optional().catch(undefined),
});

export type CsvImportSearch = z.output<typeof csvImportSearchSchema>;

/// エラー解消時の遷移先。
/// - "idle": キャッシュ期限切れ / プレビュー消失等の import_error 系。最初に戻る
/// - "preview": validation / 一時的失敗。プレビューに戻って再 commit 可能
export type ErrorRecoverTo = "idle" | "preview";

/// 選ぶ行の 1 つの答え（その行の全量を付ける 1 品か「この行は決められない」。55 §55.2）
export type RowChoice = { kind: "product"; productCode: string } | { kind: "undecidable" };

/// 選ぶ行の行番号ごとの答え。画面の中だけに持ち、選び直し・戻る・破棄では command を呼ばない
export type RowChoices = Readonly<Partial<Record<number, RowChoice>>>;

/// 全部の選ぶ行に答えたか（取り込むボタンを押せる条件。55 §55.4 手順 8）
export function allAnswered(rows: readonly UnresolvedRow[], choices: RowChoices): boolean {
  return rows.every((row) => choices[row.line_no] !== undefined);
}

/// 確定の要求の回答（行番号と品か「この行は決められない」だけ。数量・金額・候補は送らない。41 §17.5）
export function toRowAnswers(rows: readonly UnresolvedRow[], choices: RowChoices): RowAnswer[] {
  return rows.flatMap((row): RowAnswer[] => {
    const choice = choices[row.line_no];
    if (choice === undefined) return [];
    return choice.kind === "product"
      ? [{ line_no: row.line_no, product_code: choice.productCode }]
      : [{ line_no: row.line_no, undecidable: true }];
  });
}

/// 6 variant discriminated union。CMD-07 のフローに対応した直線状態機械。
/// 設計: 55-ui-csv-import.md §55.2 CsvImportState 6 variant 定義
export type CsvImportState =
  | { status: "idle" }
  | { status: "parsing"; filename: string }
  | {
      status: "preview";
      preview: PreviewData;
      previewToken: string;
      filename: string;
      answers: RowChoices;
    }
  | {
      status: "importing";
      preview: PreviewData;
      previewToken: string;
      filename: string;
      answers: RowChoices;
    }
  | { status: "result"; result: ImportResult; settlementDate: string; filename: string }
  | {
      status: "error";
      error: InvokeError;
      recoverTo: ErrorRecoverTo;
      previousState: CsvImportState;
    };

/// 10 variant の reducer action。`rollback_failed` は別 action にせず、
/// rollback useMutation の onError で Sonner トースト + state 据え置きで処理 (§55.2)。
export type CsvImportAction =
  | { type: "select_file"; filename: string }
  | { type: "parse_succeeded"; preview: PreviewData; previewToken: string }
  | { type: "parse_failed"; error: InvokeError }
  | { type: "answer_row"; lineNo: number; choice: RowChoice }
  | { type: "confirm_import" }
  | { type: "import_succeeded"; result: ImportResult; settlementDate: string }
  | { type: "import_failed"; error: InvokeError; recoverTo: ErrorRecoverTo }
  | { type: "dismiss_error" }
  | { type: "rollback_succeeded" }
  | { type: "reset" };
