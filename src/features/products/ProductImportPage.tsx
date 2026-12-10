import { Link } from "@tanstack/react-router";
import { ArrowLeft, FileSpreadsheet } from "lucide-react";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { PageHeader } from "@/components/patterns/PageHeader";
import { PageShell } from "@/components/patterns/PageShell";
import type { ImportPreview } from "@/lib/bindings";
import { describeError } from "@/lib/describe-error";
import { NumberedCsvPrepare, PreparedCsvList } from "./import/NumberedCsv";
import { ProductImportDropzone } from "./import/ProductImportDropzone";
import { ProductImportPreview } from "./import/ProductImportPreview";
import { useProductImportFlow } from "./import/useProductImportFlow";

export function ProductImportPage() {
  const flow = useProductImportFlow();
  const { state } = flow;
  const isCommitting = state.status === "committing";

  return (
    <PageShell>
      <PageHeader
        title="商品一括インポート"
        description="CSVファイルから複数の商品をまとめて登録・更新するページです。ファイルを選ぶと新規登録候補・既存商品との重複・エラー・要採番を確認でき、重複行は初期状態でスキップされるので上書きする行だけ個別に選んで取り込みます。取り込みを実行すると、新規登録・上書き更新・スキップの件数が画面に表示されます。"
        actions={
          isCommitting ? undefined : (
            <Button type="button" variant="outline" asChild>
              <Link to="/products">
                <ArrowLeft aria-hidden="true" />
                商品一覧へ戻る
              </Link>
            </Button>
          )
        }
      />

      {state.status === "idle" || state.status === "previewing" ? (
        <ProductImportDropzone
          onFileSelect={(file) => {
            flow.selectFile(file);
          }}
          disabled={flow.isPreviewing}
        />
      ) : null}

      {state.status === "previewing" ? (
        <p className="text-sm text-muted-foreground">CSVを確認しています...</p>
      ) : null}

      {state.status === "idle" ? (
        <PreparedCsvList
          entries={flow.preparedCsvs}
          disabled={flow.isPreviewing}
          onOpen={flow.openPreparedCsv}
          onExport={flow.exportPreparedCsv}
        />
      ) : null}

      {state.status === "preview" && state.prepared !== undefined ? (
        <Alert>
          <AlertTitle>
            {state.prepared.rowCount !== null
              ? `全 ${state.prepared.rowCount.toLocaleString()} 行を照合しました`
              : "作成した番号入りCSVの内容です"}
          </AlertTitle>
          <AlertDescription className="space-y-3">
            <p>
              店内コードを入れた写しです（この画面からは取り込みません）。番号の列を元の表へ文字のまま戻すか、「USB
              などへ書き出す」で保存したファイルを、この画面で選んで取り込んでください。
            </p>
            <div className="flex flex-wrap gap-2">
              <Button
                type="button"
                onClick={() => {
                  flow.exportPreparedCsv(state.filename);
                }}
              >
                USB などへ書き出す
              </Button>
              <Button type="button" variant="outline" onClick={flow.reset}>
                ファイルの選択へ戻る
              </Button>
            </div>
          </AlertDescription>
        </Alert>
      ) : null}

      {state.status === "preview" &&
      state.prepared === undefined &&
      (state.preview.needs_number_lines.length > 0 || hasInstoreCode(state.preview)) ? (
        <NumberedCsvPrepare
          needsNumberLines={state.preview.needs_number_lines}
          isPreparing={flow.isPreparing}
          error={flow.prepareError}
          onPrepare={flow.prepareNumberedCsv}
        />
      ) : null}

      {state.status === "preview" ? (
        <ProductImportPreview
          filename={state.filename}
          preview={state.preview}
          overwriteCodes={state.overwriteCodes}
          targetCount={flow.targetRows.length}
          isCommitting={flow.isCommitting}
          blockedReason={importBlockedReason(state.preview)}
          readOnly={state.prepared !== undefined}
          reselectDisabled={flow.isPreparing}
          onToggleOverwrite={flow.toggleOverwrite}
          onCommit={flow.confirmImport}
          onReselect={(file) => {
            flow.selectFile(file);
          }}
        />
      ) : null}

      {state.status === "committing" ? (
        <ProductImportPreview
          filename={state.filename}
          preview={state.preview}
          overwriteCodes={state.overwriteCodes}
          targetCount={state.targetRows.length}
          isCommitting
          onToggleOverwrite={flow.toggleOverwrite}
          onCommit={flow.confirmImport}
          onReselect={(file) => {
            flow.selectFile(file);
          }}
        />
      ) : null}

      {state.status === "result" ? (
        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2">
              <FileSpreadsheet className="size-5" aria-hidden="true" />
              インポート完了
            </CardTitle>
          </CardHeader>
          <CardContent className="space-y-4">
            <div className="grid gap-3 md:grid-cols-3">
              <ResultCount label="新規登録" value={state.result.created_count} />
              <ResultCount label="上書き更新" value={state.result.updated_count} />
              <ResultCount label="スキップ" value={state.result.skipped_count} />
            </div>
            <div className="flex flex-wrap gap-2">
              <Button type="button" onClick={flow.reset}>
                続けてインポート
              </Button>
              <Button type="button" variant="outline" asChild>
                <Link to="/products">商品一覧を確認</Link>
              </Button>
            </div>
          </CardContent>
        </Card>
      ) : null}

      {state.status === "error" ? (
        <Alert variant="destructive">
          <AlertTitle>インポートに失敗しました</AlertTitle>
          <AlertDescription className="space-y-3">
            <p>{describeError(state.error)}</p>
            <Button type="button" variant="outline" onClick={flow.dismissError}>
              戻る
            </Button>
          </AlertDescription>
        </Alert>
      ) : null}
    </PageShell>
  );
}

/** 店内コードが入った行があるか（番号を変えない訂正版も、準備で照合・写しの保存・書出しへ進める。60 §60.3） */
function hasInstoreCode(preview: ImportPreview): boolean {
  return [...preview.valid_rows, ...preview.duplicate_rows.map((row) => row.import_row)].some(
    (row) => (row.instore_code ?? "") !== "",
  );
}

/** UI-01c-D8: 要採番の行か、番号の衝突・割当の不一致がある間は確定できない。その理由（無ければ null） */
function importBlockedReason(preview: ImportPreview): string | null {
  if (preview.has_number_conflict) {
    return "店内コードがほかの番号と重なっている行か、別の商品に発行した番号の行があるため、取り込めません。エラー行の内容のとおりに元の資料を確かめて直し、ファイルを選び直してください。";
  }
  if (preview.needs_number_lines.length > 0) {
    return "店内コードが要る行が残っているため、取り込めません。「番号入りCSVを準備」で番号を入れてから取り込んでください。";
  }
  return null;
}

function ResultCount({ label, value }: { label: string; value: number }) {
  return (
    <div className="rounded-lg border p-4">
      <p className="text-xs text-muted-foreground">{label}</p>
      <p className="text-2xl font-semibold">{value.toLocaleString()} 件</p>
    </div>
  );
}
