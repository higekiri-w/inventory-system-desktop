// src/features/products/paper/InstoreBarcodePrintBar.tsx
//
// 67 §67.12a: 選んだ品の店内コードの表とラベルを刷る入口（商品検索・一覧と PLU書出しの未反映の一覧の上）。
// 押すたびに選んだ品の商品コードだけで get_instore_barcodes を呼び、押した時点の DB で照合する。
// 押した時点の選択・用紙・刷り始める面を 1 組で持ち、その組で紙を描く。手順は日報と同じ usePrintFlow。
// 照合できた品には「番号を照合できました」、除く品には品名（無ければ商品コード）・番号と理由ごとの文と直し方を出す。
// 全部を除いたときは印刷へ進まない。読むだけなので、取消と刷り直しでも番号は変わらない。
// 照合の結果と読取りの失敗は押した時点の選択のもので、選択が変わったら消す（TD-1545）。

import { Link } from "@tanstack/react-router";
import { useId, useState, type ReactNode } from "react";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { usePrintFlow } from "@/features/daily-sales/hooks/usePrintFlow";
import {
  commands,
  type AssignmentRefusalReason,
  type InstoreBarcodeExcluded,
  type InstoreBarcodes,
  type InstoreBarcodeVerified,
} from "@/lib/bindings";
import { describeError } from "@/lib/describe-error";
import { unwrapResult } from "@/lib/invoke";

import { InstoreCodeTableSheet, InstoreLabelSheet } from "./InstoreBarcodeSheets";
import {
  LABEL_PAPERS,
  labelPaperOf,
  parseStartFace,
  startFaceMessage,
  type LabelPaper,
  type LabelPaperId,
} from "./label-papers";

type Printing =
  | { kind: "table"; items: InstoreBarcodeVerified[] }
  | { kind: "label"; items: InstoreBarcodeVerified[]; paper: LabelPaper; startFace: number };

// ponytail: 割当不一致の文と導線は、②-1（PR #391）の除く品の表示の部品が 67 §67.9 に入れた後、
// 同期でその部品に載せ替える（packet S2 の 3）。それまでは原因の語だけを持つ最小の形
const ASSIGNMENT_CAUSES: Record<AssignmentRefusalReason, string> = {
  product_missing: "この番号の商品が見つかりません",
  reservation_missing: "この番号の予約が見つかりません",
  mismatch: "この番号の予約と商品の割当が食い違っています",
};

const linkClass = "font-medium text-primary underline underline-offset-4";

/** 除く理由ごとの画面の文と直し方（67 §67.12a の表） */
function excludedTexts(item: InstoreBarcodeExcluded): { reason: string; fix: ReactNode } {
  switch (item.reason) {
    case "no_instore_code":
      return {
        reason: "店内コードがまだありません",
        fix: (
          <>
            同じ元JAN の品と一緒に、番号入りCSV を準備して取り込むと番号が付きます。{" "}
            <Link to="/products/import" className={linkClass}>
              一括インポート
            </Link>
          </>
        ),
      };
    case "standalone":
      return {
        reason: "店内コードがまだありません",
        fix: `この品は今の販売番号 ${item.original_jan ?? ""} で売る品で、店内コードの表とラベルの対象ではありません`,
      };
    case "product_missing":
      return { reason: "商品が見つかりません", fix: "一覧を読み直して、選び直してください" };
    case "assignment_mismatch":
      return {
        reason: `割当不一致: ${item.assignment ? ASSIGNMENT_CAUSES[item.assignment.reason] : ""}`,
        fix: (
          <>
            <Link to="/settings/backup" className={linkClass}>
              バックアップ・復元
            </Link>{" "}
            『復元の後に直す品』にこの品がない場合は、印刷せず管理者に知らせてください
          </>
        ),
      };
    case "invalid_number":
      return {
        reason:
          item.instore_code !== null
            ? "店内コードの形が正しくありません"
            : item.original_jan !== null
              ? `元JAN ${item.original_jan} は販売番号に使えません`
              : "この品には販売番号がありません",
        fix: "この品は刷りません。管理者に知らせてください",
      };
  }
}

function BarcodeResult({ result }: { result: InstoreBarcodes }) {
  return (
    <div role="status" aria-label="照合の結果" className="space-y-2 text-sm">
      {result.verified.length > 0 && (
        <ul className="space-y-1">
          {result.verified.map((item) => (
            <li key={item.product_code}>
              <span className="font-medium">{item.name}</span>
              {`（${item.instore_code}）：番号を照合できました`}
            </li>
          ))}
        </ul>
      )}
      {result.excluded.length > 0 && (
        <div className="space-y-1">
          <p className="font-medium">次の品は刷りません。</p>
          <ul className="space-y-2">
            {result.excluded.map((item) => {
              const { reason, fix } = excludedTexts(item);
              return (
                <li key={item.product_code}>
                  <span className="font-medium">{item.name ?? item.product_code}</span>
                  {item.instore_code !== null && `（番号 ${item.instore_code}）`}
                  {`：${reason}`}
                  <div>{fix}</div>
                </li>
              );
            })}
          </ul>
        </div>
      )}
    </div>
  );
}

export interface InstoreBarcodePrintBarProps {
  selectedKeys: readonly string[];
  onClearSelection: () => void;
}

export function InstoreBarcodePrintBar({
  selectedKeys,
  onClearSelection,
}: InstoreBarcodePrintBarProps) {
  const { printing, isLoading, print } = usePrintFlow<Printing>();
  /** 押した時点の選択（つないだキー）と、その照合の結果か読取りの失敗 */
  const [answer, setAnswer] = useState<{
    keys: string;
    result: InstoreBarcodes | null;
    error: unknown;
  } | null>(null);
  const [paperId, setPaperId] = useState<LabelPaperId>("60265");
  const [startFaceInput, setStartFaceInput] = useState("1");
  const faceId = useId();
  const faceErrorId = useId();

  const paper = labelPaperOf(paperId);
  const startFace = parseStartFace(startFaceInput, paper);
  const count = selectedKeys.length;
  const unavailable = count === 0 || isLoading;
  const selectionKey = selectedKeys.join("\n");
  // TD-1545: 選択が変わったら前の照合の結果を消す（読取りを待つ間に選び直したときに届いた結果も出さない）
  if (answer !== null && answer.keys !== selectionKey) setAnswer(null);

  const press = (kind: Printing["kind"]) => {
    if (unavailable) return;
    if (kind === "label" && startFace === null) return;
    // 押した時点の選択・用紙・面を 1 組で持つ（読取りを待つ間に変えても、この組で描く）
    const keys = [...selectedKeys];
    const pressedPaper = paper;
    const pressedFace = startFace ?? 1;
    setAnswer(null);
    void print(async () => {
      let barcodes: InstoreBarcodes;
      try {
        barcodes = await unwrapResult(commands.getInstoreBarcodes(keys), {
          source: "commands",
          cmd: "get_instore_barcodes",
        });
      } catch (error) {
        setAnswer({ keys: selectionKey, result: null, error });
        return null;
      }
      setAnswer({ keys: selectionKey, result: barcodes, error: null });
      if (barcodes.verified.length === 0) return null;
      return kind === "table"
        ? { kind, items: barcodes.verified }
        : { kind, items: barcodes.verified, paper: pressedPaper, startFace: pressedFace };
    });
  };

  return (
    <section aria-label="店内コードの表とラベルの印刷" className="space-y-2">
      <div className="flex flex-wrap items-end gap-3">
        <p className="text-sm font-medium" aria-live="polite">
          {`選択中 ${String(count)} 品`}
        </p>
        <Button type="button" variant="outline" size="sm" onClick={onClearSelection}>
          選択を解除
        </Button>
        <Button
          type="button"
          variant="outline"
          aria-disabled={unavailable}
          onClick={() => {
            press("table");
          }}
        >
          表を印刷
        </Button>
        <SegmentedControl
          showLabel
          ariaLabel="ラベルの用紙"
          value={paperId}
          options={LABEL_PAPERS.map((option) => ({ value: option.id, label: option.label }))}
          onValueChange={setPaperId}
        />
        <div className="grid gap-1">
          <label className="text-sm text-muted-foreground" htmlFor={faceId}>
            刷り始める面
          </label>
          <Input
            id={faceId}
            inputMode="numeric"
            className="w-24"
            value={startFaceInput}
            aria-invalid={startFace === null}
            aria-describedby={startFace === null ? faceErrorId : undefined}
            onChange={(event) => {
              setStartFaceInput(event.target.value);
            }}
          />
        </div>
        <Button
          type="button"
          variant="outline"
          aria-disabled={unavailable}
          onClick={() => {
            press("label");
          }}
        >
          ラベルを印刷
        </Button>
      </div>
      {startFace === null && (
        <p id={faceErrorId} className="text-sm text-destructive">
          {startFaceMessage(paper)}
        </p>
      )}
      {count === 0 && <p className="text-sm">印刷する品を選んでください</p>}
      {answer?.error != null && (
        <p className="text-sm text-destructive" role="alert">
          {describeError(answer.error)}
        </p>
      )}
      {answer?.result != null && <BarcodeResult result={answer.result} />}
      {printing?.kind === "table" && <InstoreCodeTableSheet items={printing.items} />}
      {printing?.kind === "label" && (
        <InstoreLabelSheet
          items={printing.items}
          paper={printing.paper}
          startFace={printing.startFace}
        />
      )}
    </section>
  );
}
