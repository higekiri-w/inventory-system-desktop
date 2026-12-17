import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import dateTimeSource from "./AdditionalImportConfirmDialog.tsx?raw";
import type { PreviewData } from "@/lib/bindings";
import { renderWithRouter } from "@/test/render-with-router";
import { PreviewStep } from "./PreviewStep";

const preview: PreviewData = {
  file_info: {
    filename: "Z004_0104.CSV",
    settlement_date: "2026-03-21",
    file_hash: "a".repeat(64),
  },
  matched_summary: { count: 2, total_amount: 900 },
  unresolved_rows: [],
  error_summary: {
    count: 0,
    items: [],
    possible_offset_count: 0,
    unlisted_assignment_mismatches: [],
  },
  settlement_gaps: [],
  settlement_date_after_today: false,
  preview_created_at: "2026-03-21T10:00:00",
};

describe("PreviewStep REQ-401 Z004（55 の D-118 の節）", () => {
  it("U10 z004 preview shows notices without additional confirm", async () => {
    // 知らせ（欠けた精算・日付のずれ）は取込みを止めない。同じ日の追加の確認の dialog を出さない（ADR D4）
    const user = userEvent.setup();
    const onConfirm = vi.fn();
    render(
      <PreviewStep
        preview={{
          ...preview,
          settlement_gaps: [
            { from: 103, to: 103 },
            { from: 105, to: 199 },
          ],
          settlement_date_after_today: true,
        }}
        filename="Z004_0200.CSV"
        answers={{}}
        onAnswer={vi.fn()}
        onConfirm={onConfirm}
        onReselect={vi.fn()}
        isImporting={false}
      />,
    );

    const notice = screen.getByRole("alert", { name: "取込みの前の知らせ" });
    expect(notice).toHaveAttribute("data-variant", "warning");
    expect(notice.querySelector('svg[aria-hidden="true"]')).not.toBeNull();
    expect(
      within(notice)
        .getAllByRole("listitem")
        .map((item) => item.textContent),
    ).toEqual([
      "精算 103 が取り込まれていません",
      "精算 105〜199 が取り込まれていません",
      "レジと PC の日付がずれている可能性があります",
    ]);
    const importButton = screen.getByRole("button", { name: "取り込む" });
    expect(importButton).toBeEnabled();
    await user.click(importButton);
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(screen.queryByText("同じ日の取込みがあります")).not.toBeInTheDocument();
    expect(onConfirm).toHaveBeenCalledTimes(1);
    expect(onConfirm).toHaveBeenCalledWith();
  });

  it("U10 z004 preview without notices has no notice block", () => {
    render(
      <PreviewStep
        preview={preview}
        filename="Z004_0104.CSV"
        answers={{}}
        onAnswer={vi.fn()}
        onConfirm={vi.fn()}
        onReselect={vi.fn()}
        isImporting={false}
      />,
    );
    expect(screen.queryByRole("alert", { name: "取込みの前の知らせ" })).not.toBeInTheDocument();
    expect(screen.getByText("紐付け結果")).toBeInTheDocument();
  });

  it("REQ-401: importing 中は取り込むを押せない", async () => {
    const user = userEvent.setup();
    const onConfirm = vi.fn();
    render(
      <PreviewStep
        preview={preview}
        filename="Z004_0104.CSV"
        answers={{}}
        onAnswer={vi.fn()}
        onConfirm={onConfirm}
        onReselect={vi.fn()}
        isImporting
      />,
    );
    const importButton = screen.getByRole("button", { name: "取り込む" });
    expect(importButton).toBeDisabled();
    await user.click(importButton);
    expect(onConfirm).not.toHaveBeenCalled();
  });
});

// AdditionalImportConfirmDialog は日報取込みタブが使い続ける（55・packet の「不要にならないと確かめたもの」）
it("⑰ SC6 / UIDISP-D6: 共有 formatDateTime を import しローカル定義を持たない", () => {
  expect(dateTimeSource).toMatch(
    /import\s*\{[^}]*\bformatDateTime\b[^}]*\}\s*from\s*"@\/lib\/date-time"/,
  );
  expect(dateTimeSource).not.toMatch(/function\s+(?:formatDateTime|formatCheckedAt)\s*\(/);
  expect(dateTimeSource).not.toContain("formatCheckedAt");
});

// csv_unresolved（55 §55.2〜§55.5）: 全部の選ぶ行に答えるまで取り込めない。確定の前に 2 つの入口を出す
describe("csv_unresolved REQ-401 PreviewStep", () => {
  const candidate = (code: string, instore: string | null = null) => ({
    product_code: code,
    name: `合成 ${code}`,
    instore_code: instore,
  });
  const rows: PreviewData["unresolved_rows"] = [8, 9].map((line_no) => ({
    line_no,
    normalized_jan: "4900000091011",
    quantity: 1,
    amount: 500,
    candidates: [candidate("RED", "0200100010017"), candidate("BLUE")],
  }));
  function mismatch(
    lineNo: number,
    message: string,
  ): PreviewData["error_summary"]["items"][number] {
    return {
      line_no: lineNo,
      normalized_jan: "0200100030015",
      name: "割当",
      raw_quantity: "1",
      raw_amount: "100",
      error_type: "assignment_mismatch",
      error_message: message,
    };
  }
  const A_MESSAGE =
    "控えを戻した後の店内コードの割当が合わないため、取り込みません。合成 A（番号 0200100030015）: 予約の発行先と商品の割当が合いません。復元の画面で確かめてください";
  const B_MESSAGE =
    "控えを戻した後の店内コードの割当が合わないため、取り込みません。PB-KEY（番号 0200100040014）: 商品に番号はありますが、予約がありません。復元の画面で確かめてください";

  async function renderStep(
    data: PreviewData,
    answers = {},
    onAnswer = vi.fn(),
    onConfirm = vi.fn(),
  ) {
    renderWithRouter(
      <PreviewStep
        preview={data}
        filename="Z004_0301.CSV"
        answers={answers}
        onAnswer={onAnswer}
        onConfirm={onConfirm}
        onReselect={vi.fn()}
        isImporting={false}
      />,
    );
    return screen.findByRole("button", { name: "取り込む" });
  }

  it("csv_unresolved REQ-401: the import button waits for every row and choosing calls only the screen handler", async () => {
    const user = userEvent.setup();
    const onAnswer = vi.fn();
    const button = await renderStep({ ...preview, unresolved_rows: rows }, {}, onAnswer);
    expect(button).toBeDisabled();
    const row8 = screen.getByRole("group", { name: /^8 行目/ });
    expect(
      within(row8).getByText(/合成 RED（商品コード RED・店内コード 0200100010017）/),
    ).toBeInTheDocument();
    await user.click(within(row8).getByRole("radio", { name: /合成 BLUE/ }));
    expect(onAnswer).toHaveBeenCalledWith(8, { kind: "product", productCode: "BLUE" });
    await user.click(
      within(screen.getByRole("group", { name: /^9 行目/ })).getByRole("radio", {
        name: /決められない/,
      }),
    );
    expect(onAnswer).toHaveBeenLastCalledWith(9, { kind: "undecidable" });
  });

  it("csv_unresolved REQ-401: answering every row enables the import", async () => {
    const button = await renderStep(
      { ...preview, unresolved_rows: rows },
      { 8: { kind: "product", productCode: "RED" }, 9: { kind: "undecidable" } },
    );
    expect(button).toBeEnabled();
  });

  it("csv_unresolved REQ-401: a file without choices or new error types shows the same screen as before", async () => {
    const button = await renderStep(preview);
    expect(button).toBeEnabled();
    expect(screen.queryByRole("region", { name: "どの品の売上かを選んでください" })).toBeNull();
    expect(screen.queryByRole("region", { name: "箱の売上と返品・交換の確認" })).toBeNull();
    expect(screen.queryByRole("region", { name: "復元後の割当不一致" })).toBeNull();
    expect(screen.queryByText(/警告/)).toBeNull();
  });

  it("csv_unresolved REQ-401 (a): one possible offset and A's mismatch show both entries before import", async () => {
    const user = userEvent.setup();
    await renderStep({
      ...preview,
      error_summary: {
        count: 101,
        items: [mismatch(102, A_MESSAGE)],
        possible_offset_count: 1,
        unlisted_assignment_mismatches: [],
      },
    });
    const offset = screen.getByRole("region", { name: "箱の売上と返品・交換の確認" });
    expect(within(offset).getByText(/相殺の疑いの行が 1 行あります/)).toBeInTheDocument();
    await user.click(within(offset).getByRole("button", { name: "箱の売上と返品・交換の確認" }));
    expect(within(offset).getByRole("link", { name: "返品・交換の記録を見る" })).toHaveAttribute(
      "href",
      "/inventory/records?recordType=return_record",
    );
    const restore = screen.getByRole("region", { name: "復元後の割当不一致" });
    expect(within(restore).getByText(`102 行目: ${A_MESSAGE}`)).toBeInTheDocument();
    expect(within(restore).getByRole("link", { name: "復元の画面を開く" })).toHaveAttribute(
      "href",
      "/settings/backup",
    );
  });

  it("csv_unresolved REQ-401 (b): B's mismatch outside the 100 listed rows still reaches the restore entry", async () => {
    await renderStep({
      ...preview,
      error_summary: {
        count: 102,
        items: [],
        possible_offset_count: 1,
        unlisted_assignment_mismatches: [mismatch(103, B_MESSAGE)],
      },
    });
    const restore = screen.getByRole("region", { name: "復元後の割当不一致" });
    expect(within(restore).getByText(`103 行目: ${B_MESSAGE}`)).toBeInTheDocument();
    expect(within(restore).queryByText(/合成 A/)).toBeNull();
  });

  it("csv_unresolved REQ-401 (c): two possible offsets without mismatches show the count and no restore entry or head-product warning", async () => {
    await renderStep({
      ...preview,
      error_summary: {
        count: 102,
        items: [],
        possible_offset_count: 2,
        unlisted_assignment_mismatches: [],
      },
    });
    expect(screen.getByText(/相殺の疑いの行が 2 行あります/)).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "復元後の割当不一致" })).toBeNull();
    expect(screen.queryByText(/先頭/)).toBeNull();
  });
});
