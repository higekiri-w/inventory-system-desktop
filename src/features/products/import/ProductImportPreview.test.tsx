import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import type { ImportRow } from "@/lib/bindings";
import { ProductImportPreview } from "./ProductImportPreview";

function row(code: string, pluTarget: boolean | null, warnings: string[] = []): ImportRow {
  return {
    line_no: 2,
    product_code: code,
    name: `商品 ${code}`,
    department_id: 1,
    selling_price: 100,
    cost_price_centi: 50,
    tax_rate: "10",
    stock_unit: "pcs",
    initial_stock: null,
    jan_code: null,
    maker_code: null,
    supplier_id: null,
    pos_stock_sync: true,
    plu_target: pluTarget,
    warnings,
  };
}

function tableRowFor(code: string): HTMLElement {
  const tableRow = screen.getByText(code).closest("tr");
  if (tableRow === null) throw new Error(`row not found: ${code}`);
  return tableRow;
}

describe("ProductImportPreview", () => {
  it("REQ-907 B-P1: shows all PLU target preview states and warning with an icon", () => {
    render(
      <ProductImportPreview
        filename="synthetic.csv"
        preview={{
          valid_rows: [
            row("P-TARGET", true),
            row("P-EXCLUDED", false, [
              "レジで使える番号（JANコードか店内コード）が無いため対象外として取り込みます",
            ]),
            row("P-DEFAULT", null),
          ],
          duplicate_rows: [],
          error_rows: [],
          needs_number_lines: [],
          has_number_conflict: false,
        }}
        overwriteCodes={[]}
        targetCount={3}
        isCommitting={false}
        onToggleOverwrite={vi.fn()}
        onCommit={vi.fn()}
        onReselect={vi.fn()}
      />,
    );
    expect(screen.getByRole("columnheader", { name: "PLU対象" })).toBeInTheDocument();
    expect(within(tableRowFor("P-TARGET")).getByText("対象")).toBeInTheDocument();
    expect(within(tableRowFor("P-EXCLUDED")).getByText("対象外")).toBeInTheDocument();
    expect(
      within(tableRowFor("P-DEFAULT")).getByText("既定（13桁JANなら対象）"),
    ).toBeInTheDocument();
    expect(
      screen.getByText("PLU対象が空欄の場合は、13桁JANの商品を対象とする既定ルールを適用します。"),
    ).toBeInTheDocument();
    const warning = screen.getByText(
      "レジで使える番号（JANコードか店内コード）が無いため対象外として取り込みます",
    );
    expect(warning.parentElement?.querySelector("svg[aria-hidden='true']")).not.toBeNull();
  });

  it("DSR-20 D-C/D-D T7/T9: 上書き確認は destructive Action とキャンセル文言を使う", async () => {
    const user = userEvent.setup();
    render(
      <ProductImportPreview
        filename="synthetic.csv"
        preview={{
          valid_rows: [],
          duplicate_rows: [
            {
              line_no: 2,
              import_row: row("P-DUP", true),
              existing_product_code: "P-DUP",
            },
          ],
          error_rows: [],
          needs_number_lines: [],
          has_number_conflict: false,
        }}
        overwriteCodes={["P-DUP"]}
        targetCount={1}
        isCommitting={false}
        onToggleOverwrite={vi.fn()}
        onCommit={vi.fn()}
        onReselect={vi.fn()}
      />,
    );

    // SC3 / DSR-22 / D-CE3: 上書き件数は③強調の琥珀 pill（--warning-emphasis の塗り）。
    expect(screen.getByText("上書き 1 件")).toHaveClass(
      "border-warning",
      "bg-warning-emphasis",
      "text-primary-foreground",
    );
    expect(screen.getByText("上書き 1 件")).not.toHaveClass("bg-primary");
    await user.click(screen.getByRole("button", { name: "インポート実行" }));
    const dialog = screen.getByRole("alertdialog");
    expect(within(dialog).getByRole("button", { name: "キャンセル" })).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "戻る" })).not.toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "上書きして実行" })).toHaveAttribute(
      "data-variant",
      "destructive",
    );
  });

  it("REQ-104 UI-01c-D5・D6: 重複の 51 件目以降も、同じ画面で次の 50 件を開いて上書きを選べる", async () => {
    // closure round 2 の P2（30 §4.9 手順 1）: 確定が「その品の行の上書きも選んで」と名指した品が 51 件目でも選べる。
    // 表示の既定は 50 件のまま
    const user = userEvent.setup();
    const onToggleOverwrite = vi.fn();
    const codes = Array.from(
      { length: 51 },
      (_, index) => `P-${String(index + 1).padStart(3, "0")}`,
    );
    render(
      <ProductImportPreview
        filename="synthetic.csv"
        preview={{
          valid_rows: [],
          duplicate_rows: codes.map((code, index) => ({
            line_no: index + 2,
            import_row: row(code, true),
            existing_product_code: code,
          })),
          error_rows: [],
          needs_number_lines: [],
          has_number_conflict: false,
        }}
        overwriteCodes={[]}
        targetCount={0}
        isCommitting={false}
        onToggleOverwrite={onToggleOverwrite}
        onCommit={vi.fn()}
        onReselect={vi.fn()}
      />,
    );
    expect(screen.getByRole("checkbox", { name: "P-050 を上書き" })).toBeInTheDocument();
    expect(screen.queryByRole("checkbox", { name: "P-051 を上書き" })).not.toBeInTheDocument();
    expect(screen.getByText("他 1 件")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "次の 50 件を表示" }));

    await user.click(screen.getByRole("checkbox", { name: "P-051 を上書き" }));
    expect(onToggleOverwrite).toHaveBeenCalledWith("P-051", true);
    expect(screen.queryByRole("button", { name: "次の 50 件を表示" })).not.toBeInTheDocument();
  });

  it("REQ-104 60 §60.3: 番号入りCSV の準備の間は、確定と上書きの確認も待たせる", async () => {
    // closure round 2 の P2（TD-1262）: 準備の応答が写しの確認へ進むので、その間に確定を始めさせない
    const user = userEvent.setup();
    const onCommit = vi.fn();
    const preview = {
      valid_rows: [],
      duplicate_rows: [
        { line_no: 2, import_row: row("P-DUP", true), existing_product_code: "P-DUP" },
      ],
      error_rows: [],
      needs_number_lines: [],
      has_number_conflict: false,
    };
    const view = (isPreparing: boolean) => (
      <ProductImportPreview
        filename="synthetic.csv"
        preview={preview}
        overwriteCodes={["P-DUP"]}
        targetCount={1}
        isCommitting={false}
        isPreparing={isPreparing}
        onToggleOverwrite={vi.fn()}
        onCommit={onCommit}
        onReselect={vi.fn()}
      />
    );
    const { rerender } = render(view(false));
    // 上書きの確認を開いた後に準備が始まっても、確定へ進めない
    await user.click(screen.getByRole("button", { name: "インポート実行" }));
    rerender(view(true));
    expect(
      within(screen.getByRole("alertdialog")).getByRole("button", { name: "上書きして実行" }),
    ).toBeDisabled();
    await user.click(
      within(screen.getByRole("alertdialog")).getByRole("button", { name: "キャンセル" }),
    );
    expect(screen.getByRole("button", { name: "インポート実行" })).toBeDisabled();
    expect(screen.getByRole("checkbox", { name: "P-DUP を上書き" })).toBeDisabled();
    expect(onCommit).not.toHaveBeenCalled();
  });

  it("REQ-104 UI-01c-D18: エラー行は 50 行の制限に掛けず全件と取り込まない旨を出す", () => {
    const lineNos = Array.from({ length: 60 }, (_, index) => index + 2);
    render(
      <ProductImportPreview
        filename="synthetic.csv"
        preview={{
          valid_rows: lineNos.map((lineNo) => ({
            ...row(`V-${String(lineNo)}`, null),
            line_no: lineNo,
          })),
          duplicate_rows: [],
          error_rows: lineNos.map((lineNo) => ({
            line_no: lineNo,
            raw_data: {},
            errors: [`合成の誤り ${String(lineNo)} 行目`],
          })),
          needs_number_lines: [],
          has_number_conflict: false,
        }}
        overwriteCodes={[]}
        targetCount={60}
        isCommitting={false}
        onToggleOverwrite={vi.fn()}
        onCommit={vi.fn()}
        onReselect={vi.fn()}
      />,
    );

    const errorCard = screen.getByText("エラー行").closest<HTMLElement>("[data-slot='card']");
    if (errorCard === null) throw new Error("error card not found");
    expect(
      within(errorCard).getByText(
        "エラー行は取り込みません。内容の文のとおりに CSV を直し、「ファイルを選び直す」で読み込み直してください",
      ),
    ).toBeInTheDocument();
    expect(within(errorCard).getByText("合成の誤り 61 行目")).toBeInTheDocument();
    expect(within(errorCard).getByText("合成の誤り 2 行目")).toBeInTheDocument();
    expect(within(errorCard).queryByText(/^他 /)).not.toBeInTheDocument();

    // UI-01c-D5: 新規登録候補の表は先頭 50 行のまま
    const validCard = screen.getByText("新規登録候補").closest<HTMLElement>("[data-slot='card']");
    if (validCard === null) throw new Error("valid card not found");
    expect(within(validCard).getByText("V-51")).toBeInTheDocument();
    expect(within(validCard).queryByText("V-52")).not.toBeInTheDocument();
  });
});
