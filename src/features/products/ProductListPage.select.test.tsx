// src/features/products/ProductListPage.select.test.tsx
//
// REQ-103・REQ-402 / 50 §50.6（Test Plan row_select）: 印刷する品を行で選ぶ。商品一覧で packet `## L3` の
// 「表とラベル（選ぶ操作）」の (1)〜(10) と同じ操作をし、選択中の数と、表示中の行の印を確かめる。
// PLU書出しの未反映の一覧も同じ部品で選べ、2 つの画面の選択は混ざらない。

import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useState, type ReactNode } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { PluExportPage } from "@/features/plu-export/PluExportPage";
import { commands, type ProductSearchQuery, type ProductResponse } from "@/lib/bindings";
import { makeMockProductWithRelations } from "./lib/test-fixtures";
import { productListSelection } from "./paper/useRowSelection";
import { ProductListPage } from "./ProductListPage";
import type { ProductListSearch } from "./search";

vi.mock("@tanstack/react-router", () => ({
  Link: ({
    to,
    params,
    search,
    children,
  }: {
    to: string;
    params?: Record<string, string>;
    search?: Record<string, string>;
    children: ReactNode;
  }) => {
    const resolvedTo = params?.code !== undefined ? to.replace("$code", params.code) : to;
    const query =
      search?.returnTo !== undefined ? `?returnTo=${encodeURIComponent(search.returnTo)}` : "";
    return <a href={`${resolvedTo}${query}`}>{children}</a>;
  },
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ save: vi.fn() }));
vi.mock("@tauri-apps/plugin-fs", () => ({ writeFile: vi.fn() }));
vi.mock("sonner", () => ({ toast: { success: vi.fn(), error: vi.fn() } }));
vi.mock("@/lib/page-scroll", () => ({ scrollPageToTop: vi.fn() }));
vi.mock("@/lib/bindings", () => ({
  commands: {
    searchProducts: vi.fn(),
    listDepartments: vi.fn(),
    listPluDirty: vi.fn(),
    getPluSlotSummary: vi.fn(),
    getInstoreBarcodes: vi.fn(),
  },
}));

const mockSearch = vi.mocked(commands.searchProducts);
const mockDepartments = vi.mocked(commands.listDepartments);
const mockDirty = vi.mocked(commands.listPluDirty);
const mockSlots = vi.mocked(commands.getPluSlotSummary);
const mockGet = vi.mocked(commands.getInstoreBarcodes);

/** 合成の 55 品（P01〜P55）。表示件数 50 で 2 ページ目に 5 品 */
const CODES = Array.from({ length: 55 }, (_, index) => `P${String(index + 1).padStart(2, "0")}`);

function searchResult(query: ProductSearchQuery) {
  const matched =
    query.keyword === "該当なし" ? [] : query.sort_order === "Desc" ? [...CODES].reverse() : CODES;
  const start = (query.page - 1) * query.per_page;
  return {
    status: "ok" as const,
    data: {
      items: matched
        .slice(start, start + query.per_page)
        .map((code) => makeMockProductWithRelations({ product_code: code, name: `合成 ${code}` })),
      total_count: matched.length,
      page: query.page,
      per_page: query.per_page,
    },
  };
}

let lastSearch: ProductListSearch = {};
/** 表示件数の Select の代わりに、試験から検索の状態を変える */
let setHarnessSearch: (updater: (prev: ProductListSearch) => ProductListSearch) => void = () =>
  undefined;

function Harness({ initial }: { initial: ProductListSearch }) {
  const [search, setSearch] = useState<ProductListSearch>(initial);
  lastSearch = search;
  setHarnessSearch = setSearch;
  return <ProductListPage search={search} onSearchChange={setSearch} />;
}

function renderWithClient(ui: ReactNode) {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false, gcTime: Number.POSITIVE_INFINITY } },
  });
  return {
    queryClient,
    ...render(<QueryClientProvider client={queryClient}>{ui}</QueryClientProvider>),
  };
}

function row(code: string): HTMLElement {
  const found = screen.getByText(code, { selector: "span" }).closest("tr");
  if (found === null) throw new Error(`${code} の行がありません`);
  return found;
}

function rowsOf(grid: HTMLElement): HTMLElement[] {
  return within(grid).getAllByRole("row").slice(1);
}

/** 選択中の数と、表示中の行で印の付いた品（aria-selected と色でない印の両方） */
async function expectSelection(count: number, marked: string[]) {
  expect(await screen.findByText(`選択中 ${String(count)} 品`)).toBeInTheDocument();
  const grid = screen.queryByRole("grid");
  const shown = grid === null ? [] : rowsOf(grid);
  const selected = shown.filter((tr) => tr.getAttribute("aria-selected") === "true");
  const withMark = shown.filter((tr) => within(tr).queryByTestId("row-selected-mark") !== null);
  const codes = (trs: HTMLElement[]) =>
    trs.map((tr) => tr.querySelector("td span span:last-child")?.textContent ?? "");
  expect(codes(selected)).toEqual(marked);
  expect(codes(withMark)).toEqual(marked);
}

const click = (code: string, init: MouseEventInit = {}) => {
  fireEvent.mouseDown(row(code), { button: 0, ...init });
  fireEvent.mouseUp(window);
};

function drag(from: string, to: string[]) {
  fireEvent.mouseDown(row(from), { button: 0 });
  for (const code of to) fireEvent.mouseEnter(row(code), { buttons: 1 });
  fireEvent.mouseUp(window);
}

async function goToPage(name: "次のページ" | "前のページ", firstCode: string) {
  fireEvent.click(screen.getByRole("button", { name }));
  await screen.findByText(firstCode, { selector: "span" });
}

beforeEach(() => {
  mockSearch.mockReset();
  mockDepartments.mockReset();
  mockDirty.mockReset();
  mockSlots.mockReset();
  mockGet.mockReset();
  productListSelection.set([]);
  mockSearch.mockImplementation((query) => Promise.resolve(searchResult(query)));
  mockDepartments.mockResolvedValue({ status: "ok", data: [] });
  mockGet.mockResolvedValue({ status: "ok", data: { verified: [], excluded: [] } });
});

describe("row_select（50 §50.6、TD-1499・TD-1502）", () => {
  it("REQ-103 / UI-01a: L3 の (1)〜(10) と同じ操作で、選択中の数と表示中の行の印が合う", async () => {
    renderWithClient(<Harness initial={{ perPage: 50 }} />);
    await screen.findByText("P01", { selector: "span" });
    const grid = screen.getByRole("grid", { name: "商品の一覧" });
    expect(grid).toHaveAttribute("aria-multiselectable", "true");
    await expectSelection(0, []);

    // (1) Ctrl を押しながら 1 行目と 3 行目
    click("P01", { ctrlKey: true });
    click("P03", { ctrlKey: true });
    await expectSelection(2, ["P01", "P03"]);
    // (2) Shift を押しながら 6 行目（起点 3 行目から 6 行目までを足す）
    click("P06", { shiftKey: true });
    await expectSelection(5, ["P01", "P03", "P04", "P05", "P06"]);
    // 続けて Shift を押しながら 4 行目: 範囲は 3〜4 に縮み、Ctrl で足した 1 行目は残る（TD-1546）
    click("P04", { shiftKey: true });
    await expectSelection(3, ["P01", "P03", "P04"]);
    // (3) 選択を解除し、10 行目から 12 行目まで引っ張る
    fireEvent.click(screen.getByRole("button", { name: "選択を解除" }));
    await expectSelection(0, []);
    drag("P10", ["P11", "P12"]);
    await expectSelection(3, ["P10", "P11", "P12"]);
    // (4) 引っ張り始めた 10 行目から下の矢印を 10 回押して 20 行目へ移り、Space、続けて Shift と下の矢印
    expect(document.activeElement).toBe(row("P10"));
    for (let index = 10; index < 20; index += 1) {
      fireEvent.keyDown(row(`P${String(index)}`), { key: "ArrowDown" });
    }
    expect(document.activeElement).toBe(row("P20"));
    await expectSelection(3, ["P10", "P11", "P12"]);
    fireEvent.keyDown(row("P20"), { key: " " });
    fireEvent.keyDown(row("P20"), { key: "ArrowDown", shiftKey: true });
    await expectSelection(5, ["P10", "P11", "P12", "P20", "P21"]);
    expect(document.activeElement).toBe(row("P21"));
    // (5) 次のページで Ctrl を押しながら 1 品、前のページへ戻ると 5 行に印が残る
    await goToPage("次のページ", "P51");
    await expectSelection(5, []);
    click("P51", { ctrlKey: true });
    await expectSelection(6, ["P51"]);
    await goToPage("前のページ", "P01");
    await expectSelection(6, ["P10", "P11", "P12", "P20", "P21"]);
    // (6) 次のページで、起点の無い Shift はその行を足して起点にする（ほかの選択は残す）
    await goToPage("次のページ", "P51");
    click("P53", { shiftKey: true });
    await expectSelection(7, ["P51", "P53"]);
    // 続く Shift はそこから今のページの中を足す
    click("P55", { shiftKey: true });
    await expectSelection(9, ["P51", "P53", "P54", "P55"]);
    // (7) 同じページで普通に押すと、その 1 品だけ（ほかのページの選択も外れる）
    click("P54");
    await expectSelection(1, ["P54"]);
    // (8) 前のページで Ctrl で 1 品を足し、次のページで 2 行を引っ張る
    await goToPage("前のページ", "P01");
    click("P02", { ctrlKey: true });
    await expectSelection(2, ["P02"]);
    await goToPage("次のページ", "P51");
    drag("P51", ["P52"]);
    await expectSelection(2, ["P51", "P52"]);
    // (9) 検索の条件を変えても選択は覚える
    fireEvent.change(screen.getByRole("searchbox"), { target: { value: "該当なし" } });
    expect(await screen.findByText("該当する商品がありません")).toBeInTheDocument();
    await expectSelection(2, []);
    // (10) 検索の語を消し、選択を解除
    fireEvent.change(screen.getByRole("searchbox"), { target: { value: "" } });
    await screen.findByText("P01", { selector: "span" });
    fireEvent.click(screen.getByRole("button", { name: "選択を解除" }));
    await expectSelection(0, []);
    // 選択は URL（route の検索の状態）に出ない
    expect(Object.keys(lastSearch).every((key) => ["q", "page", "perPage"].includes(key))).toBe(
      true,
    );
  });

  it("REQ-103 / UI-01a: Shift は同じ起点から前に作った範囲と置き換えて縮み、Ctrl で足した品とほかのページの品は残す（TD-1546）", async () => {
    renderWithClient(<Harness initial={{ perPage: 50 }} />);
    await screen.findByText("P01", { selector: "span" });
    // 1 行目を Ctrl で足し、3 行目を起点に Shift で 6 行目、続けて Shift で 4 行目: 3〜6 が 3〜4 に縮む
    click("P01", { ctrlKey: true });
    click("P03", { ctrlKey: true });
    click("P06", { shiftKey: true });
    await expectSelection(5, ["P01", "P03", "P04", "P05", "P06"]);
    click("P04", { shiftKey: true });
    await expectSelection(3, ["P01", "P03", "P04"]);
    // キーボードも同じ規則: 20 行目で Space、Shift と下の矢印で 22 行目まで広げ、上の矢印で 21 行目に縮める
    act(() => {
      row("P20").focus();
    });
    fireEvent.keyDown(row("P20"), { key: " " });
    fireEvent.keyDown(row("P20"), { key: "ArrowDown", shiftKey: true });
    fireEvent.keyDown(row("P21"), { key: "ArrowDown", shiftKey: true });
    await expectSelection(6, ["P01", "P03", "P04", "P20", "P21", "P22"]);
    fireEvent.keyDown(row("P22"), { key: "ArrowUp", shiftKey: true });
    await expectSelection(5, ["P01", "P03", "P04", "P20", "P21"]);
    // 次のページで起点の無い Shift は足して起点にし、続く Shift で広げてから縮めても、前のページの 5 品は残る
    await goToPage("次のページ", "P51");
    click("P53", { shiftKey: true });
    click("P55", { shiftKey: true });
    await expectSelection(8, ["P53", "P54", "P55"]);
    click("P54", { shiftKey: true });
    await expectSelection(7, ["P53", "P54"]);
    await goToPage("前のページ", "P01");
    await expectSelection(7, ["P01", "P03", "P04", "P20", "P21"]);
    // 3 行目を押して Shift で 6 行目まで選び、「選択を解除」の後の Shift は、前の起点と範囲を使わず、押した行だけを足す
    click("P03");
    click("P06", { shiftKey: true });
    await expectSelection(4, ["P03", "P04", "P05", "P06"]);
    fireEvent.click(screen.getByRole("button", { name: "選択を解除" }));
    click("P05", { shiftKey: true });
    await expectSelection(1, ["P05"]);
  });

  it("REQ-103 / UI-01a: 表示件数だけを変えても（1 ページ目のまま）起点を消す", async () => {
    renderWithClient(<Harness initial={{ perPage: 50 }} />);
    await screen.findByText("P01", { selector: "span" });
    click("P50");
    await expectSelection(1, ["P50"]);
    act(() => {
      setHarnessSearch((prev) => ({ ...prev, perPage: 100 }));
    });
    await screen.findByText("P51", { selector: "span" });
    click("P01", { shiftKey: true });
    await expectSelection(2, ["P01", "P50"]);
    fireEvent.click(screen.getByRole("button", { name: "ラベルを印刷" }));
    await waitFor(() => {
      expect(mockGet).toHaveBeenCalledWith(["P50", "P01"]);
    });
  });

  it("REQ-103 / UI-01a: 並びを変えて起点の行がページから無くなると、起点が消える", async () => {
    renderWithClient(<Harness initial={{ perPage: 50 }} />);
    await screen.findByText("P01", { selector: "span" });
    click("P01", { ctrlKey: true });
    await expectSelection(1, ["P01"]);
    fireEvent.click(screen.getByRole("button", { name: "降順" }));
    await screen.findByText("P55", { selector: "span" });
    // 起点（P01）が今のページに無いので、Shift の押下はその行だけを足して起点にする
    click("P50", { shiftKey: true });
    await expectSelection(2, ["P50"]);
    click("P48", { shiftKey: true });
    await expectSelection(4, ["P50", "P49", "P48"]);
  });

  it("REQ-103 / UI-01a: ページが変わると、起点の行が新しいページに見えていても起点を消し、選択は残す", async () => {
    renderWithClient(<Harness initial={{ perPage: 50 }} />);
    await screen.findByText("P01", { selector: "span" });
    await goToPage("次のページ", "P51");
    click("P51");
    await expectSelection(1, ["P51"]);
    // 表示件数を 100 にして 1 ページ目へ（P51 は新しいページにも見える）
    act(() => {
      setHarnessSearch((prev) => ({ ...prev, perPage: 100, page: undefined }));
    });
    await screen.findByText("P01", { selector: "span" });
    // 起点が消えているので、Shift の押下は P01 だけを足す
    click("P01", { shiftKey: true });
    await expectSelection(2, ["P01", "P51"]);
    fireEvent.click(screen.getByRole("button", { name: "ラベルを印刷" }));
    await waitFor(() => {
      expect(mockGet).toHaveBeenCalledWith(["P51", "P01"]);
    });
  });

  it("REQ-103 / UI-01a: 「修正」を押しても選択は変わらず、商品修正から戻っても残る", async () => {
    const first = renderWithClient(<Harness initial={{ perPage: 50 }} />);
    await screen.findByText("P01", { selector: "span" });
    click("P01");
    click("P02", { ctrlKey: true });
    await expectSelection(2, ["P01", "P02"]);
    const edit = within(row("P03")).getByRole("link", { name: "修正" });
    fireEvent.mouseDown(edit, { button: 0 });
    fireEvent.click(edit);
    await expectSelection(2, ["P01", "P02"]);
    // 修正の戻り先に選択を書かない
    expect(decodeURIComponent(edit.getAttribute("href") ?? "")).not.toMatch(/P01|P02/);
    // 商品修正へ移って戻る（一覧の画面を外して描き直す）
    first.unmount();
    renderWithClient(<Harness initial={{ perPage: 50 }} />);
    await screen.findByText("P01", { selector: "span" });
    await expectSelection(2, ["P01", "P02"]);
  });

  it("REQ-402 / UI-08: PLU書出しの未反映の一覧も同じ部品で選べ、読み直しで無くなった品を外し、商品一覧の選択と混ざらない", async () => {
    const dirty = (code: string): ProductResponse => ({
      product_code: code,
      jan_code: null,
      name: `合成 ${code}`,
      department_id: 1,
      selling_price: 500,
      cost_price_centi: 300,
      stock_unit: "pcs",
      stock_quantity: 1,
      plu_dirty: true,
      plu_exported_at: null,
    });
    mockDirty.mockResolvedValue({ status: "ok", data: [dirty("A"), dirty("B"), dirty("C")] });
    mockSlots.mockResolvedValue({
      status: "ok",
      data: { snapshot_at: "2026-12-16T12:00:00", has_settlement_no: true, settlement_no: 1 },
    });
    productListSelection.set(["P09"]);
    const { queryClient } = renderWithClient(<PluExportPage />);
    await screen.findByText("A", { selector: "span" });
    const grid = screen.getByRole("grid", { name: "未反映商品の一覧" });
    expect(grid).toHaveAttribute("aria-multiselectable", "true");
    await expectSelection(0, []);
    click("A");
    click("B", { ctrlKey: true });
    await expectSelection(2, ["A", "B"]);
    click("C", { shiftKey: true });
    await expectSelection(3, ["A", "B", "C"]);
    click("C", { ctrlKey: true });
    await expectSelection(2, ["A", "B"]);
    expect(productListSelection.get()).toEqual(["P09"]);

    // 確定の後のように、読み直した一覧が B・C になる（A が外れる）
    mockDirty.mockResolvedValue({ status: "ok", data: [dirty("B"), dirty("C")] });
    await act(() => queryClient.invalidateQueries());
    await waitFor(() => {
      expect(screen.queryByText("A", { selector: "span" })).not.toBeInTheDocument();
    });
    await expectSelection(1, ["B"]);
    fireEvent.click(screen.getByRole("button", { name: "表を印刷" }));
    await waitFor(() => {
      expect(mockGet).toHaveBeenCalledWith(["B"]);
    });
    // 続く Shift で C を足しても、外した A は戻らない
    click("C", { shiftKey: true });
    await expectSelection(2, ["B", "C"]);
    fireEvent.click(screen.getByRole("button", { name: "ラベルを印刷" }));
    await waitFor(() => {
      expect(mockGet).toHaveBeenLastCalledWith(["B", "C"]);
    });
    expect(productListSelection.get()).toEqual(["P09"]);
  });
});
