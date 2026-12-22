import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { ArrowLeft, FileSpreadsheet } from "lucide-react";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { PageHeader } from "@/components/patterns/PageHeader";
import { PageShell } from "@/components/patterns/PageShell";
import {
  markReturnedFromFix,
  RESTORE_SALES_REIMPORT_SINCE_KEY,
} from "@/features/backup-restore/RestoreMissingProducts";
import { commands } from "@/lib/bindings";
import { describeError } from "@/lib/describe-error";
import { unwrapResult } from "@/lib/invoke";
import { queryKeys } from "@/lib/query-keys";
import { countNumbers, NumberedCsvPrepare, PreparedCsvList } from "./import/NumberedCsv";
import { ProductImportDropzone } from "./import/ProductImportDropzone";
import { ProductImportPreview } from "./import/ProductImportPreview";
import { useProductImportFlow } from "./import/useProductImportFlow";

export interface ProductImportPageProps {
  /** 「復元の後に直す品」の一覧の「商品 CSV で入れ直す」から移ったときの品（68 §68.4、UI-01c-D19） */
  fixJan?: { productCode: string; name: string };
}

export function ProductImportPage({ fixJan }: ProductImportPageProps) {
  const flow = useProductImportFlow();
  const { state } = flow;
  const isCommitting = state.status === "committing";
  // 控えを戻したことのある DB か（60 UI-01c-D21）。画面を開くたびに読み直す
  const settings = useQuery({
    queryKey: queryKeys.productImport.settings(),
    queryFn: () =>
      unwrapResult(commands.getSettings(), { source: "commands", cmd: "get_settings" }),
    staleTime: 0,
    refetchOnMount: "always",
    gcTime: 0,
    retry: 0,
  });
  // key があれば戻したことがある（値が空文字でも）。今回の設定をまだ取得できていない間と、読めなかったときは、
  // 戻していないことにしない（取得できて key が無いと分かるまで、案内を出す）
  const fetchedSettings =
    settings.isFetchedAfterMount && settings.isSuccess ? settings.data : undefined;
  const restoredBefore =
    fetchedSettings?.some((setting) => setting.key === RESTORE_SALES_REIMPORT_SINCE_KEY) ?? true;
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

      {fixJan !== undefined && state.status !== "result" ? (
        <section className="space-y-2 rounded-md border p-4" aria-labelledby="fix-jan-guide-title">
          <h2 id="fix-jan-guide-title" className="font-semibold">
            {fixJan.name} の JAN を入れ直します
          </h2>
          <p className="text-sm">
            商品キー <span className="font-mono">{fixJan.productCode}</span>
          </p>
          <ol className="list-decimal space-y-1 pl-5 text-sm">
            <li>
              商品 CSV の {fixJan.name} の行で、「商品コード」の欄に商品キー{" "}
              <span className="font-mono">{fixJan.productCode}</span> を書きます。
            </li>
            <li>同じ行の「JANコード」の欄に、箱にある JAN を書きます。</li>
            <li>
              商品名・売価などのほかの欄は、今の登録と同じ内容にします（CSV の内容で上書きします）。
            </li>
            <li>その商品 CSV を、この画面の「ファイルを選択」で読み込みます。</li>
            <li>
              「既存商品との重複」の表で、<span className="font-mono">{fixJan.productCode}</span>{" "}
              の「上書き」を選びます。
            </li>
            <li>「インポート実行」を押し、確認の「上書きして実行」を押します。</li>
          </ol>
          <p className="text-sm">取り込みが済むと、「復元の後に直す品の一覧へ戻る」が出ます。</p>
        </section>
      ) : null}

      {state.status === "idle" ? (
        <details className="text-sm">
          <summary className="cursor-pointer font-medium">商品CSVの列名を確認する</summary>
          <p className="mt-2">必須の列は、商品コード・商品名・部門ID・売価・原価・税率です。</p>
          <p>
            任意の列は、在庫単位・初期在庫・JANコード・店内コード・メーカー品番・取引先ID・POS在庫連動・PLU対象です。
          </p>
        </details>
      ) : null}

      {state.status === "idle" || state.status === "previewing" ? (
        <ProductImportDropzone
          onReadStart={flow.startRead}
          onFileSelect={flow.selectFile}
          disabled={flow.isOpeningCopy}
        />
      ) : null}

      {state.status === "previewing" && flow.savedPreviewFailure ? (
        <Alert variant="destructive">
          <AlertTitle>
            写しは保存しましたが、内容を表示できませんでした（
            {flow.savedPreviewFailure.file.fileName}）。
          </AlertTitle>
          <AlertDescription>
            <p>{flow.savedPreviewFailure.reason}</p>
            {flow.savedPreviewFailure.canRetry ? (
              <Button type="button" disabled={flow.isOpeningCopy} onClick={flow.retrySavedPreview}>
                写しの内容をもう一度確かめる
              </Button>
            ) : null}
            <Button
              type="button"
              variant="outline"
              onClick={flow.reset}
              disabled={flow.isOpeningCopy}
            >
              一覧へ戻る
            </Button>
          </AlertDescription>
        </Alert>
      ) : state.status === "previewing" ? (
        <p className="text-sm text-muted-foreground">CSVを確認しています...</p>
      ) : null}

      {state.status === "idle" ? (
        <PreparedCsvList
          entries={flow.preparedCsvs}
          error={flow.listError}
          onReload={flow.reloadList}
          isLoading={flow.isLoadingList}
          disabled={flow.isOpeningCopy}
          onOpen={flow.openPreparedCsv}
          onExport={flow.exportPreparedCsv}
        />
      ) : null}

      {state.status === "preview" && state.prepared !== undefined ? (
        <Alert>
          <AlertTitle>
            {state.prepared.origin === "current"
              ? `全 ${state.prepared.rowCount.toLocaleString()} 行を照合しました`
              : "作成した番号入りCSVの内容です"}
          </AlertTitle>
          <AlertDescription className="space-y-3">
            {state.prepared.origin === "current" ? (
              <>
                <p>
                  まだ取り込んでいません。
                  {flow.targetRows.length > 0 && flow.blockedReason === null
                    ? "このPCに登録する場合は、内容を確認して「インポート実行」を押してください。"
                    : null}
                </p>
                {state.prepared.externalNumbers.trim() ? (
                  <details>
                    <summary className="cursor-pointer">
                      対象外行の外部番号（{countNumbers(state.prepared.externalNumbers)} 件）
                    </summary>
                    <p className="break-all whitespace-pre-wrap">
                      {state.prepared.externalNumbers}
                    </p>
                  </details>
                ) : null}
              </>
            ) : (
              <p>確認用です。取り込むには元のCSVを選んで準備してください。</p>
            )}
            <details>
              <summary className="cursor-pointer">CSVの内容を直すとき</summary>
              <p>
                元のCSVを変更して準備し直すと、新しい番号が付くことがあります。このPCで予約した番号はそのまま残ります。番号を保つには、番号入りの写しを書き出し、番号を文字のまま残して直してください。
              </p>
            </details>
            <div className="flex flex-wrap gap-2">
              <Button
                type="button"
                disabled={flow.isReselecting}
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

      {state.status === "preview" && state.prepared === undefined ? (
        <NumberedCsvPrepare
          isReselecting={flow.isReselecting}
          hasOverwrite={state.overwriteCodes.length > 0}
          filename={state.filename}
          previousInput={flow.previousInput}
          onChoose={flow.chooseNumbers}
          externalNumbers={flow.externalNumbers}
          onChange={flow.changeNumbers}
          needsNumberLines={state.preview.needs_number_lines}
          restoredBefore={restoredBefore}
          isPreparing={flow.isPreparing}
          error={flow.prepareError}
          onPrepare={flow.canPrepare ? flow.prepareNumberedCsv : undefined}
        />
      ) : null}

      {state.status === "preview" || state.status === "committing" ? (
        <ProductImportPreview
          filename={state.filename}
          preview={state.preview}
          overwriteCodes={state.overwriteCodes}
          externalNumbers={flow.externalNumbers}
          targetCount={
            state.status === "committing" ? state.targetRows.length : flow.targetRows.length
          }
          isCommitting={isCommitting}
          blockedReason={flow.blockedReason}
          readOnly={state.prepared?.origin === "list"}
          isPreparing={flow.isPreparing}
          onToggleOverwrite={flow.toggleOverwrite}
          onCommit={flow.confirmImport}
          onReadStart={flow.startRead}
          onReadEnd={flow.endRead}
          onReselect={flow.selectFile}
          onReset={state.status === "preview" && !state.prepared ? flow.reset : undefined}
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
              {fixJan !== undefined ? (
                <Button type="button" asChild>
                  {/* 戻った訪問で、一覧が直し終わった結果（最後の 1 品なら 0 件）を出す */}
                  <Link to="/settings/backup" onClick={markReturnedFromFix}>
                    復元の後に直す品の一覧へ戻る
                  </Link>
                </Button>
              ) : null}
              <Button
                type="button"
                variant={fixJan !== undefined ? "outline" : "default"}
                onClick={flow.reset}
              >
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

function ResultCount({ label, value }: { label: string; value: number }) {
  return (
    <div className="rounded-lg border p-4">
      <p className="text-xs text-muted-foreground">{label}</p>
      <p className="text-2xl font-semibold">{value.toLocaleString()} 件</p>
    </div>
  );
}
