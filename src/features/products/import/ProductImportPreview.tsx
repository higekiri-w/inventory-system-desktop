import { useLayoutEffect, useState } from "react";
import { AlertTriangle, CheckCircle2, FileWarning, RefreshCw } from "lucide-react";
import { FilePicker, type PickedFile } from "@/components/FilePicker";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Checkbox } from "@/components/ui/checkbox";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import type { ImportPreview } from "@/lib/bindings";
import { suggestPluTarget } from "../lib/jan-code";

export interface ProductImportPreviewProps {
  filename: string;
  preview: ImportPreview;
  overwriteCodes: string[];
  externalNumbers?: string;
  targetCount: number;
  isCommitting: boolean;
  onToggleOverwrite: (productCode: string, checked: boolean) => void;
  onCommit: () => void;
  onReadStart?: () => void;
  onReadEnd?: () => void;
  onReselect: (file: PickedFile) => void;
  onReset?: () => void;
  /** UI-01c-D8: 要採番の行・番号の衝突がある間は確定できない。理由の文（無ければ確定できる） */
  blockedReason?: string | null;
  /** 一覧で開いた写しの読取り専用 preview（確定と上書きの選択を出さない。60 §60.3） */
  readOnly?: boolean;
  /** 番号入りCSV の準備の間は、選び直し・確定・上書きの選択と確認を待たせる（準備の応答が写しの確認へ進む。60 §60.3） */
  isPreparing?: boolean;
}

const MAX_VISIBLE_ROWS = 50;

export function ProductImportPreview({
  filename,
  preview,
  overwriteCodes,
  externalNumbers = "",
  targetCount,
  isCommitting,
  onToggleOverwrite,
  onCommit,
  onReadStart,
  onReadEnd,
  onReselect,
  onReset,
  blockedReason = null,
  readOnly = false,
  isPreparing = false,
}: ProductImportPreviewProps) {
  const [confirmOpen, setConfirmOpen] = useState(false);
  // 確認の対象が変わったら、重複行の表示件数を保ったまま確認だけをやり直す。
  useLayoutEffect(() => {
    setConfirmOpen(false);
  }, [preview, externalNumbers, blockedReason, readOnly]);
  const overwriteCount = overwriteCodes.length;
  // 既定は 50 件。名指された品が 51 件目以降でも選べるよう、次の 50 件を足して出せる（UI-01c-D5・D6）
  const [visibleDuplicates, setVisibleDuplicates] = useState(MAX_VISIBLE_ROWS);
  const commitDisabled = isCommitting || isPreparing || targetCount === 0 || blockedReason !== null;

  function handleCommitClick() {
    if (overwriteCount > 0) {
      setConfirmOpen(true);
      return;
    }
    onCommit();
  }

  return (
    <div className="space-y-4">
      <div className="grid gap-3 md:grid-cols-5">
        <SummaryCard title="登録対象" value={`${targetCount.toLocaleString()} 件`} tone="success" />
        <SummaryCard title="新規候補" value={`${preview.valid_rows.length.toLocaleString()} 件`} />
        <SummaryCard title="重複" value={`${preview.duplicate_rows.length.toLocaleString()} 件`} />
        <SummaryCard title="エラー" value={`${preview.error_rows.length.toLocaleString()} 件`} />
        <SummaryCard
          title="店内コードが要る行"
          value={`${preview.needs_number_lines.length.toLocaleString()} 件`}
        />
      </div>

      <div className="flex flex-wrap items-center gap-2 text-sm">
        <Badge variant="secondary">ファイル: {filename}</Badge>
        {overwriteCount > 0 ? (
          <Badge className="border-warning bg-warning-emphasis text-primary-foreground">
            上書き {overwriteCount.toLocaleString()} 件
          </Badge>
        ) : null}
      </div>

      {targetCount === 0 && !readOnly && blockedReason === null ? (
        <Alert variant="destructive">
          <AlertTitle>
            {preview.duplicate_rows.length > 0 ? "登録対象は0件です" : "登録できる行がありません"}
          </AlertTitle>
          <AlertDescription>
            {preview.duplicate_rows.length > 0
              ? "更新する商品の「上書き」を選んでください。"
              : preview.error_rows.length > 0
                ? "エラー行の内容を確かめ、CSVを直してファイルを選び直してください。"
                : "見出しだけで商品がありません。データ行のあるCSVを選んでください。"}
          </AlertDescription>
        </Alert>
      ) : null}

      {preview.valid_rows.length > 0 ? (
        <Card>
          <CardHeader>
            <CardTitle>新規登録候補</CardTitle>
          </CardHeader>
          <CardContent>
            <ImportRowsTable rows={preview.valid_rows} />
          </CardContent>
        </Card>
      ) : null}

      {preview.duplicate_rows.length > 0 ? (
        <Card>
          <CardHeader>
            <CardTitle>既存商品との重複</CardTitle>
          </CardHeader>
          <CardContent className="space-y-3">
            {!readOnly ? (
              <Alert>
                <FileWarning className="size-4" aria-hidden="true" />
                <AlertTitle>初期状態では重複行をスキップします</AlertTitle>
                <AlertDescription>
                  表は上書きした場合の内容です。更新する行だけ選択してください。選択していない重複行は登録しません。
                </AlertDescription>
              </Alert>
            ) : null}
            <Table>
              <TableHeader>
                <TableRow>
                  {!readOnly ? <TableHead className="w-24">上書き</TableHead> : null}
                  <TableHead>行</TableHead>
                  <TableHead>商品コード</TableHead>
                  <TableHead>商品名</TableHead>
                  <TableHead className="text-right">売価</TableHead>
                  <SalesHeaders />
                </TableRow>
              </TableHeader>
              <TableBody>
                {preview.duplicate_rows.slice(0, visibleDuplicates).map((row) => {
                  const productCode = row.import_row.product_code;
                  return (
                    <TableRow key={`${String(row.line_no)}-${productCode}`}>
                      {!readOnly ? (
                        <TableCell>
                          <Checkbox
                            aria-label={`${productCode} を上書き`}
                            checked={overwriteCodes.includes(productCode)}
                            disabled={isCommitting || isPreparing}
                            onCheckedChange={(checked) => {
                              setConfirmOpen(false);
                              onToggleOverwrite(productCode, checked === true);
                            }}
                          />
                        </TableCell>
                      ) : null}
                      <TableCell>{row.line_no}</TableCell>
                      <TableCell className="font-mono">{productCode}</TableCell>
                      <TableCell>{row.import_row.name}</TableCell>
                      <TableCell className="text-right">
                        ¥{row.import_row.selling_price.toLocaleString()}
                      </TableCell>
                      <SalesCells
                        salesNumber={row.after_sales_number}
                        pluTarget={row.after_plu_target}
                        posStockSync={row.after_pos_stock_sync}
                        warnings={row.import_row.warnings}
                      />
                    </TableRow>
                  );
                })}
              </TableBody>
            </Table>
            {preview.duplicate_rows.length > visibleDuplicates ? (
              <div className="flex flex-wrap items-center gap-3">
                <p className="text-xs text-muted-foreground">
                  他 {(preview.duplicate_rows.length - visibleDuplicates).toLocaleString()} 件
                </p>
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  onClick={() => {
                    setVisibleDuplicates((count) => count + MAX_VISIBLE_ROWS);
                  }}
                >
                  次の {MAX_VISIBLE_ROWS} 件を表示
                </Button>
              </div>
            ) : null}
          </CardContent>
        </Card>
      ) : null}

      {preview.error_rows.length > 0 ? (
        <Card>
          <CardHeader>
            <CardTitle>エラー行</CardTitle>
          </CardHeader>
          <CardContent className="space-y-3">
            {/* UI-01c-D18: エラー行は直すための一覧なので 50 行の制限に掛けず全件を出す */}
            <p className="text-sm">
              {
                "エラー行は取り込みません。各行の案内を確認してください。CSVを直したときは「ファイルを選び直す」で読み込み直してください"
              }
            </p>
            <Table>
              <TableHeader>
                <TableRow>
                  <TableHead>行</TableHead>
                  <TableHead>内容</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {preview.error_rows.map((row) => (
                  <TableRow key={row.line_no}>
                    <TableCell>{row.line_no}</TableCell>
                    <TableCell>{row.errors.join(" / ")}</TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </CardContent>
        </Card>
      ) : null}

      {blockedReason !== null && !readOnly ? (
        <p id="product-import-blocked-reason" className="text-sm font-medium text-destructive">
          {blockedReason}
        </p>
      ) : null}
      <div className="flex flex-wrap gap-2">
        {readOnly ? null : (
          <Button
            type="button"
            onClick={handleCommitClick}
            disabled={commitDisabled}
            aria-describedby={blockedReason !== null ? "product-import-blocked-reason" : undefined}
          >
            {isCommitting ? "インポート中..." : "インポート実行"}
          </Button>
        )}
        <FilePicker
          onReadStart={onReadStart}
          onReadEnd={onReadEnd}
          accept=".csv,.txt"
          ariaLabel="ファイルを選び直す（商品マスタCSV）"
          buttonLabel="ファイルを選び直す"
          buttonIcon={<RefreshCw aria-hidden="true" />}
          dialogFilterName="CSV / TXT"
          dropEnabled={false}
          disabled={isCommitting || isPreparing}
          onSelect={onReselect}
        />
        {onReset ? (
          <Button
            type="button"
            variant="outline"
            onClick={onReset}
            disabled={isCommitting || isPreparing}
          >
            ファイルの選択へ戻る
          </Button>
        ) : null}
      </div>

      <AlertDialog open={confirmOpen} onOpenChange={setConfirmOpen}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>選択した重複行を上書きしますか</AlertDialogTitle>
            <AlertDialogDescription>
              {overwriteCount.toLocaleString()}{" "}
              件の既存商品をCSVの内容で更新します。選択していない重複行はスキップします。
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>キャンセル</AlertDialogCancel>
            <AlertDialogAction
              variant="destructive"
              disabled={commitDisabled || readOnly}
              onClick={() => {
                setConfirmOpen(false);
                onCommit();
              }}
            >
              上書きして実行
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  );
}

function SummaryCard({ title, value, tone }: { title: string; value: string; tone?: "success" }) {
  return (
    <Card>
      <CardContent className="flex items-center gap-3 p-4">
        {tone === "success" ? (
          <CheckCircle2 className="size-5 text-success-emphasis" aria-hidden="true" />
        ) : null}
        <div>
          <p className="text-xs text-muted-foreground">{title}</p>
          <p className="text-lg font-semibold">{value}</p>
        </div>
      </CardContent>
    </Card>
  );
}

function ImportRowsTable({ rows }: { rows: ImportPreview["valid_rows"] }) {
  return (
    <Table>
      <TableHeader>
        <TableRow>
          <TableHead>行</TableHead>
          <TableHead>商品コード</TableHead>
          <TableHead>商品名</TableHead>
          <TableHead>部門ID</TableHead>
          <TableHead className="text-right">売価</TableHead>
          <SalesHeaders />
        </TableRow>
      </TableHeader>
      <TableBody>
        {rows.slice(0, MAX_VISIBLE_ROWS).map((row) => {
          const salesNumber = row.instore_code ?? row.jan_code;
          return (
            <TableRow key={`${String(row.line_no)}-${row.product_code}`}>
              <TableCell>{row.line_no}</TableCell>
              <TableCell className="font-mono">{row.product_code}</TableCell>
              <TableCell>{row.name}</TableCell>
              <TableCell>{row.department_id}</TableCell>
              <TableCell className="text-right">¥{row.selling_price.toLocaleString()}</TableCell>
              <SalesCells
                salesNumber={salesNumber}
                pluTarget={
                  row.plu_target ?? (row.jan_code !== null && suggestPluTarget(salesNumber))
                }
                posStockSync={row.pos_stock_sync ?? true}
                warnings={row.warnings}
              />
            </TableRow>
          );
        })}
      </TableBody>
    </Table>
  );
}

function SalesHeaders() {
  return (
    <>
      <TableHead>販売番号</TableHead>
      <TableHead>レジ登録対象</TableHead>
      <TableHead>在庫連動</TableHead>
    </>
  );
}

function SalesCells({
  salesNumber,
  pluTarget,
  posStockSync,
  warnings = [],
}: {
  salesNumber: string | null;
  pluTarget: boolean;
  posStockSync: boolean;
  warnings?: string[];
}) {
  return (
    <>
      <TableCell className="font-mono">{salesNumber ?? "なし"}</TableCell>
      <TableCell>
        <div className="space-y-1">
          <span>{pluTarget ? "対象" : "対象外"}</span>
          {warnings.map((warning) => (
            <span key={warning} className="flex items-start gap-1 text-xs text-warning-emphasis">
              <AlertTriangle className="mt-0.5 size-3 shrink-0" aria-hidden="true" />
              {warning}
            </span>
          ))}
        </div>
      </TableCell>
      <TableCell>{posStockSync ? "連動あり" : "連動なし"}</TableCell>
    </>
  );
}
