// src/features/daily-sales/components/PrintUnsupportedNotice.test.tsx
//
// REQ-101 / 56 UI-09a-D18（Test Plan print_notice）: 描いている紙の数を数え、1 つでもあれば Ctrl+P の案内を描かない。
// 案内の文は packet S5 の 2 から写した（production の文を import しない）。

import { act, render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { PrintUnsupportedNotice, markSheetPrinting } from "./PrintUnsupportedNotice";

const NOTICE =
  "この画面の印刷には対応していません。日報は日次売上の画面の「日報を印刷」から、店内コードの表とラベルは商品検索・一覧の画面から印刷してください。";

describe("PrintUnsupportedNotice print_notice（UI-09a-D18）", () => {
  it("REQ-101 / UI-09a-D18: 2 つの紙の一方だけを閉じても、同じ紙が終わりを 2 度知らせても、もう一方が残れば描かない", () => {
    render(<PrintUnsupportedNotice />);
    expect(screen.getByText(NOTICE)).toHaveClass("hidden", "print:block");

    let endDaily: () => void = () => undefined;
    let endLabel: () => void = () => undefined;
    act(() => {
      endDaily = markSheetPrinting();
      endLabel = markSheetPrinting();
    });
    expect(screen.queryByText(NOTICE)).not.toBeInTheDocument();

    act(() => {
      endDaily();
    });
    expect(screen.queryByText(NOTICE)).not.toBeInTheDocument();
    act(() => {
      endDaily();
    });
    expect(screen.queryByText(NOTICE)).not.toBeInTheDocument();

    act(() => {
      endLabel();
    });
    expect(screen.getByText(NOTICE)).toBeInTheDocument();
  });
});
