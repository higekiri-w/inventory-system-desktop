// src/features/csv-import/components/PreviewStep.tsx
//
// Step 2/3: プレビュー確認 + 取込み / 選び直し CTA + 知らせ（欠けた精算・日付のずれ）。
// 設計: docs/function-design/55-ui-csv-import.md §55.1 / §55.4 step 6-10 / §55.5

import { TriangleAlertIcon } from "lucide-react";
import { FilePicker, type PickedFile } from "@/components/FilePicker";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { formatSettlementGap } from "@/features/stocktake/lib/stocktake-formatters";
import type { PreviewData, SettlementGap } from "@/lib/bindings";
import { allAnswered, type RowChoice, type RowChoices } from "../types";
import { OffsetCheckGuide, RestoreMismatchEntry } from "./ErrorRowEntries";
import { ErrorRowsTable } from "./ErrorRowsTable";
import { UnresolvedRowsTable } from "./UnresolvedRowsTable";

/** 32 の知らせ（欠けた精算・日付のずれ）の list。preview と SD の一括取込みの Z004 の結果（55 UI-07-D17）が使う */
export function SettlementNoticeList({
  gaps,
  dateAfterToday,
}: {
  gaps: readonly SettlementGap[];
  dateAfterToday: boolean;
}) {
  return (
    <ul className="ml-4 list-disc">
      {gaps.map((gap) => (
        <li key={`${String(gap.from)}-${String(gap.to)}`}>
          {formatSettlementGap(gap)} が取り込まれていません
        </li>
      ))}
      {dateAfterToday ? <li>レジと PC の日付がずれている可能性があります</li> : null}
    </ul>
  );
}

export interface PreviewStepProps {
  preview: PreviewData;
  filename: string;
  answers: RowChoices;
  onAnswer: (lineNo: number, choice: RowChoice) => void;
  onConfirm: () => void;
  onReselect: (file: PickedFile) => void;
  isImporting: boolean;
}

export function PreviewStep({
  preview,
  filename,
  answers,
  onAnswer,
  onConfirm,
  onReselect,
  isImporting,
}: PreviewStepProps) {
  const { file_info, matched_summary, error_summary, unresolved_rows } = preview;
  const hasNotice = preview.settlement_gaps.length > 0 || preview.settlement_date_after_today;
  // 55 §55.5: 割当の不一致は表の中の行と、表から外れた行の両方を、復元の画面への入口と一緒に出す
  const mismatches = [
    ...error_summary.items.filter((row) => row.error_type === "assignment_mismatch"),
    ...error_summary.unlisted_assignment_mismatches,
  ];
  const canImport = allAnswered(unresolved_rows, answers);

  return (
    <div className="space-y-4">
      {/* 55 の D-118 の節: 知らせは取込みを止めない。Z004 は同じ日の追加の確認を出さない（ADR D4） */}
      {hasNotice ? (
        <Alert variant="warning" aria-label="取込みの前の知らせ">
          <TriangleAlertIcon aria-hidden="true" />
          <AlertTitle>確かめてから取り込んでください</AlertTitle>
          <AlertDescription className="text-warning-strong">
            <SettlementNoticeList
              gaps={preview.settlement_gaps}
              dateAfterToday={preview.settlement_date_after_today}
            />
          </AlertDescription>
        </Alert>
      ) : null}

      <Card>
        <CardHeader className="flex flex-row items-center justify-between gap-4">
          <CardTitle>ファイル情報</CardTitle>
        </CardHeader>
        <CardContent className="space-y-2 text-sm">
          <div>
            <span className="text-muted-foreground">精算日: </span>
            <span className="font-medium">{file_info.settlement_date}</span>
          </div>
          <div>
            <span className="text-muted-foreground">元ファイル名: </span>
            <span>{filename}</span>
          </div>
          <div>
            <span className="text-muted-foreground">ファイル hash: </span>
            <code className="text-xs">{file_info.file_hash.slice(0, 8)}…</code>
          </div>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle>紐付け結果</CardTitle>
        </CardHeader>
        <CardContent className="space-y-3 text-sm">
          <div>
            紐付け成功:{" "}
            <span className="font-medium">{matched_summary.count.toLocaleString()}</span> 件
          </div>
          <div>
            合計金額:{" "}
            <span className="font-medium">¥{matched_summary.total_amount.toLocaleString()}</span>
          </div>
        </CardContent>
      </Card>

      {unresolved_rows.length > 0 && (
        <UnresolvedRowsTable
          rows={unresolved_rows}
          choices={answers}
          onChoose={onAnswer}
          disabled={isImporting}
        />
      )}

      {error_summary.possible_offset_count > 0 && (
        <OffsetCheckGuide
          lead={`相殺の疑いの行が ${error_summary.possible_offset_count.toLocaleString()} 行あります（取り込んでも、この行は売上にも在庫にも入りません）。`}
        />
      )}
      {mismatches.length > 0 && <RestoreMismatchEntry rows={mismatches} />}

      {error_summary.count > 0 && <ErrorRowsTable errorSummary={error_summary} />}

      <div className="flex flex-wrap gap-2">
        <Button
          onClick={() => {
            onConfirm();
          }}
          disabled={isImporting || !canImport}
        >
          取り込む
        </Button>
        <FilePicker
          accept=".csv,.txt"
          ariaLabel="ファイルを選び直す（商品別CSV）"
          buttonLabel="ファイルを選び直す"
          dialogFilterName="CSV / TXT"
          dropEnabled={false}
          disabled={isImporting}
          onSelect={onReselect}
        />
      </div>
    </div>
  );
}
