// src/features/products/paper/InstoreBarcodePrintBar.test.tsx
//
// REQ-101 / 67 §67.12a・UI_TECH_STACK §6.5.5（Test Plan barcode_print の (a)・(c)〜(e)）: 店内コードの表とラベルを刷る入口。
// 画面の文は packet S2 の 3 の表と S4 の 2 から写した（production の文を import しない）。
// メニューから 2 つの画面へ入って刷る (b) は InstoreBarcodePrint.flow.test.tsx。

import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { PrintUnsupportedNotice } from "@/features/daily-sales/components/PrintUnsupportedNotice";
import {
  commands,
  type InstoreBarcodeExcluded,
  type InstoreBarcodes,
  type InstoreBarcodeVerified,
} from "@/lib/bindings";
import { renderWithRouter } from "@/test/render-with-router";

import { InstoreBarcodePrintBar } from "./InstoreBarcodePrintBar";

vi.mock("@/lib/bindings", () => ({
  commands: { getInstoreBarcodes: vi.fn() },
}));

const mockGet = vi.mocked(commands.getInstoreBarcodes);

const NOTICE =
  "この画面の印刷には対応していません。日報は日次売上の画面の「日報を印刷」から、店内コードの表とラベルは商品検索・一覧の画面から印刷してください。";
const CODE_A = "2401000010019";
// GS1 の EAN-13 の L・G・R の表と先頭 2 の LLGGLG から別に組んだ、CODE_A の 95 module
const MODULES_A =
  "10101000110001101011001101001110001101010011101010111001011001101110010111001011001101110100101";

function verified(
  key: string,
  name: string,
  instoreCode: string,
  originalJan: string | null = null,
): InstoreBarcodeVerified {
  return { product_code: key, name, original_jan: originalJan, instore_code: instoreCode };
}

function excluded(overrides: Partial<InstoreBarcodeExcluded> & { product_code: string }) {
  return {
    name: "合成の品",
    original_jan: null,
    instore_code: null,
    reason: "invalid_number",
    assignment: null,
    ...overrides,
  } satisfies InstoreBarcodeExcluded;
}

function ok(data: InstoreBarcodes) {
  return { status: "ok" as const, data };
}

const failure = {
  status: "error" as const,
  error: {
    kind: "internal" as const,
    message: "店内コードを読み取れませんでした",
    field: null,
    error_id: null,
    stocktake_recovery: null,
  },
};

function Harness({ initial }: { initial: string[] }) {
  const [keys, setKeys] = useState(initial);
  return (
    <>
      <InstoreBarcodePrintBar
        selectedKeys={keys}
        onClearSelection={() => {
          setKeys([]);
        }}
      />
      <button
        type="button"
        onClick={() => {
          setKeys(["C"]);
        }}
      >
        選び直す
      </button>
    </>
  );
}

function renderBar(initial: string[]) {
  return renderWithRouter(<Harness initial={initial} />);
}

let printSpy = vi.fn<() => void>();

beforeEach(() => {
  mockGet.mockReset();
  printSpy = vi.fn<() => void>();
  Object.defineProperty(window, "print", { value: printSpy, configurable: true, writable: true });
});

afterEach(() => {
  vi.useRealTimers();
});

/** 描いたバーを、rect から 113 module の並びに戻す */
function modulesOf(svg: Element): string {
  expect(svg.getAttribute("viewBox")).toBe("0 0 113 1");
  const cells = Array.from({ length: 113 }, () => "0");
  for (const rect of svg.querySelectorAll("rect")) {
    const x = Number(rect.getAttribute("x"));
    const width = Number(rect.getAttribute("width"));
    for (let i = x; i < x + width; i += 1) cells[i] = "1";
  }
  return cells.join("");
}

/** 紙に描く大きさ。単位まで照らす（mm を px に替えると落ちる） */
function sizeOf(svg: Element): { width: string; height: string } {
  return { width: svg.getAttribute("width") ?? "", height: svg.getAttribute("height") ?? "" };
}

/** 各バーの色と高さ（viewBox の高さ 1 を満たす黒）。白や短いバーは読めない */
function barPaintOf(svg: Element): string[] {
  return Array.from(
    new Set(
      Array.from(
        svg.querySelectorAll("rect"),
        (rect) =>
          `${rect.getAttribute("fill") ?? ""} y=${rect.getAttribute("y") ?? ""} h=${rect.getAttribute("height") ?? ""}`,
      ),
    ),
  );
}

/** 片の位置と大きさ（mm の単位つきの style を数にする） */
function boxOf(piece: HTMLElement): number[] {
  return [piece.style.left, piece.style.top, piece.style.width, piece.style.height].map((value) => {
    expect(value).toMatch(/^\d+(\.\d+)?mm$/);
    return Number.parseFloat(value);
  });
}

function expectBox(actual: number[], expected: number[]) {
  expect(actual).toHaveLength(4);
  expected.forEach((value, index) => {
    expect(actual[index]).toBeCloseTo(value, 6);
  });
}

async function press(name: "表を印刷" | "ラベルを印刷") {
  fireEvent.click(await screen.findByRole("button", { name }));
}

describe("InstoreBarcodePrintBar barcode_print（67 §67.12a）", () => {
  it("UI-08 / REQ-101: 0 品のときは 2 つのボタンが押せず、理由を文で出し、押しても読まない", async () => {
    renderBar([]);
    for (const name of ["表を印刷", "ラベルを印刷"]) {
      const button = await screen.findByRole("button", { name });
      expect(button).toHaveAttribute("aria-disabled", "true");
      fireEvent.click(button);
    }
    expect(screen.getByText("印刷する品を選んでください")).toBeInTheDocument();
    expect(screen.getByText("選択中 0 品")).toBeInTheDocument();
    expect(mockGet).not.toHaveBeenCalled();
    expect(printSpy).not.toHaveBeenCalled();
  });

  it("UI-08 / REQ-101 (a): 同じ品の表とラベルが、同じ番号のバーと番号の文字を、規格どおりの空きと幅で描く", async () => {
    mockGet.mockResolvedValue(
      ok({ verified: [verified("A", "毛糸 赤", CODE_A, "4901234567887")], excluded: [] }),
    );
    const seen: {
      modules: string;
      size: { width: string; height: string };
      paint: string[];
      text: string;
    }[] = [];
    printSpy.mockImplementation(() => {
      const sheet =
        screen.queryByTestId("instore-code-table-sheet") ??
        screen.getByTestId("instore-label-sheet");
      const svg = within(sheet).getByTestId("ean13-barcode");
      seen.push({
        modules: modulesOf(svg),
        size: sizeOf(svg),
        paint: barPaintOf(svg),
        text: sheet.textContent ?? "",
      });
    });
    renderBar(["A"]);
    await press("表を印刷");
    await waitFor(() => {
      expect(printSpy).toHaveBeenCalledTimes(1);
    });
    await press("ラベルを印刷");
    await waitFor(() => {
      expect(printSpy).toHaveBeenCalledTimes(2);
    });
    expect(mockGet).toHaveBeenNthCalledWith(1, ["A"]);
    expect(mockGet).toHaveBeenNthCalledWith(2, ["A"]);
    // 113 module の幅を mm で描く。表は 0.33 mm（37.29 mm）・高さ 12 mm、60265 は 0.3 mm（33.9 mm）・高さ 9 mm。
    // どちらも GS1 の最小 0.264 mm 以上
    expect(seen.map(({ size }) => size)).toEqual([
      { width: "37.290mm", height: "12mm" },
      { width: "33.900mm", height: "9mm" },
    ]);
    for (const { modules, paint, text } of seen) {
      // 左 11・右 7 module の空き、間の 95 module は規格の表から組んだ期待
      expect(modules.slice(0, 11)).toBe("0".repeat(11));
      expect(modules.slice(106)).toBe("0".repeat(7));
      expect(modules.slice(11, 106)).toBe(MODULES_A);
      // どのバーも黒で、上から下まで描く
      expect(paint).toEqual(["#000 y=0 h=1"]);
      expect(text).toContain(CODE_A);
      expect(text).toContain("毛糸 赤");
      expect(text).not.toContain("4901234567887");
    }
  });

  it("UI-08 / REQ-101 (c): 照合できた品と、除く理由ごとの文・番号・直し方と導線を出す", async () => {
    mockGet.mockResolvedValue(
      ok({
        verified: [verified("A", "毛糸 赤", CODE_A)],
        excluded: [
          excluded({
            product_code: "N-SHARE",
            name: "共有の品",
            original_jan: "4512345678906",
            reason: "no_instore_code",
          }),
          excluded({
            product_code: "N-ALONE",
            name: "単独の品",
            original_jan: "49123456",
            reason: "standalone",
          }),
          excluded({ product_code: "K-NONE", name: null, reason: "product_missing" }),
          excluded({
            product_code: "R-DEL",
            name: "予約の無い品",
            instore_code: "2401000070013",
            reason: "assignment_mismatch",
            assignment: {
              reason: "reservation_missing",
              product_code: "R-DEL",
              instore_code: "2401000070013",
            },
          }),
          excluded({ product_code: "S-BAD", name: "形の違う品", instore_code: "2422000010014" }),
          excluded({ product_code: "N-ZERO8", name: "全桁 0 の品", original_jan: "00000000" }),
          excluded({ product_code: "N-NOJAN", name: "番号の無い品" }),
        ],
      }),
    );
    renderBar(["A", "N-SHARE", "N-ALONE", "K-NONE", "R-DEL", "S-BAD", "N-ZERO8", "N-NOJAN"]);
    await press("表を印刷");
    const result = await screen.findByRole("status", { name: "照合の結果" });
    const item = (label: string) => {
      const found = within(result).getByText(label, { exact: false }).closest("li");
      if (found === null) throw new Error(`${label} の行がありません`);
      return found;
    };
    expect(item("毛糸 赤")).toHaveTextContent("番号を照合できました");

    const share = item("共有の品");
    expect(share).toHaveTextContent("店内コードがまだありません");
    expect(share).toHaveTextContent(
      "同じ元JAN の品と一緒に、番号入りCSV を準備して取り込むと番号が付きます",
    );
    expect(within(share).getByRole("link", { name: "一括インポート" })).toHaveAttribute(
      "href",
      "/products/import",
    );

    const alone = item("単独の品");
    expect(alone).toHaveTextContent("店内コードがまだありません");
    expect(alone).toHaveTextContent(
      "この品は今の販売番号 49123456 で売る品で、店内コードの表とラベルの対象ではありません",
    );
    expect(within(alone).queryByRole("link")).not.toBeInTheDocument();

    const missing = item("K-NONE");
    expect(missing).toHaveTextContent("商品が見つかりません");
    expect(missing).toHaveTextContent("一覧を読み直して、選び直してください");

    const mismatch = item("予約の無い品");
    expect(mismatch).toHaveTextContent("2401000070013");
    expect(mismatch).toHaveTextContent("この番号の予約が見つかりません");
    expect(within(mismatch).getByRole("link", { name: "バックアップ・復元" })).toHaveAttribute(
      "href",
      "/settings/backup",
    );
    expect(mismatch).toHaveTextContent(
      "『復元の後に直す品』にこの品がない場合は、印刷せず管理者に知らせてください",
    );
    // 復元の実行を促さない（負の試験）
    expect(mismatch.textContent).not.toMatch(/復元して|復元を実行|復元してください/);

    const bad = item("形の違う品");
    expect(bad).toHaveTextContent("2422000010014");
    expect(bad).toHaveTextContent("店内コードの形が正しくありません");
    expect(bad).toHaveTextContent("この品は刷りません。管理者に知らせてください");

    const zero = item("全桁 0 の品");
    expect(zero).toHaveTextContent("元JAN 00000000 は販売番号に使えません");
    expect(zero).toHaveTextContent("この品は刷りません。管理者に知らせてください");
    // 00000000 を販売番号として売る文は出さない（負の試験）
    expect(zero.textContent).not.toContain("今の販売番号 00000000");

    const none = item("番号の無い品");
    expect(none).toHaveTextContent("この品には販売番号がありません");
    expect(none).toHaveTextContent("この品は刷りません。管理者に知らせてください");

    await waitFor(() => {
      expect(printSpy).toHaveBeenCalledTimes(1);
    });
  });

  it("UI-08 / REQ-101 (c): 全部を除くと window.print() を呼ばない", async () => {
    mockGet.mockResolvedValue(
      ok({ verified: [], excluded: [excluded({ product_code: "D", name: "合わない品" })] }),
    );
    renderBar(["D"]);
    await press("ラベルを印刷");
    expect(await screen.findByText(/合わない品/)).toBeInTheDocument();
    expect(mockGet).toHaveBeenCalledTimes(1);
    expect(printSpy).not.toHaveBeenCalled();
  });

  it("UI-08 / REQ-101 (d): 表は今の A4 の @page、ラベルは名前つきの用紙で、選んだ面から次の紙へ続ける", async () => {
    const items = [
      verified("A", "毛糸 赤", CODE_A),
      verified("B", "毛糸 青", "2401000020018"),
      verified("C", "ボタン", "2401000030017"),
    ];
    mockGet.mockResolvedValue(ok({ verified: items, excluded: [] }));
    const pages: string[][] = [];
    const boxes: number[][][] = [];
    let labelSheetClass = "";
    let tableSheetIsNamed = true;
    printSpy.mockImplementation(() => {
      const table = screen.queryByTestId("instore-code-table-sheet");
      if (table !== null) {
        tableSheetIsNamed = table.classList.contains("label-sheet");
        return;
      }
      const sheet = screen.getByTestId("instore-label-sheet");
      labelSheetClass = sheet.className;
      boxes.push(within(sheet).getAllByTestId("label-piece").map(boxOf));
      pages.push(
        within(sheet)
          .getAllByTestId("label-paper-page")
          .map((page) =>
            within(page)
              .queryAllByTestId("label-piece")
              .map((piece) => `${piece.dataset.face ?? ""}:${piece.textContent ?? ""}`)
              .join(","),
          ),
      );
    });
    renderBar(["A", "B", "C"]);

    await press("表を印刷");
    await waitFor(() => {
      expect(printSpy).toHaveBeenCalledTimes(1);
    });
    expect(tableSheetIsNamed).toBe(false);

    const face = screen.getByLabelText("刷り始める面");
    fireEvent.change(face, { target: { value: "64" } });
    await press("ラベルを印刷");
    await waitFor(() => {
      expect(printSpy).toHaveBeenCalledTimes(2);
    });
    expect(labelSheetClass).toContain("label-sheet");
    // 照合できた 1 品ごとに 1 片。60265 の 64 面目から: 1 枚目の 64・65 面と 2 枚目の 1 面
    expect(pages[0]).toEqual([
      `64:毛糸 赤${CODE_A},65:毛糸 青2401000020018`,
      "1:ボタン2401000030017",
    ]);
    // 片の左上（紙の左上からの mm）と大きさ。メーカーの書式図の値から手で数えた期待（S4 の 4）:
    // 64 面は 13 段目の 4 列目（左 4.75＋3×(38.1＋2.5)、上 10.92＋12×21.2）、65 面は 5 列目、次の紙の 1 面は左上
    expectBox(boxes[0][0], [126.55, 265.32, 38.1, 21.2]);
    expectBox(boxes[0][1], [167.15, 265.32, 38.1, 21.2]);
    expectBox(boxes[0][2], [4.75, 10.92, 38.1, 21.2]);

    fireEvent.click(screen.getByRole("button", { name: "31297（200 面）" }));
    fireEvent.change(face, { target: { value: "200" } });
    await press("ラベルを印刷");
    await waitFor(() => {
      expect(printSpy).toHaveBeenCalledTimes(3);
    });
    // 31297 は品名を描かない試し刷りの候補。1 枚目の 200 面と 2 枚目の 1・2 面
    expect(pages[1]).toEqual([`200:${CODE_A}`, "1:2401000020018,2:2401000030017"]);
    // 200 面は 25 段目の 8 列目（左 14.5＋7×(20＋3)、上 12.5＋24×(8＋3)）、次の紙の 1・2 面は 1 段目の 1・2 列目
    expectBox(boxes[1][0], [175.5, 276.5, 20, 8]);
    expectBox(boxes[1][1], [14.5, 12.5, 20, 8]);
    expectBox(boxes[1][2], [37.5, 12.5, 20, 8]);

    // 名前つきの @page は余白 0、日報と表は今の A4 縦・余白 10 mm のまま
    const css = readFileSync(join(process.cwd(), "src/styles/globals.css"), "utf8");
    expect(css).toMatch(/@page label-sheet \{\s*size: A4 portrait;\s*margin: 0;\s*\}/);
    expect(css).toMatch(/@page \{\s*size: A4 portrait;\s*margin: 10mm;\s*\}/);
    expect(css).toMatch(/\.label-sheet \{\s*page: label-sheet;\s*\}/);
  });

  it("UI-08 / REQ-101 (d): 刷り始める面の空・0・小数・面数より大きい数では、欄の下に文を出し、読まず刷らない", async () => {
    mockGet.mockResolvedValue(ok({ verified: [verified("A", "毛糸 赤", CODE_A)], excluded: [] }));
    renderBar(["A"]);
    const face = await screen.findByLabelText("刷り始める面");
    for (const value of ["", "0", "1.5", "66"]) {
      fireEvent.change(face, { target: { value } });
      expect(screen.getByText("1 から 65 までの数を入れてください")).toBeInTheDocument();
      expect(face).toHaveAttribute("aria-invalid", "true");
      await press("ラベルを印刷");
    }
    // 31297 で 66 を入れてから 60265 に替えたときも同じ
    fireEvent.click(screen.getByRole("button", { name: "31297（200 面）" }));
    expect(screen.queryByText(/までの数を入れてください/)).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "60265（65 面）" }));
    expect(screen.getByText("1 から 65 までの数を入れてください")).toBeInTheDocument();
    await press("ラベルを印刷");
    expect(mockGet).not.toHaveBeenCalled();
    expect(printSpy).not.toHaveBeenCalled();
  });

  it("UI-08 / REQ-101 (e): 応答を待つ間に画面を離れると、応答が返っても刷らない", async () => {
    let resolve: (value: ReturnType<typeof ok>) => void = () => undefined;
    const pending = new Promise<ReturnType<typeof ok>>((done) => {
      resolve = done;
    });
    mockGet.mockReturnValueOnce(pending);
    const view = renderBar(["A"]);
    render(<PrintUnsupportedNotice />);
    await press("表を印刷");
    view.unmount();
    await act(async () => {
      resolve(ok({ verified: [verified("A", "毛糸 赤", CODE_A)], excluded: [] }));
      await pending;
      await new Promise((done) => setTimeout(done, 0));
    });
    expect(printSpy).not.toHaveBeenCalled();
    expect(screen.getByText(NOTICE)).toBeInTheDocument();
  });

  it("UI-08 / REQ-101 (e): 待つ間の 2 度押しは 1 回だけ読み 1 回だけ刷り、押した時点の用紙・面・キーで描く", async () => {
    let resolve: (value: ReturnType<typeof ok>) => void = () => undefined;
    mockGet.mockReturnValueOnce(
      new Promise((done) => {
        resolve = done;
      }),
    );
    let printed: { width: string; faces: string[] } | null = null;
    printSpy.mockImplementation(() => {
      const pieces = screen.getAllByTestId("label-piece");
      printed = {
        width: pieces[0].style.width,
        faces: pieces.map((piece) => piece.dataset.face ?? ""),
      };
    });
    renderBar(["A", "B"]);
    const face = await screen.findByLabelText("刷り始める面");
    fireEvent.change(face, { target: { value: "4" } });
    await press("ラベルを印刷");
    await press("ラベルを印刷");
    // 待つ間に用紙・面・選択を変える
    fireEvent.click(screen.getByRole("button", { name: "31297（200 面）" }));
    fireEvent.change(face, { target: { value: "10" } });
    fireEvent.click(screen.getByRole("button", { name: "選び直す" }));
    await act(async () => {
      resolve(
        ok({
          verified: [verified("A", "毛糸 赤", CODE_A), verified("B", "毛糸 青", "2401000020018")],
          excluded: [],
        }),
      );
      await new Promise((done) => setTimeout(done, 0));
    });
    await waitFor(() => {
      expect(printSpy).toHaveBeenCalledTimes(1);
    });
    expect(mockGet).toHaveBeenCalledTimes(1);
    expect(mockGet).toHaveBeenCalledWith(["A", "B"]);
    expect(printed).toEqual({ width: "38.1mm", faces: ["4", "5"] });
  });

  it("UI-08 / REQ-101 (e): 成功の後の読取りが失敗すると前の紙を刷らずに失敗を出し、もう一度押すと読み直す", async () => {
    mockGet
      .mockResolvedValueOnce(ok({ verified: [verified("A", "毛糸 赤", CODE_A)], excluded: [] }))
      .mockResolvedValueOnce(failure)
      .mockResolvedValueOnce(ok({ verified: [verified("A", "毛糸 赤", CODE_A)], excluded: [] }));
    renderBar(["A"]);
    await press("表を印刷");
    await waitFor(() => {
      expect(printSpy).toHaveBeenCalledTimes(1);
    });
    await press("表を印刷");
    expect(await screen.findByRole("alert")).toHaveTextContent("店内コードを読み取れませんでした");
    expect(screen.queryByText(/番号を照合できました/)).not.toBeInTheDocument();
    expect(printSpy).toHaveBeenCalledTimes(1);
    await press("表を印刷");
    await waitFor(() => {
      expect(printSpy).toHaveBeenCalledTimes(2);
    });
    expect(mockGet).toHaveBeenCalledTimes(3);
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("UI-08 / REQ-101 (c): 選び直すと前の照合の結果を消し、読取りを待つ間に選び直したときも届いた結果を出さない", async () => {
    mockGet.mockResolvedValueOnce(
      ok({ verified: [verified("A", "毛糸 赤", CODE_A)], excluded: [] }),
    );
    renderBar(["A"]);
    await press("表を印刷");
    expect(await screen.findByText(/番号を照合できました/)).toBeInTheDocument();
    // TD-1545: 選び直したら、前の品の結果を今の選択の結果に見せない
    fireEvent.click(screen.getByRole("button", { name: "選び直す" }));
    expect(screen.getByText("選択中 1 品")).toBeInTheDocument();
    expect(screen.queryByRole("status", { name: "照合の結果" })).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "選択を解除" }));
    expect(screen.getByText("印刷する品を選んでください")).toBeInTheDocument();
    expect(screen.queryByText(/番号を照合できました/)).not.toBeInTheDocument();

    // 読取りの失敗も、選び直したら消す
    fireEvent.click(screen.getByRole("button", { name: "選び直す" }));
    mockGet.mockResolvedValueOnce(failure);
    await press("表を印刷");
    expect(await screen.findByRole("alert")).toHaveTextContent("店内コードを読み取れませんでした");
    fireEvent.click(screen.getByRole("button", { name: "選択を解除" }));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();

    // 待つ間に選び直すと、紙は押した時点の品で刷るが、結果は今の選択に出さない
    let resolve: (value: ReturnType<typeof ok>) => void = () => undefined;
    mockGet.mockReturnValueOnce(
      new Promise((done) => {
        resolve = done;
      }),
    );
    fireEvent.click(screen.getByRole("button", { name: "選び直す" }));
    await press("表を印刷");
    fireEvent.click(screen.getByRole("button", { name: "選択を解除" }));
    await act(async () => {
      resolve(ok({ verified: [verified("C", "ボタン", "2401000030017")], excluded: [] }));
      await new Promise((done) => setTimeout(done, 0));
    });
    await waitFor(() => {
      expect(printSpy).toHaveBeenCalledTimes(2);
    });
    expect(screen.queryByText(/番号を照合できました/)).not.toBeInTheDocument();
  });

  it("UI-08 / UI-09a-D18 (e): window.print() が throw すると紙の印が外れ、Ctrl+P の案内が戻る", async () => {
    mockGet.mockResolvedValue(ok({ verified: [verified("A", "毛糸 赤", CODE_A)], excluded: [] }));
    printSpy.mockImplementation(() => {
      throw new Error("print failed");
    });
    renderBar(["A"]);
    render(<PrintUnsupportedNotice />);
    await press("表を印刷");
    await waitFor(() => {
      expect(printSpy).toHaveBeenCalledTimes(1);
    });
    expect(await screen.findAllByText(NOTICE)).not.toHaveLength(0);
  });
});
