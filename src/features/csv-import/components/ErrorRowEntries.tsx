// src/features/csv-import/components/ErrorRowEntries.tsx
//
// 行エラーから進む 2 つの入口（55 §55.5）。相殺の疑いから「箱の売上と返品・交換の確認」の案内へ、
// 復元後の割当不一致から復元の画面へ。取込みのプレビューと CSV取込みの詳細（65 §65.5）が使う。

import { Link } from "@tanstack/react-router";
import { AlertTriangle, ChevronDown, ChevronRight } from "lucide-react";
import { useState } from "react";
import { Button } from "@/components/ui/button";
import type { ErrorRow } from "@/lib/bindings";

/** 「箱の売上と返品・交換の確認」（55 §55.5 の案内。開くと手順と返品・交換の記録への link を出す） */
export function OffsetCheckGuide({ lead }: { lead?: string }) {
  const [open, setOpen] = useState(false);
  return (
    <section
      aria-label="箱の売上と返品・交換の確認"
      className="space-y-2 rounded-md border p-4 text-sm"
    >
      {lead === undefined ? null : (
        <p className="flex items-start gap-2 font-medium">
          <AlertTriangle className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
          <span>{lead}</span>
        </p>
      )}
      <Button
        variant="outline"
        size="sm"
        aria-expanded={open}
        onClick={() => {
          setOpen((value) => !value);
        }}
      >
        {open ? <ChevronDown aria-hidden="true" /> : <ChevronRight aria-hidden="true" />}
        箱の売上と返品・交換の確認
      </Button>
      {open ? (
        <div className="space-y-2">
          <p>
            同じ元JAN
            の箱のバーコードで、売上と返品・交換が相殺されたかもしれません。元の売りと返品・交換の明細を見て、在庫に入っていない分がないか確かめてください。
          </p>
          <p>
            入っていない分があれば、管理者に知らせてください（直し方はまだ決まっていません）。何もなければ、そのまま進んでかまいません。
          </p>
          <Link
            to="/inventory/records"
            search={{ recordType: "return_record" }}
            className="text-primary underline underline-offset-4"
          >
            返品・交換の記録を見る
          </Link>
        </div>
      ) : null}
    </section>
  );
}

/** 復元後の割当不一致の行（品名〈無ければ商品キー〉・番号・原因は行の文にある）と、復元の画面への入口 */
export function RestoreMismatchEntry({ rows }: { rows: readonly ErrorRow[] }) {
  return (
    <section aria-label="復元後の割当不一致" className="space-y-2 rounded-md border p-4 text-sm">
      <p className="flex items-start gap-2 font-medium">
        <AlertTriangle className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
        <span>
          控えを戻した後に店内コードの割当が合わない行が {rows.length.toLocaleString()}{" "}
          行あります。この行は取り込みません。
        </span>
      </p>
      <ul className="ml-6 list-disc space-y-1">
        {rows.map((row) => (
          <li key={row.line_no}>{`${String(row.line_no)} 行目: ${row.error_message}`}</li>
        ))}
      </ul>
      <Link to="/settings/backup" className="text-primary underline underline-offset-4">
        復元の画面を開く
      </Link>
    </section>
  );
}
