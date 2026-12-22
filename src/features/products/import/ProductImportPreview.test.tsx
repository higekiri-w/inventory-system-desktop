import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import type { ImportDuplicateRow, ImportRow } from "@/lib/bindings";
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
    pos_stock_sync: null,
    plu_target: pluTarget,
    warnings,
  };
}

function duplicateRow(code: string, lineNo = 2): ImportDuplicateRow {
  return {
    line_no: lineNo,
    import_row: { ...row(code, null), line_no: lineNo, instore_code: null },
    existing_product_code: code,
    after_sales_number: null,
    after_plu_target: false,
    after_pos_stock_sync: true,
  };
}

function tableRowFor(code: string): HTMLElement {
  const tableRow = screen.getByText(code).closest("tr");
  if (tableRow === null) throw new Error(`row not found: ${code}`);
  return tableRow;
}

function salesCells(code: string) {
  return within(tableRowFor(code))
    .getAllByRole("cell")
    .slice(-3)
    .map((cell) => cell.textContent);
}

describe("ProductImportPreview", () => {
  it("REQ-104 / REQ-907 UI-01c-D16 plu_defaults: 新規の販売番号・両設定と警告を表示する", () => {
    const rows = [
      { ...row("P-JAN8", true), jan_code: "49123456" },
      { ...row("P-DEFAULT", null), jan_code: "01234565" },
      { ...row("P-OFF", false), jan_code: "4901234567887", pos_stock_sync: false },
      { ...row("P-SHARED", null), jan_code: "96385074", instore_code: "2402000010016" },
      { ...row("P-STORE", null), instore_code: "2402000020015" },
      { ...row("P-ON", true), instore_code: "2402000030014", pos_stock_sync: true },
      { ...row("P-ZERO8", null), jan_code: "00000000" },
      { ...row("P-ZERO13", null), jan_code: "0000000000000" },
      row("P-NONE", null),
      row("P-EXCLUDED", false, [
        "レジで使える番号（JANコードか店内コード）が無いため対象外として取り込みます",
      ]),
    ];
    render(
      <ProductImportPreview
        filename="synthetic.csv"
        preview={{
          valid_rows: rows.map((item, index) => ({ ...item, line_no: index + 2 })),
          duplicate_rows: [],
          error_rows: [],
          needs_number_lines: [],
          has_number_conflict: false,
        }}
        overwriteCodes={[]}
        targetCount={rows.length}
        isCommitting={false}
        onToggleOverwrite={vi.fn()}
        onCommit={vi.fn()}
        onReselect={vi.fn()}
      />,
    );
    expect(
      screen
        .getAllByRole("columnheader")
        .slice(-3)
        .map((cell) => cell.textContent),
    ).toEqual(["販売番号", "レジ登録対象", "在庫連動"]);
    expect(salesCells("P-JAN8")).toEqual(["49123456", "対象", "連動あり"]);
    expect(salesCells("P-DEFAULT")).toEqual(["01234565", "対象", "連動あり"]);
    expect(salesCells("P-OFF")).toEqual(["4901234567887", "対象外", "連動なし"]);
    expect(salesCells("P-SHARED")).toEqual(["2402000010016", "対象", "連動あり"]);
    expect(salesCells("P-STORE")).toEqual(["2402000020015", "対象外", "連動あり"]);
    expect(salesCells("P-ON")).toEqual(["2402000030014", "対象", "連動あり"]);
    expect(salesCells("P-ZERO8")).toEqual(["00000000", "対象外", "連動あり"]);
    expect(salesCells("P-ZERO13")).toEqual(["0000000000000", "対象外", "連動あり"]);
    expect(salesCells("P-NONE")).toEqual(["なし", "対象外", "連動あり"]);
    expect(screen.queryByText(/13桁/)).not.toBeInTheDocument();
    expect(within(tableRowFor("P-EXCLUDED")).getByText("対象外")).toBeInTheDocument();
    const warning = screen.getByText(
      "レジで使える番号（JANコードか店内コード）が無いため対象外として取り込みます",
    );
    expect(warning.parentElement?.querySelector("svg[aria-hidden='true']")).not.toBeNull();
  });

  it("DSR-22: 警告文は warning-strong で出す", () => {
    // カードの中の触れた行の地では、warning-emphasis が 4.5:1 を切る（globals.test.ts が比を計算する）
    render(
      <ProductImportPreview
        filename="synthetic.csv"
        preview={{
          valid_rows: [row("P-WARN", false, ["合成の警告"])],
          duplicate_rows: [],
          error_rows: [],
          needs_number_lines: [],
          has_number_conflict: false,
        }}
        overwriteCodes={[]}
        targetCount={1}
        isCommitting={false}
        onToggleOverwrite={vi.fn()}
        onCommit={vi.fn()}
        onReselect={vi.fn()}
      />,
    );
    const warning = screen.getByText("合成の警告");
    expect(warning).toHaveClass("text-warning-strong");
    expect(warning).not.toHaveClass("text-warning-emphasis");
  });

  it("REQ-104 UI-01c-D16 plu_defaults: スキップ中も上書き後の値を示し、元の空欄を保つ", () => {
    const blank = duplicateRow("P-DUP");
    const assigned = {
      ...blank,
      after_sales_number: "2402000010016",
      after_plu_target: true,
      after_pos_stock_sync: false,
    };
    const view = (candidate: ImportDuplicateRow, overwriteCodes: string[], readOnly = false) => (
      <ProductImportPreview
        filename="synthetic.csv"
        preview={{
          valid_rows: [],
          duplicate_rows: [candidate],
          error_rows: [],
          needs_number_lines: [],
          has_number_conflict: false,
        }}
        overwriteCodes={overwriteCodes}
        readOnly={readOnly}
        targetCount={overwriteCodes.length}
        isCommitting={false}
        onToggleOverwrite={vi.fn()}
        onCommit={vi.fn()}
        onReselect={vi.fn()}
      />
    );
    const { rerender } = render(view(assigned, []));
    expect(screen.getByRole("checkbox", { name: "P-DUP を上書き" })).not.toBeChecked();
    expect(screen.getByRole("button", { name: "インポート実行" })).toBeDisabled();
    expect(salesCells("P-DUP")).toEqual(["2402000010016", "対象", "連動なし"]);
    rerender(view(assigned, ["P-DUP"]));
    expect(screen.getByRole("checkbox", { name: "P-DUP を上書き" })).toBeChecked();
    expect(salesCells("P-DUP")).toEqual(["2402000010016", "対象", "連動なし"]);
    expect(assigned.import_row).toEqual(duplicateRow("P-DUP").import_row);
    rerender(view(assigned, [], true));
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
    expect(screen.queryByText(/更新する行だけ選択/)).not.toBeInTheDocument();
    rerender(view(blank, []));
    expect(salesCells("P-DUP")).toEqual(["なし", "対象外", "連動あり"]);
    expect(blank.import_row).toEqual(duplicateRow("P-DUP").import_row);

    const explicit = {
      ...blank,
      import_row: { ...row("P-DUP", false), jan_code: "01234565", pos_stock_sync: false },
      after_sales_number: "01234565",
      after_pos_stock_sync: false,
    };
    rerender(view(explicit, []));
    expect(salesCells("P-DUP")).toEqual(["01234565", "対象外", "連動なし"]);
  });

  it("DSR-20 D-C/D-D T7/T9: 上書き確認は destructive Action とキャンセル文言を使う", async () => {
    const user = userEvent.setup();
    render(
      <ProductImportPreview
        filename="synthetic.csv"
        preview={{
          valid_rows: [],
          duplicate_rows: [duplicateRow("P-DUP")],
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
          duplicate_rows: codes.map((code, index) => duplicateRow(code, index + 2)),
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
      duplicate_rows: [duplicateRow("P-DUP")],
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
        "エラー行は取り込みません。各行の案内を確認してください。CSVを直したときは「ファイルを選び直す」で読み込み直してください",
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
