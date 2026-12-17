import {
  AlertCircle,
  AlertTriangle,
  Ban,
  CheckCircle2,
  CircleDashed,
  ListChecks,
  Loader2,
} from "lucide-react";
import type { ReactNode } from "react";
import { Link } from "@tanstack/react-router";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { SettlementNoticeList } from "@/features/csv-import/components/PreviewStep";
import { RecheckTargets } from "@/features/csv-import/components/ResultStep";
import { UnresolvedRowsTable } from "@/features/csv-import/components/UnresolvedRowsTable";
import { allAnswered, type RowChoice, type RowChoices } from "@/features/csv-import/types";
import type {
  DailyReportSdScan,
  EjImportResult,
  RegisterSdBulkItemDto,
  RegisterSdBulkResponse,
  RegisterSdEjSummary,
  RetryKind,
} from "@/lib/bindings";
import { formatMoney } from "./DailyReportRollbackConfirmDialog";

/// 55 UI-07-D17: 締めの一括取込みの操作と結果と、控えの画面（UI-09c）への link。
/// 状態は色だけで示さず、日本語の label と icon を併用する

/** 押せる条件: 日報の NotImported が 1 件以上か、EJ の 4 つの数か Z004 の 2 つの数のどれかが 1 以上 */
export function canBulkImport(scan: DailyReportSdScan): boolean {
  const ej = scan.ej;
  return (
    scan.candidates.some((candidate) => candidate.status === "NotImported") ||
    (ej !== null &&
      ej.new_count + ej.held_count + ej.conflict_count + ej.unreadable_file_count > 0) ||
    scan.z004_new_count + scan.z004_unreadable_count > 0
  );
}

/** 残りの Z004 の全部の選ぶ行に答えたか（答えていない file がある間は押せない。55 UI-07-D17） */
export function allSdAnswered(
  scan: DailyReportSdScan,
  answers: Readonly<Record<string, RowChoices>>,
): boolean {
  return scan.z004_unresolved.every((file) =>
    allAnswered(file.rows, answers[file.file_hash] ?? {}),
  );
}

/**
 * Z004 の file の名指し: 精算日と file 名（`sd_relative_path` の最後の要素）。同じ日の別の精算（SPEC-STK-CNT-D4）を
 * 選ぶ行の表の見出しと結果の行で見分ける（55 UI-07-D17）。精算日が無ければ file 名だけ。
 * ponytail: 別の folder（`XZ` と `XZ_BKUP`）に同じ名前で中身の違う file があると見分けられない。起きたら相対 path を出す
 */
function z004Name(settlementDate: string | null, sdRelativePath: string): string {
  const fileName = sdRelativePath.split("\\").pop() ?? sdRelativePath;
  return settlementDate === null ? fileName : `${settlementDate}（${fileName}）`;
}

/** 一覧の下の Z004 の行（EJ の行と同じ形。TD-997）と読めない Z004 の文（0 は出さない） */
export function SdZ004SummaryLine({
  newCount,
  unreadableCount,
}: {
  newCount: number;
  unreadableCount: number;
}) {
  return (
    <div className="space-y-1 text-sm" aria-label="商品別の売上（Z004）">
      <p>
        {newCount > 0
          ? `商品別の売上（Z004）: 取り込める売上 ${newCount.toLocaleString()} 本`
          : "商品別の売上（Z004）: 新しい売上はありません"}
      </p>
      {unreadableCount > 0 && (
        <p>{`読めない商品別の売上（Z004）のファイルが ${unreadableCount.toLocaleString()} 本あります`}</p>
      )}
    </div>
  );
}

const HELD_TEXT = (count: number) =>
  `最後の控え ${count.toLocaleString()} 件は、レジがまだ書き足すファイルの最後のため、今回は入れていません。次に SD を読んだときにもう一度確かめます（店の操作は要りません）`;

/** 一覧の下の EJ の行（`scan.ej` が null なら出さない） */
export function SdEjSummaryLine({ summary }: { summary: RegisterSdEjSummary | null }) {
  if (summary === null) return null;
  return (
    <div className="space-y-1 text-sm" aria-label="レシートの控え（EJ）">
      <p>
        {summary.new_count > 0
          ? `レシートの控え（EJ）: 新しい控え ${summary.new_count.toLocaleString()} 件`
          : "レシートの控え（EJ）: 新しい控えはありません"}
      </p>
      {summary.unreadable_file_count > 0 && (
        <p>{`読めない EJ のファイルが ${summary.unreadable_file_count.toLocaleString()} 本あります`}</p>
      )}
      {summary.conflict_count > 0 && (
        <p>{`同じ番号で中身の違う控えが ${summary.conflict_count.toLocaleString()} 件あり、取り込みません`}</p>
      )}
      {summary.held_count > 0 && (
        <p className="text-muted-foreground">{HELD_TEXT(summary.held_count)}</p>
      )}
    </div>
  );
}

type Outcome = RegisterSdBulkItemDto["outcome"];

const OUTCOME_LABEL: Record<
  Exclude<Outcome["type"], "ImportedEj">,
  { label: string; icon: ReactNode }
> = {
  ImportedDailyReport: { label: "取り込みました", icon: <CheckCircle2 aria-hidden="true" /> },
  ImportedZ004: { label: "取り込みました", icon: <CheckCircle2 aria-hidden="true" /> },
  Skipped: { label: "取り込みませんでした", icon: <Ban aria-hidden="true" /> },
  NeedsIndividualConfirmation: {
    label: "1 件ずつ確かめてください",
    icon: <ListChecks aria-hidden="true" />,
  },
  Failed: { label: "ここで止まりました", icon: <AlertCircle aria-hidden="true" /> },
  NotAttempted: { label: "取り込んでいません", icon: <CircleDashed aria-hidden="true" /> },
};

function Label({ icon, label }: { icon: ReactNode; label: string }) {
  return (
    <span className="inline-flex items-center gap-1 font-medium [&_svg]:size-4">
      {icon}
      {label}
    </span>
  );
}

/**
 * EJ の結果のうち欠け以外の名指し（読めない file・食い違い・保留）。件数が 0 の項目は出さない。
 * 控えの画面（UI-09c-D5）も同じ文で名指す（TD-310）
 */
export function EjNotes({ result }: { result: EjImportResult }) {
  const savedConflicts = result.conflicts.filter((conflict) => conflict.saved);
  const unsavedConflicts = result.conflicts.filter((conflict) => !conflict.saved);
  const more = result.conflict_count - result.conflicts.length;
  const numbers = (list: typeof result.conflicts) =>
    list.map((conflict) => conflict.record_no).join("、");
  return (
    <>
      {result.unreadable_files.map((name) => (
        <p key={name}>
          {`読めないファイル ${name}: SD を差し直してもう一度読むか、「EJ のファイルを選んで取り込む」で PC の写しを選んでください`}
        </p>
      ))}
      {savedConflicts.length > 0 && (
        <>
          <p>{`記録 ${numbers(savedConflicts)}: 前に取り込んだ控えと食い違う控えがあったため、前の控えを残しました。続くときは開発者に知らせてください`}</p>
          {/* saved が true の番号だけ（false はどの文も保存していないので見られる控えが無い） */}
          <p className="flex flex-wrap items-center gap-x-2">
            <span>前の控えは「レシートの控え」で見られます:</span>
            {savedConflicts.map((conflict) => (
              <Link
                key={`${conflict.machine_prefix}-${conflict.record_no}`}
                to="/reports/receipts"
                search={{ no: conflict.record_no }}
                className="text-primary underline underline-offset-4"
              >
                {conflict.record_no}
              </Link>
            ))}
          </p>
        </>
      )}
      {unsavedConflicts.length > 0 && (
        <p>{`記録 ${numbers(unsavedConflicts)}: 同じ番号の控えが食い違っていたため、保存していません。続くときは開発者に知らせてください`}</p>
      )}
      {more > 0 && <p>{`ほか ${more.toLocaleString()} 件`}</p>}
      {/* 保留は毎日の補足の文（注意の色と icon を付けない） */}
      {result.held_count > 0 && (
        <p className="text-muted-foreground">{HELD_TEXT(result.held_count)}</p>
      )}
    </>
  );
}

export function inserted(result: EjImportResult, prefix = ""): string {
  return result.inserted_count > 0
    ? `${prefix}控え ${result.inserted_count.toLocaleString()} 件を取り込みました`
    : `${prefix}新しい控えはありませんでした`;
}

function EjRow({
  result,
  manual,
  onChooseEjFiles,
}: {
  result: EjImportResult;
  manual: { result: EjImportResult | null; error: string | null; pending: boolean };
  onChooseEjFiles: () => void;
}) {
  // 欠けは保存の後の全期間の値なので、手で選んだ後はその結果の欠けが今の欠け
  const gaps = (manual.result ?? result).gaps;
  // 読めない file は一括の結果と手で選んだ結果のどちらにあっても、選び直す操作がここにしか無い
  const showChoose =
    gaps.length > 0 ||
    result.unreadable_files.length > 0 ||
    (manual.result?.unreadable_files.length ?? 0) > 0;
  return (
    <li className="space-y-1 p-3 text-sm">
      <p className="font-medium">レシートの控え（EJ）</p>
      <Label icon={<CheckCircle2 aria-hidden="true" />} label={inserted(result)} />
      {gaps.map((gap) => (
        <p key={`${gap.machine_prefix}-${gap.from_no}`}>
          {gap.from_no === gap.to_no
            ? `記録 ${gap.from_no} の控えがありません`
            : `記録 ${gap.from_no}〜${gap.to_no} の控えがありません`}
        </p>
      ))}
      <EjNotes result={result} />
      {showChoose && (
        <Button variant="outline" size="sm" onClick={onChooseEjFiles} disabled={manual.pending}>
          {manual.pending && <Loader2 className="animate-spin text-ongoing" aria-hidden="true" />}
          EJ のファイルを選んで取り込む
        </Button>
      )}
      {manual.error !== null && (
        <p className="flex items-start gap-2 font-medium text-destructive" role="alert">
          <AlertCircle className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
          <span>{manual.error}</span>
        </p>
      )}
      {manual.result !== null && (
        <div className="space-y-1" role="status">
          <Label
            icon={<CheckCircle2 aria-hidden="true" />}
            label={inserted(manual.result, "選んだファイルから")}
          />
          <EjNotes result={manual.result} />
        </div>
      )}
    </li>
  );
}

function ItemRow({
  item,
  busy,
  onConfirmCandidate,
}: {
  item: RegisterSdBulkItemDto;
  busy: boolean;
  onConfirmCandidate: (candidateKey: string) => void;
}) {
  const { outcome, source } = item;
  if (outcome.type === "ImportedEj") return null;
  // 取り込まなかった行のある Z004 を「取り込みました」と出さない（読み直しでは同じ hash で二度と出ない）
  const partial = outcome.type === "ImportedZ004" && outcome.status === "completed_partial";
  const status = partial
    ? { label: "一部を取り込みました", icon: <AlertTriangle aria-hidden="true" /> }
    : OUTCOME_LABEL[outcome.type];
  const title =
    source.type === "DailyReport"
      ? `日報 ${source.report_date ?? "日付の読めない日報"}`
      : source.type === "Z004"
        ? `商品別の売上（Z004） ${z004Name(source.settlement_date, source.sd_relative_path)}`
        : "";
  return (
    <li className="space-y-1 p-3 text-sm">
      <div className="flex flex-wrap items-center gap-3">
        <span className="font-medium">{title}</span>
        <Label icon={status.icon} label={status.label} />
      </div>
      {outcome.type === "ImportedDailyReport" && (
        <p>{`総売上 ${formatMoney(outcome.gross_amount)} / 純売上 ${formatMoney(outcome.net_amount)}`}</p>
      )}
      {outcome.type === "ImportedZ004" && (
        <>
          <p>{`${outcome.total_items.toLocaleString()} 件 / 合計 ${formatMoney(outcome.total_amount)}`}</p>
          {partial && (
            <p className="flex flex-wrap items-center gap-x-2">
              <span>{`取り込まなかった行が ${outcome.skipped_count.toLocaleString()} 件あります`}</span>
              <Link
                to="/csv-import/records/$importId"
                params={{ importId: String(outcome.csv_import_id) }}
                search={{ returnTo: "/csv-import?tab=daily-report" }}
                className="text-primary underline underline-offset-4"
              >
                取り込まなかった行を見る
              </Link>
            </p>
          )}
          {(outcome.settlement_gaps.length > 0 || outcome.settlement_date_after_today) && (
            <SettlementNoticeList
              gaps={outcome.settlement_gaps}
              dateAfterToday={outcome.settlement_date_after_today}
            />
          )}
          <RecheckTargets targets={outcome.recheck_targets} />
        </>
      )}
      {(outcome.type === "Skipped" || outcome.type === "Failed") && <p>{outcome.message}</p>}
      {outcome.type === "NeedsIndividualConfirmation" && source.type === "DailyReport" && (
        <>
          <p>
            同じ日に精算回数の分からない取込みがあるため、まとめては取り込みませんでした。「確認する」から
            1 件ずつ取り込んでください。
          </p>
          <Button
            variant="outline"
            size="sm"
            disabled={busy}
            onClick={() => {
              onConfirmCandidate(source.candidate_key);
            }}
          >
            確認する
          </Button>
        </>
      )}
    </li>
  );
}

export function SdBulkImport({
  scan,
  answers,
  busy,
  importing,
  response,
  retry,
  ejManual,
  onAnswer,
  onBulkImport,
  onChooseEjFiles,
  onConfirmCandidate,
}: {
  scan: DailyReportSdScan;
  /** Z004 の選ぶ行への答え（file の hash ごと） */
  answers: Readonly<Record<string, RowChoices>>;
  onAnswer: (fileHash: string, lineNo: number, choice: RowChoice) => void;
  /** 応答を待つ間（ボタンを押せない） */
  busy: boolean;
  /** 一括の応答を待つ間 */
  importing: boolean;
  response: RegisterSdBulkResponse | null;
  /** 最後の一括のやり直し方（scan の表示の `bulk_retry`。応答の無い一覧でも保つ） */
  retry: RetryKind | null;
  ejManual: { result: EjImportResult | null; error: string | null; pending: boolean };
  onBulkImport: () => void;
  onChooseEjFiles: () => void;
  /** 「1 件ずつ確かめてください」の行の「確認する」（保持中の scan_token で個別の preview へ） */
  onConfirmCandidate: (candidateKey: string) => void;
}) {
  // やり直し方は BIZ の値 1 つで選ぶ（message の文字列で分けない。TD-1247 (2)）。押し直せるのは press_again だけで、
  // reread（と知らない値）は新しい読取りまで押せない。press_again は止まったときだけ返るので、残りが無くても押せる
  const rejectedWhole = retry !== null && response?.items.length === 0;
  const importedDates =
    response?.items.flatMap((item) =>
      item.outcome.type === "ImportedDailyReport" ? [item.outcome.report_date] : [],
    ) ?? [];
  const lastImportedDate = importedDates[importedDates.length - 1];
  return (
    <div className="space-y-3" aria-label="まとめて取り込む">
      {/* 止まったときは上の文が押し直しを指すので、畳んだ scan に残りが見えなくても押せる（EJ だけの失敗等） */}
      {scan.z004_unresolved.map((file) => (
        <UnresolvedRowsTable
          key={file.file_hash}
          rows={file.rows}
          choices={answers[file.file_hash] ?? {}}
          onChoose={(lineNo, choice) => {
            onAnswer(file.file_hash, lineNo, choice);
          }}
          disabled={busy}
          groupKey={file.file_hash}
          title={`商品別の売上（Z004） ${z004Name(file.settlement_date, file.sd_relative_path)}: どの品の売上かを選んでください`}
        />
      ))}
      <Button
        onClick={onBulkImport}
        disabled={
          busy ||
          (retry !== null && retry !== "press_again") ||
          !allSdAnswered(scan, answers) ||
          !(retry === "press_again" || canBulkImport(scan))
        }
      >
        {importing && <Loader2 className="animate-spin text-ongoing" aria-hidden="true" />}
        {importing ? "取り込んでいます…" : "まとめて取り込む"}
      </Button>
      {(response !== null || retry !== null) && (
        <div className="space-y-3" role="status">
          {retry === "press_again" && (
            <Alert variant="destructive">
              <AlertCircle aria-hidden="true" />
              <AlertDescription>
                途中で止まりました。取り込めた分は残っています。原因を直してから、もう一度「まとめて取り込む」を押してください。
              </AlertDescription>
            </Alert>
          )}
          {retry === "reread" && (
            <Alert variant="destructive">
              <AlertCircle aria-hidden="true" />
              <AlertDescription>
                {rejectedWhole
                  ? "SD を読んだ後に、取り込む売上か商品の登録が変わったため、何も取り込んでいません。「SD から読む」でもう一度読んでください。"
                  : "取り込めた分は残っています。「SD から読む」でもう一度読んでください。"}
              </AlertDescription>
            </Alert>
          )}
          {response && (
            <>
              <ul className="divide-y rounded-md border" aria-label="まとめて取り込んだ結果">
                {response.items.map((item) =>
                  item.outcome.type === "ImportedEj" ? (
                    <EjRow
                      key="ej"
                      result={item.outcome}
                      manual={ejManual}
                      onChooseEjFiles={onChooseEjFiles}
                    />
                  ) : item.source.type === "Ej" ? (
                    <li key="ej" className="space-y-1 p-3 text-sm">
                      <div className="flex flex-wrap items-center gap-3">
                        <span className="font-medium">レシートの控え（EJ）</span>
                        <Label
                          icon={OUTCOME_LABEL[item.outcome.type].icon}
                          label={OUTCOME_LABEL[item.outcome.type].label}
                        />
                      </div>
                      {item.outcome.type === "Failed" && <p>{item.outcome.message}</p>}
                    </li>
                  ) : (
                    <ItemRow
                      key={
                        item.source.type === "DailyReport"
                          ? item.source.candidate_key
                          : item.source.sd_relative_path
                      }
                      item={item}
                      busy={busy}
                      onConfirmCandidate={onConfirmCandidate}
                    />
                  ),
                )}
              </ul>
              <div className="flex flex-wrap gap-2">
                <Button asChild variant="outline">
                  <Link
                    to="/reports/daily"
                    search={lastImportedDate ? { date: lastImportedDate } : {}}
                  >
                    日次売上を見る
                  </Link>
                </Button>
                <Button asChild variant="outline">
                  <Link to="/reports/receipts">レシートの控えを見る</Link>
                </Button>
              </div>
            </>
          )}
        </div>
      )}
    </div>
  );
}
