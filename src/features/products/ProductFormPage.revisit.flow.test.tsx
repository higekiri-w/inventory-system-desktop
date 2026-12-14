// src/features/products/ProductFormPage.revisit.flow.test.tsx
//
// Test Plan wire_revisit（D-052 C23、51 UI-01b-D26、UI_TECH_STACK §2.5）: 同じ元JAN の色を足して先登録品の
// 店内コード・PLU 未反映が変わった後、保存直後の一覧と、先登録品の修正・在庫変動の履歴への直リンクが
// 古い cache の値を使わず、読み直した値（wire の番号のまま）を持つことを、実 routeTree で確かめる。
// 修正の画面（51 §7.5 Edit）と履歴の商品サマリ（66 §66.5）は店内コードを表示しないので、
// その 2 画面は「読み直したこと」と「画面が持つ値」で確かめ、表示は一覧（50 §50.6）で確かめる。

import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { createMemoryHistory, RouterProvider } from "@tanstack/react-router";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { createAppRouter } from "@/lib/app-router";
import { commands } from "@/lib/bindings";
import type { ProductWithRelations, StockDetail } from "@/lib/bindings";
import { queryKeys } from "@/lib/query-keys";
import { makeMockDepartment, makeMockProductWithRelations } from "./lib/test-fixtures";

vi.mock("@/lib/bindings", () => ({
  commands: {
    searchProducts: vi.fn(),
    listDepartments: vi.fn(),
    listSuppliers: vi.fn(),
    getProduct: vi.fn(),
    createProduct: vi.fn(),
    getUnconfirmedProductBatch: vi.fn(),
    acknowledgeProductBatch: vi.fn(),
    listPriceHistory: vi.fn(),
    getStockDetail: vi.fn(),
    listMovements: vi.fn(),
    listRecheckProducts: vi.fn(),
  },
}));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({ setTitle: vi.fn().mockResolvedValue(undefined) }),
}));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ setZoom: vi.fn().mockResolvedValue(undefined) }),
}));
vi.mock("@tanstack/react-router-devtools", () => ({
  TanStackRouterDevtools: () => null,
}));

const searchProducts = vi.mocked(commands.searchProducts);
const listDepartments = vi.mocked(commands.listDepartments);
const listSuppliers = vi.mocked(commands.listSuppliers);
const getProduct = vi.mocked(commands.getProduct);
const createProduct = vi.mocked(commands.createProduct);
const listPriceHistory = vi.mocked(commands.listPriceHistory);
const getStockDetail = vi.mocked(commands.getStockDetail);
const listMovements = vi.mocked(commands.listMovements);
const listRecheckProducts = vi.mocked(commands.listRecheckProducts);

const JAN = "4901234567887";
const PARTNER_KEY = "P-901";
// 先頭の 0 を含む店内コードは無い（先頭は 24）ので、番号は wire の文字列のまま比べる
const PARTNER_CODE = "2401000010019";
const NEW_CODE = "2401000010026";

function ok<T>(data: T) {
  return { status: "ok" as const, data };
}

/** 合成の backend: 先登録品（赤の布）の割当と、足した色 */
let partnerAssigned = false;

function partner(): ProductWithRelations {
  return makeMockProductWithRelations({
    product_code: PARTNER_KEY,
    name: "赤の布",
    jan_code: JAN,
    department_name: "布",
    plu_target: true,
    instore_code: partnerAssigned ? PARTNER_CODE : null,
    plu_dirty: partnerAssigned,
  });
}

function products(): ProductWithRelations[] {
  const added = makeMockProductWithRelations({
    product_code: NEW_CODE,
    instore_code: NEW_CODE,
    name: "青の布",
    jan_code: JAN,
    department_name: "布",
  });
  return partnerAssigned ? [partner(), added] : [partner()];
}

async function renderAppAt(href: string) {
  const router = createAppRouter({ history: createMemoryHistory({ initialEntries: [href] }) });
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={queryClient}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  );
  const go = async (to: string) => {
    await act(async () => {
      await router.navigate({ href: to });
    });
    await waitFor(() => {
      expect(router.stores.resolvedLocation.get()?.pathname).toBe(to);
    });
  };
  await waitFor(() => {
    expect(router.stores.resolvedLocation.get()?.href).toBe(href);
  });
  return { router, queryClient, go };
}

beforeEach(() => {
  partnerAssigned = false;
  vi.resetAllMocks();
  listDepartments.mockResolvedValue(ok([makeMockDepartment({ id: 1, name: "布" })]));
  listSuppliers.mockResolvedValue(ok([]));
  listPriceHistory.mockResolvedValue(ok([]));
  listRecheckProducts.mockResolvedValue(ok([]));
  searchProducts.mockImplementation(() =>
    Promise.resolve(
      ok({ items: products(), total_count: products().length, page: 1, per_page: 100 }),
    ),
  );
  getProduct.mockImplementation(() => Promise.resolve(ok(partner())));
  getStockDetail.mockImplementation(() =>
    Promise.resolve(
      ok<StockDetail>({ product: partner(), last_receiving_date: null, last_sale_date: null }),
    ),
  );
  listMovements.mockResolvedValue(ok({ items: [], total_count: 0, page: 1, per_page: 50 }));
});

afterEach(() => {
  // RootLayout が body の直下へ portal で描く要素があるので、先に React の tree を外す
  cleanup();
  document.body.replaceChildren();
});

it.each(["編集を続ける", "破棄して移動"])(
  "REQ-101 / UI-01b-D2・D30 / UI-USW-D1: 表の結果を確認した後も単品の入力を保護し、一覧の条件を保つ（%s）",
  async (choice) => {
    const user = userEvent.setup();
    const { router } = await renderAppAt("/products?q=red&dept=1&sort=name&dir=desc");
    vi.mocked(commands.getUnconfirmedProductBatch).mockResolvedValue(
      ok({
        idempotency_key: "batch-old",
        created_at: "2026-12-15T10:20:30",
        result: {
          rows: [
            { row_id: "1", product_name: "青の布", product_code: NEW_CODE, instore_code: NEW_CODE },
          ],
          reassigned: [],
          warnings: [],
        },
      }),
    );
    vi.mocked(commands.acknowledgeProductBatch).mockResolvedValue(ok(null));
    await user.click(
      await within(screen.getByRole("main")).findByRole("link", { name: "商品登録" }),
    );
    await user.type(await screen.findByLabelText(/^商品名/), "入力途中の品");
    await user.click(screen.getByRole("button", { name: "まとめて登録" }));
    await user.click(await screen.findByRole("button", { name: "結果を確認して一覧へ戻る" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(dialog).toHaveTextContent("編集内容が保存されていません");
    await user.click(within(dialog).getByRole("button", { name: choice }));
    if (choice === "編集を続ける") {
      expect(await screen.findByLabelText(/^商品名/)).toHaveValue("入力途中の品");
      expect(router.stores.resolvedLocation.get()?.pathname).toBe("/products/new");
    } else {
      await waitFor(() => {
        expect(router.stores.resolvedLocation.get()).toMatchObject({
          pathname: "/products",
          search: { q: "red", dept: 1, sort: "name", dir: "desc" },
        });
      });
    }
    expect(commands.acknowledgeProductBatch).toHaveBeenCalledWith("batch-old");
    expect(createProduct).not.toHaveBeenCalled();
  },
);

describe("同じ元JAN の色を足した後の再訪（Test Plan wire_revisit、D-052 C23）", () => {
  it("REQ-101 / UI-01b-D26 / D-052 C23: 保存直後の一覧と、先登録品の修正・履歴への直リンクが、変わった店内コードを読み直した値で持つ", async () => {
    const user = userEvent.setup();
    createProduct
      .mockResolvedValueOnce({
        status: "error",
        error: {
          kind: "duplicate",
          message: "同じ元JANの商品があります",
          field: "jan_code",
          error_id: null,
          stocktake_recovery: null,
          jan_candidates: [{ product_code: PARTNER_KEY, name: "赤の布" }],
        },
      })
      .mockImplementationOnce(() => {
        // 保存: 先登録品にも店内コードが付き、PLU 未反映になる（30 §4.2）
        partnerAssigned = true;
        return Promise.resolve(
          ok({
            product_code: NEW_CODE,
            instore_code: NEW_CODE,
            reassigned_product_codes: [PARTNER_KEY],
            warnings: [],
          }),
        );
      });

    // 保存の前に、一覧・先登録品の修正・履歴を開いて cache に持たせる（どれも店内コードなし）
    const { queryClient, go } = await renderAppAt("/products");
    expect(await screen.findByText("赤の布")).toBeInTheDocument();
    expect(screen.queryByText(/店内コード 24/)).not.toBeInTheDocument();
    await go(`/products/${PARTNER_KEY}/edit`);
    expect(await screen.findByLabelText(/^商品名/)).toHaveValue("赤の布");
    await go(`/stock/${PARTNER_KEY}/movements`);
    expect(await screen.findByText(PARTNER_KEY)).toBeInTheDocument();
    expect(getProduct).toHaveBeenCalledTimes(1);
    expect(getStockDetail).toHaveBeenCalledTimes(1);
    expect(searchProducts).toHaveBeenCalledTimes(1);

    // 同じ元JAN の色を、候補を確かめて別の商品として足す
    await go("/products/new");
    await user.type(await screen.findByLabelText(/^商品名/), "青の布");
    await user.click(screen.getByLabelText(/^部門/));
    await user.click(await screen.findByRole("option", { name: "布" }));
    await user.type(screen.getByLabelText(/^JANコード/), JAN);
    await user.clear(screen.getByLabelText(/^売価/));
    await user.type(screen.getByLabelText(/^売価/), "500");
    await user.clear(screen.getByLabelText(/^原価/));
    await user.type(screen.getByLabelText(/^原価/), "300");
    await user.click(screen.getByRole("button", { name: "登録する" }));
    const dialog = await screen.findByRole("alertdialog");
    await user.click(within(dialog).getByRole("button", { name: "別の商品として追加する" }));

    // 保存直後: 戻った一覧は読み直した値で、先登録品と足した色を販売番号で見分けられる（50 §50.6）
    expect(await screen.findByText(`店内コード ${PARTNER_CODE}`)).toBeInTheDocument();
    expect(screen.getByText(`店内コード ${NEW_CODE}`)).toBeInTheDocument();
    expect(createProduct.mock.calls[1][0]).toMatchObject({
      confirmed_candidate_keys: [PARTNER_KEY],
    });

    // 履歴への直リンク: staleTime（10 秒）の中でも cache の値を使わず読み直し、画面が持つ値は変わった番号
    await go(`/stock/${PARTNER_KEY}/movements`);
    await waitFor(() => {
      expect(getStockDetail).toHaveBeenCalledTimes(2);
    });
    await waitFor(() => {
      expect(
        queryClient.getQueryData<StockDetail>(queryKeys.stockMovements.product(PARTNER_KEY))
          ?.product,
      ).toMatchObject({ instore_code: PARTNER_CODE, plu_dirty: true });
    });
    expect(screen.getByText("赤の布")).toBeInTheDocument();

    // 修正への直リンク: 読み直した値で form を開く（不変キーと元JAN は変わらない）
    await go(`/products/${PARTNER_KEY}/edit`);
    await waitFor(() => {
      expect(getProduct).toHaveBeenCalledTimes(2);
    });
    await waitFor(() => {
      expect(
        queryClient.getQueryData<ProductWithRelations>(queryKeys.productForm.product(PARTNER_KEY)),
      ).toMatchObject({ product_code: PARTNER_KEY, instore_code: PARTNER_CODE, plu_dirty: true });
    });
    expect(await screen.findByLabelText(/^商品名/)).toHaveValue("赤の布");
    expect(screen.getByLabelText(/^JANコード/)).toHaveValue(JAN);
  });
});
