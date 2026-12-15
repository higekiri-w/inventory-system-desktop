import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { commands } from "@/lib/bindings";
import { describeError } from "@/lib/describe-error";
import { unwrapResult } from "@/lib/invoke";
import type { ReceivingRow } from "./types";

// UI-02-D21: 判定は下書き取得時の BIZ が行う。ここでは選び直すための候補だけを読む。
export function NumberReview({
  row,
  disabled,
  onConfirm,
}: {
  row: ReceivingRow;
  disabled: boolean;
  onConfirm: () => void;
}) {
  const [attempt, setAttempt] = useState(0);
  const [matches, setMatches] = useState<string[] | null>(null);
  const [error, setError] = useState("");
  useEffect(() => {
    let active = true;
    void Promise.all(
      row.autoNumbers.map(async (number) => {
        const products = await unwrapResult(commands.lookupProductNumber(number), {
          source: "commands",
          cmd: "lookup_product_number",
        });
        const names = products
          .filter((p) => !p.is_discontinued)
          .map((p) => p.name + "（" + p.product_code + "）");
        return number + "　" + (names.join(" ／ ") || "候補なし");
      }),
    ).then(
      (items) => {
        if (active) setMatches(items);
      },
      (e: unknown) => {
        if (active) setError(describeError(e));
      },
    );
    return () => {
      active = false;
    };
  }, [row.autoNumbers, attempt]);

  return (
    <div className="space-y-2 rounded-md border p-3">
      <strong>
        番号の候補が変わりました。元の商品は{row.productName}（{row.productCode}）です。
      </strong>
      {error ? (
        <p role="alert">
          候補を取得できませんでした。{error}{" "}
          <Button
            disabled={disabled}
            onClick={() => {
              setError("");
              setAttempt((n) => n + 1);
            }}
          >
            候補の取得を再試行
          </Button>
        </p>
      ) : matches ? (
        <>
          <p>読んだ番号と現在の候補</p>
          {matches.map((item) => (
            <p key={item}>{item}</p>
          ))}
          <Button className="h-auto whitespace-normal" disabled={disabled} onClick={onConfirm}>
            {row.productName}（{row.productCode}）を選び直す
          </Button>
          <p>数量は変わりません。別の商品なら明細を削除して追加し直してください。</p>
        </>
      ) : (
        <p role="status">候補を確認しています</p>
      )}
    </div>
  );
}
