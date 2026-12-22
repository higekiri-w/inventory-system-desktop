// src/features/products/import/NumberedCsv.tsx
//
// UI-01c: 番号入りCSV（店内コードを入れた写し）の準備と一覧（60 §60.3・§60.4、D-188）。
// 準備は BIZ が写しを保存し、読み戻して全行を照合する（30 §4.8）。画面は結果を出すだけで、番号を作らない。

import { useId } from "react";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Label } from "@/components/ui/label";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import type { PreparedInstoreCsvEntry } from "@/lib/bindings";

const MAX_LISTED_LINES = 20;

/** 貼り付けた外部番号の件数（空の行は数えない。確かめは BIZ が行う） */
export function countNumbers(text: string): number {
  return text.split("\n").filter((line) => line.trim() !== "").length;
}

export interface NumberedCsvPrepareProps {
  /** 店内コードが要る行（元の CSV の行番号）。空なら、番号を変えずに照合と写しの保存だけを行う */
  needsNumberLines: number[];
  /** 控えを戻したことのある DB（読めなかったときも真）。要採番の行があれば直し方の案内を出す（UI-01c-D21） */
  restoredBefore: boolean;
  hasOverwrite: boolean;
  isReselecting: boolean;
  isPreparing: boolean;
  error: string | null;
  onPrepare?: () => void;
  filename: string;
  previousInput: { filename: string; externalNumbers: string } | null;
  onChoose: (inherit: boolean) => void;
  externalNumbers: string;
  onChange: (value: string) => void;
}

/** 元CSVの対象外番号は準備せずに取り込むときも照合する（UI-01c-D8）。 */
export function NumberedCsvPrepare({
  needsNumberLines,
  restoredBefore,
  hasOverwrite,
  isReselecting,
  isPreparing,
  error,
  onPrepare,
  filename,
  previousInput,
  onChoose,
  externalNumbers,
  onChange,
}: NumberedCsvPrepareProps) {
  const fieldId = useId();
  const listed = needsNumberLines.slice(0, MAX_LISTED_LINES);
  const rest = needsNumberLines.length - listed.length;

  return (
    <Card>
      <CardHeader>
        <CardTitle>
          {needsNumberLines.length > 0
            ? "店内コードが要る行があります"
            : onPrepare
              ? "番号を変えずに写しを保存できます"
              : "取り込む番号の確認"}
        </CardTitle>
      </CardHeader>
      <CardContent className="space-y-3">
        {needsNumberLines.length > 0 ? (
          <p className="text-sm">
            {needsNumberLines.length.toLocaleString()} 行（{listed.join("、")} 行目
            {rest > 0 ? ` ほか ${rest.toLocaleString()} 行` : ""}
            ）は、JANコードが無いか、同じJANコードの商品がこのCSVにあるため、店内コードが要ります。「番号入りCSVを準備」を押すと、店内コードを入れた写しを作り、全部の行を元のCSVと照らし合わせます。元のファイルは変わりません。
          </p>
        ) : onPrepare ? (
          <p className="text-sm">
            このCSVには店内コードが入っていて、新しく店内コードが要る行はありません。「番号入りCSVを準備」を押すと、番号を変えずに写しを作り、全部の行を元のCSVと照らし合わせます。写しは一覧に残り、「USB
            などへ書き出す」で保存できます。元のファイルは変わりません。
          </p>
        ) : null}
        {needsNumberLines.length > 0 && restoredBefore ? (
          <section
            className="space-y-2 rounded-md border p-4 text-sm"
            aria-labelledby={`${fieldId}-restored`}
          >
            <h3 id={`${fieldId}-restored`} className="font-semibold">
              控え（バックアップ）を戻した後に、前にも準備したCSVを選んだとき
            </h3>
            <p>
              控えを戻すと、前に準備したCSVと番号の対応が失われることがあります。商品コードもJANコードも空の行は、同じCSVでも新しい番号が付くことがあります。その行の品がもう登録されているときは、そのまま取り込むと、同じ品がもう
              1 つ登録されることがあります。
            </p>
            <p>
              商品コードもJANコードも空の行で、品がもう登録されているものは、「商品検索・一覧」でその品の商品コードを確かめて、元のCSVの「商品コード」の欄に書いてください。「一括インポート」に戻り、「ファイルを選択」で直したCSVを読み込んでください。その行が「既存商品との重複」に出るか確かめてください。「エラー行」に出たときは、その行の案内に従ってください。対象外行の外部番号を入力していた場合は、もう一度入力してください。まだ登録していない品の行は、そのままで構いません。「インポート実行」を押す前に、画面上部の「新規候補」の件数が、今回新しく登録する品の数と合うか確かめてください。
            </p>
          </section>
        ) : null}
        {previousInput ? (
          <Alert>
            <AlertTitle>前のCSVと内容が違います</AlertTitle>
            <AlertDescription className="gap-2 break-all">
              <p>
                前のCSV {previousInput.filename}（対象外行の外部番号{" "}
                {countNumbers(previousInput.externalNumbers).toLocaleString()} 件）
              </p>
              <p>今回のCSV {filename}</p>
              <p>同じ元の表を直した場合は、前の番号を引き継いで内容を確かめてください。</p>
              <div className="flex flex-wrap gap-2">
                <Button
                  type="button"
                  variant="outline"
                  onClick={() => {
                    onChoose(true);
                  }}
                >
                  前の番号を引き継ぐ
                </Button>
                <Button
                  type="button"
                  variant="outline"
                  onClick={() => {
                    onChoose(false);
                  }}
                >
                  別の取込みとして空で始める
                </Button>
              </div>
            </AlertDescription>
          </Alert>
        ) : (
          <div className="space-y-1">
            <Label htmlFor={fieldId}>対象外行の外部番号（任意）</Label>
            <textarea
              id={fieldId}
              className="min-h-24 w-full rounded-md border border-input bg-transparent px-3 py-2 font-mono text-sm outline-none focus-visible:ring-[3px] focus-visible:ring-ring"
              value={externalNumbers}
              disabled={isPreparing}
              aria-describedby={`${fieldId}-help`}
              onChange={(event) => {
                onChange(event.target.value);
              }}
            />
            <p id={`${fieldId}-help`} className="text-sm text-muted-foreground">
              このCSVに入れなかった行の番号（JANコードなど）が元の表にあれば、1 行に 1
              つずつ貼り付けてください。準備や取り込みのときに番号の重なりを確かめます（写しには出ません）。入力した番号:{" "}
              {countNumbers(externalNumbers).toLocaleString()} 件
            </p>
          </div>
        )}
        {error !== null ? (
          <Alert variant="destructive">
            <AlertTitle>番号入りCSVを準備できませんでした</AlertTitle>
            <AlertDescription className="break-all whitespace-pre-wrap">{error}</AlertDescription>
          </Alert>
        ) : null}
        {onPrepare && hasOverwrite ? <p>準備後に、上書きする商品を選び直してください。</p> : null}
        {onPrepare ? (
          <Button
            type="button"
            disabled={isPreparing || isReselecting || previousInput !== null}
            onClick={onPrepare}
          >
            {isPreparing ? "準備しています..." : "番号入りCSVを準備"}
          </Button>
        ) : null}
      </CardContent>
    </Card>
  );
}

export interface PreparedCsvListProps {
  entries: PreparedInstoreCsvEntry[];
  error: string | null;
  onReload: () => void;
  isLoading: boolean;
  disabled: boolean;
  onOpen: (fileName: string) => void;
  onExport: (fileName: string) => void;
}

/** 準備に成功した番号入りCSV の一覧（新しい順）。選んだ写しを確かめ直すか、外へ書き出す */
export function PreparedCsvList({
  entries,
  disabled,
  onOpen,
  onExport,
  error,
  onReload,
  isLoading,
}: PreparedCsvListProps) {
  if (error !== null)
    return (
      <Alert variant="destructive">
        <AlertTitle>作成した番号入りCSVの一覧を読めませんでした</AlertTitle>
        <AlertDescription>
          <p>{error}</p>
          <Button type="button" disabled={isLoading} onClick={onReload}>
            一覧を読み直す
          </Button>
        </AlertDescription>
      </Alert>
    );
  if (entries.length === 0) return null;
  return (
    <Card>
      <CardHeader>
        <CardTitle>作成した番号入りCSV</CardTitle>
      </CardHeader>
      <CardContent className="space-y-3">
        <p className="text-sm text-muted-foreground">
          新しい順に並んでいます。店のPCへ運ぶときは「USB
          などへ書き出す」で保存し、そのファイルをこの画面で選んで取り込みます。
        </p>
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>作成日時</TableHead>
              <TableHead>ファイル名</TableHead>
              <TableHead className="text-right">操作</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {entries.map((entry) => (
              <TableRow key={entry.file_name}>
                <TableCell className="tabular-nums">{entry.created_at}</TableCell>
                <TableCell className="font-mono text-sm break-all whitespace-normal">
                  {entry.file_name}
                </TableCell>
                <TableCell>
                  <div className="flex flex-wrap justify-end gap-2">
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      disabled={disabled}
                      aria-label={`内容を確かめる: ${entry.file_name}`}
                      onClick={() => {
                        onOpen(entry.file_name);
                      }}
                    >
                      内容を確かめる
                    </Button>
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      disabled={disabled}
                      aria-label={`USB などへ書き出す: ${entry.file_name}`}
                      onClick={() => {
                        onExport(entry.file_name);
                      }}
                    >
                      USB などへ書き出す
                    </Button>
                  </div>
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </CardContent>
    </Card>
  );
}
