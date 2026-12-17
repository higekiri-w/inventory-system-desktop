// src/features/products/paper/InstoreBarcodePrint.flow.test.tsx
//
// REQ-103・REQ-402 / 67 §67.12a（Test Plan barcode_print の (b)）: メニューの「商品管理」から「商品検索・一覧」と
// 「PLU書出し」へ入り、どちらでも 1 品と複数品を選んで刷るまで進む。get_instore_barcodes には選んだ品の
// 商品コードだけが渡り、押すたびに呼ばれる。

import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { createMemoryHistory, createRouter, RouterProvider } from "@tanstack/react-router";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { productListSelection } from "@/features/products/paper/useRowSelection";
import { makeMockProductWithRelations } from "@/features/products/lib/test-fixtures";
import { commands, type InstoreBarcodes, type ProductResponse } from "@/lib/bindings";
import { routeTree } from "@/routeTree.gen";

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({ setTitle: vi.fn().mockResolvedValue(undefined) }),
}));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ setZoom: vi.fn().mockResolvedValue(undefined) }),
}));
vi.mock("@tanstack/react-router-devtools", () => ({ TanStackRouterDevtools: () => null }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ save: vi.fn() }));
vi.mock("@tauri-apps/plugin-fs", () => ({ writeFile: vi.fn() }));
vi.mock("@/lib/bindings", () => ({
  commands: {
    checkAutoBackup: vi.fn(),
    checkOffsiteBackup: vi.fn(),
    searchProducts: vi.fn(),
    listDepartments: vi.fn(),
    listPluDirty: vi.fn(),
    getPluSlotSummary: vi.fn(),
    getInstoreBarcodes: vi.fn(),
  },
}));

const mockGet = vi.mocked(commands.getInstoreBarcodes);

const CODES: Record<string, string> = {
  A: "2401000010019",
  B: "2401000020018",
  C: "2401000030017",
};

function barcodes(keys: string[]): InstoreBarcodes {
  return {
    verified: keys.map((key) => ({
      product_code: key,
      name: `合成 ${key}`,
      original_jan: null,
      instore_code: CODES[key],
    })),
    excluded: [],
  };
}

function dirty(code: string): ProductResponse {
  return {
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
  };
}

let printSpy = vi.fn<() => void>();

beforeEach(() => {
  vi.clearAllMocks();
  productListSelection.set([]);
  printSpy = vi.fn<() => void>();
  Object.defineProperty(window, "print", { value: printSpy, configurable: true, writable: true });
  vi.mocked(commands.checkAutoBackup).mockResolvedValue({ status: "ok", data: false });
  vi.mocked(commands.checkOffsiteBackup).mockResolvedValue({
    status: "ok",
    data: { kind: "not_prepared" },
  });
  vi.mocked(commands.listDepartments).mockResolvedValue({ status: "ok", data: [] });
  vi.mocked(commands.searchProducts).mockResolvedValue({
    status: "ok",
    data: {
      items: ["A", "B", "C"].map((code) =>
        makeMockProductWithRelations({ product_code: code, name: `合成 ${code}` }),
      ),
      total_count: 3,
      page: 1,
      per_page: 100,
    },
  });
  vi.mocked(commands.listPluDirty).mockResolvedValue({
    status: "ok",
    data: ["A", "B", "C"].map(dirty),
  });
  vi.mocked(commands.getPluSlotSummary).mockResolvedValue({
    status: "ok",
    data: { snapshot_at: "2026-12-16T12:00:00", has_settlement_no: true, settlement_no: 1 },
  });
  mockGet.mockImplementation((keys) => Promise.resolve({ status: "ok", data: barcodes(keys) }));
});

function renderApp() {
  const router = createRouter({
    routeTree,
    history: createMemoryHistory({ initialEntries: ["/"] }),
  });
  render(
    <QueryClientProvider
      client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
    >
      <RouterProvider router={router} />
    </QueryClientProvider>,
  );
  return router;
}

async function openFromMenu(label: "商品検索・一覧" | "PLU書出し") {
  const area = (await screen.findByRole("heading", { name: "商品管理" })).parentElement;
  if (area === null) throw new Error("商品管理のメニューがありません");
  fireEvent.click(within(area).getByRole("link", { name: new RegExp(label) }));
}

function row(code: string) {
  const found = screen.getByText(code, { selector: "span" }).closest("tr");
  if (found === null) throw new Error(`${code} の行がありません`);
  return found;
}

function select(code: string, ctrlKey = false) {
  fireEvent.mouseDown(row(code), { button: 0, ctrlKey });
  fireEvent.mouseUp(window);
}

async function printAndExpect(name: "表を印刷" | "ラベルを印刷", keys: string[], times: number) {
  fireEvent.click(screen.getByRole("button", { name }));
  await waitFor(() => {
    expect(printSpy).toHaveBeenCalledTimes(times);
  });
  expect(mockGet).toHaveBeenLastCalledWith(keys);
  expect(mockGet).toHaveBeenCalledTimes(times);
}

describe("barcode_print (b) メニューから 2 つの画面で刷る（67 §67.12a）", () => {
  it("REQ-103 / UI-01a: 商品管理 → 商品検索・一覧で、1 品の表と複数品のラベルを刷る", async () => {
    const router = renderApp();
    await openFromMenu("商品検索・一覧");
    await screen.findByText("A", { selector: "span" });
    expect(router.state.location.pathname).toBe("/products");
    select("B");
    await printAndExpect("表を印刷", ["B"], 1);
    select("A", true);
    select("C", true);
    await printAndExpect("ラベルを印刷", ["B", "A", "C"], 2);
    // 押すたびに読む（結果を使い回さない）
    await printAndExpect("ラベルを印刷", ["B", "A", "C"], 3);
  });

  it("REQ-402 / UI-08: 商品管理 → PLU書出しの未反映の一覧で、1 品の表と複数品のラベルを刷る", async () => {
    const router = renderApp();
    await openFromMenu("PLU書出し");
    await screen.findByText("A", { selector: "span" });
    expect(router.state.location.pathname).toBe("/products/plu-export");
    select("A");
    await printAndExpect("表を印刷", ["A"], 1);
    select("B");
    select("C", true);
    await printAndExpect("ラベルを印刷", ["B", "C"], 2);
  });
});
