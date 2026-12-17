// src/features/csv-import/components/UnresolvedRowsTable.tsx
//
// 選ぶ行（同じ元JAN を 2 品以上が持つ行）の答えの表。商品別CSV取込み（Z004）のプレビューと SD の一括取込みが使う。
// 答えは画面の中だけに持ち、選び直しでは command を呼ばない。
// 設計: docs/function-design/55-ui-csv-import.md §55.2・§55.4、UI-07-D17

import type { UnresolvedRow } from "@/lib/bindings";
import type { RowChoice, RowChoices } from "../types";

export interface UnresolvedRowsTableProps {
  rows: readonly UnresolvedRow[];
  choices: RowChoices;
  onChoose: (lineNo: number, choice: RowChoice) => void;
  disabled?: boolean;
  /** 同じ画面に表を 2 つ以上置くときの radio の名前の区別（SD は file の hash） */
  groupKey?: string;
  /** 表の見出し（SD は精算日で分ける） */
  title?: string;
}

export function UnresolvedRowsTable({
  rows,
  choices,
  onChoose,
  disabled = false,
  groupKey = "z004",
  title = "どの品の売上かを選んでください",
}: UnresolvedRowsTableProps) {
  return (
    <section aria-label={title} className="space-y-3 rounded-md border p-4">
      <h3 className="font-semibold">{title}</h3>
      <p className="text-sm text-muted-foreground">
        同じ元JAN を持つ品が 2 つ以上あります。行ごとに、その行の売上を全部付ける 1
        品か「この行は決められない」を選んでください。全部の行に答えると取り込めます。
      </p>
      <ul className="space-y-3">
        {rows.map((row) => {
          const name = `unresolved-${groupKey}-${String(row.line_no)}`;
          const choice = choices[row.line_no];
          return (
            <li key={row.line_no}>
              <fieldset className="space-y-1 rounded-md border p-3" disabled={disabled}>
                <legend className="px-1 text-sm font-medium">
                  {`${String(row.line_no)} 行目・元JAN ${row.normalized_jan}・数量 ${row.quantity.toLocaleString()}・金額 ¥${row.amount.toLocaleString()}`}
                </legend>
                {row.candidates.map((candidate) => (
                  <label key={candidate.product_code} className="flex items-center gap-2 text-sm">
                    <input
                      type="radio"
                      name={name}
                      checked={
                        choice?.kind === "product" && choice.productCode === candidate.product_code
                      }
                      onChange={() => {
                        onChoose(row.line_no, {
                          kind: "product",
                          productCode: candidate.product_code,
                        });
                      }}
                    />
                    <span>
                      {candidate.name}（商品コード {candidate.product_code}
                      {candidate.instore_code === null
                        ? ""
                        : `・店内コード ${candidate.instore_code}`}
                      ）
                    </span>
                  </label>
                ))}
                <label className="flex items-center gap-2 text-sm">
                  <input
                    type="radio"
                    name={name}
                    checked={choice?.kind === "undecidable"}
                    onChange={() => {
                      onChoose(row.line_no, { kind: "undecidable" });
                    }}
                  />
                  <span>この行は決められない（どの品の売上にも在庫にも入れません）</span>
                </label>
              </fieldset>
            </li>
          );
        })}
      </ul>
    </section>
  );
}
