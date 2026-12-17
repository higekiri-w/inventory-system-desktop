// src/features/stocktake/StocktakePage.test.tsx
//
// REQ-205 / UI-10 Test Design Matrix T1〜T16（UI-10-D10）+ T17（UI-10-D11）+ T18〜T20（契約監査）+ T21（UI-10-D10 差異符号、受入台本 L3 起源）

import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { makeMockProductWithRelations } from "@/features/products/lib/test-fixtures";
import { commands } from "@/lib/bindings";
import type {
  CmdErrorKind,
  CountRecoveryTarget,
  Department,
  NextYearPreview,
  StockCountSaveResult,
  Stocktake,
  StocktakeItemDetail,
  StocktakeItemLookup,
} from "@/lib/bindings";
import { scrollPageToTop } from "@/lib/page-scroll";
import { d052InvalidationOracle, expectExactInvalidations } from "@/test/invalidation-oracle";
import { renderWithRouter } from "@/test/render-with-router";

import { StocktakePage, StocktakeProgressHeader } from "./StocktakePage";
import type { StocktakeSearch } from "./types";

vi.mock("sonner", () => ({
  toast: { success: vi.fn(), error: vi.fn() },
}));

vi.mock("@/lib/bindings", () => ({
  commands: {
    listDepartments: vi.fn(),
    getActiveStocktake: vi.fn(),
    getLastCompletedStocktake: vi.fn(),
    startStocktake: vi.fn(),
    getStocktakeItems: vi.fn(),
    findStocktakeItem: vi.fn(),
    saveStockCount: vi.fn(),
    previewStockCountPlacement: vi.fn(),
    zeroUncountedItems: vi.fn(),
    listRecheckProducts: vi.fn(),
    completeStocktake: vi.fn(),
    previewNextYearPurchases: vi.fn(),
    searchProducts: vi.fn(),
  },
}));
vi.mock("@/lib/page-scroll", () => ({ scrollPageToTop: vi.fn() }));

const mockListDepartments = vi.mocked(commands.listDepartments);
const mockSearchProducts = vi.mocked(commands.searchProducts);
const mockGetActive = vi.mocked(commands.getActiveStocktake);
const mockGetLast = vi.mocked(commands.getLastCompletedStocktake);
const mockStart = vi.mocked(commands.startStocktake);
const mockGetItems = vi.mocked(commands.getStocktakeItems);
const mockFindItem = vi.mocked(commands.findStocktakeItem);
const mockSave = vi.mocked(commands.saveStockCount);
const mockPreviewPlacement = vi.mocked(commands.previewStockCountPlacement);
const mockZero = vi.mocked(commands.zeroUncountedItems);
const mockListRecheck = vi.mocked(commands.listRecheckProducts);
const mockComplete = vi.mocked(commands.completeStocktake);
const mockPreviewNextYear = vi.mocked(commands.previewNextYearPurchases);
const mockScrollPageToTop = vi.mocked(scrollPageToTop);

function ok<T>(data: T) {
  return { status: "ok" as const, data };
}

// 42 CMD-10 の読取りの応答（明細 1 件・この棚卸しに無い）
function found(detail: StocktakeItemDetail) {
  return ok<StocktakeItemLookup>({ kind: "item", item: detail });
}

/// 番号で見つからないとき、棚卸しは商品コードの完全一致を 1 回引いてから品名の検索へ回る（35 §20.4、TD-1548）。
/// 品名の検索を確かめる試験は、番号と商品コードの 2 回分の notFound を並べる
function notFound() {
  return ok<StocktakeItemLookup>({ kind: "not_found" });
}

function cmdError(kind: CmdErrorKind, message: string) {
  return {
    status: "error" as const,
    error: { kind, message, field: null, error_id: null, stocktake_recovery: null },
  };
}

function stocktakeItem(overrides: Partial<StocktakeItemDetail> = {}): StocktakeItemDetail {
  return { ...baseStocktakeItem(), ...overrides };
}

function activeStocktake(overrides: Partial<Stocktake> = {}): Stocktake {
  return {
    id: 77,
    started_at: "2026-10-01T09:00:00",
    completed_at: null,
    status: "in_progress",
    total_cost: null,
    ...overrides,
  };
}

function baseStocktakeItem(): StocktakeItemDetail {
  return {
    id: 501,
    stocktake_id: 77,
    product_code: "P-001",
    name: "赤い糸",
    department_name: "毛糸",
    system_stock: 10,
    actual_count: null,
    counted_at: null,
    current_stock: 10,
    is_discontinued: false,
    stock_unit: "pcs",
    count_value: null,
    count_kind: null,
    count_business_date: null,
    stock_range_low: null,
    stock_range_high: null,
    recount_reasons: [],
    difference: null,
  };
}

function listResponse(overrides: Partial<Awaited<ReturnType<typeof baseListResponse>>> = {}) {
  return ok({ ...baseListResponse(), ...overrides });
}

function baseListResponse() {
  return {
    items: [baseStocktakeItem(), stocktakeItem({ id: 502, product_code: "P-002", name: "青い糸" })],
    progress: { total_items: 2, counted_items: 1, uncounted_items: 1 },
    total_count: 2,
    page: 1,
    per_page: 200,
  };
}

function renderWithClient(
  ui: ReactNode,
  {
    onSearchChange = vi.fn(),
  }: { onSearchChange?: (updater: (prev: StocktakeSearch) => StocktakeSearch) => void } = {},
) {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false, gcTime: Number.POSITIVE_INFINITY } },
  });
  const invalidateSpy = vi.spyOn(queryClient, "invalidateQueries");
  return {
    queryClient,
    invalidateSpy,
    onSearchChange,
    ...render(<QueryClientProvider client={queryClient}>{ui}</QueryClientProvider>),
  };
}

async function renderPage(search: StocktakeSearch = {}) {
  const onSearchChange = vi.fn();
  const utils = renderWithClient(
    <StocktakePage search={search} onSearchChange={onSearchChange} />,
    {
      onSearchChange,
    },
  );
  await screen.findByRole("heading", { name: "棚卸し" });
  return utils;
}

// 計数の日付は PC の今日（73）。Date だけを差し替え、timer は本物のまま
const TODAY = "2026-10-02";

/** 翌年の分の読取りの応答（既定は候補・名指しなし、境のある問屋あり。D-178） */
function nextYear(overrides: Partial<NextYearPreview> = {}): NextYearPreview {
  return { candidates: [], clamped: [], unassigned: [], cutoff_exists: true, ...overrides };
}

/** 確認の窓の翌年の分の読取りが済む（成功か失敗が出る）まで待つ。それまで「確定する」は押せない（D-178） */
async function nextYearSettled() {
  await waitFor(() => {
    expect(screen.queryByText("翌年の仕入れを読み込んでいます")).not.toBeInTheDocument();
  });
}

/** 確認の窓で基準日を選ぶ（12/31 以外は確認も入れる。D-167・73 UI-10-D4）。翌年の分の読取りまで待つ */
async function chooseBaseDate(user: ReturnType<typeof userEvent.setup>, date = TODAY) {
  fireEvent.change(await screen.findByLabelText("基準日（この日の終わりの在庫で評価します）"), {
    target: { value: date },
  });
  if (!date.endsWith("-12-31")) {
    await user.click(screen.getByLabelText(`${date} の時点で評価します（12/31 ではありません）`));
  }
  await nextYearSettled();
}

function saveResult(overrides: Partial<StockCountSaveResult> = {}) {
  return ok({
    id: 9001,
    count_kind: "default" as const,
    stock: 8,
    stock_range_low: null,
    stock_range_high: null,
    recount_reasons: [],
    later_count_exists: false,
    ...overrides,
  });
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 9, 2, 10, 0, 0));
  mockListDepartments.mockReset();
  mockGetActive.mockReset();
  mockGetLast.mockReset();
  mockStart.mockReset();
  mockGetItems.mockReset();
  mockFindItem.mockReset();
  mockSave.mockReset();
  mockPreviewPlacement.mockReset();
  mockZero.mockReset();
  mockListRecheck.mockReset();
  mockListRecheck.mockResolvedValue(ok([]));
  mockComplete.mockReset();
  mockPreviewNextYear.mockReset();
  mockPreviewNextYear.mockResolvedValue(ok(nextYear()));
  mockSearchProducts.mockReset();
  mockScrollPageToTop.mockReset();
  mockSearchProducts.mockResolvedValue(ok({ items: [], total_count: 0, page: 1, per_page: 10 }));

  const departments: Department[] = [
    {
      id: 1,
      name: "毛糸",
      z005_name: null,
      created_at: "2026-01-01T00:00:00",
    },
  ];
  mockListDepartments.mockResolvedValue(ok(departments));
  mockGetActive.mockResolvedValue(ok(null));
  mockGetLast.mockResolvedValue(
    ok({
      stocktake_id: 10,
      completed_at: "2026-09-30T18:00:00",
      total_cost: 2000,
    }),
  );
  mockStart.mockResolvedValue(ok({ stocktake_id: 77, item_count: 2 }));
  mockGetItems.mockResolvedValue(listResponse());
  mockFindItem.mockResolvedValue(found(baseStocktakeItem()));
  mockSave.mockResolvedValue(saveResult());
  mockZero.mockResolvedValue(ok([]));
  mockComplete.mockResolvedValue(
    ok({
      total_cost: 2500,
      total_items: 2,
      integrity_result: {
        mismatches: [],
        mismatch_count: 0,
        checked_count: 2,
        allocation_issues: [],
      },
    }),
  );
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

/** 42 の SaveStockCountRequest（既定の計数・今日） */
function defaultCount(countValue: number, stocktakeItemId: number | null = 501) {
  return {
    product_code: "P-001",
    count_value: countValue,
    fresh: false,
    business_date: TODAY,
    stocktake_item_id: stocktakeItemId,
  };
}

describe("StocktakePage (UI-10)", () => {
  it("T1 not-started shows start CTA and last summary; active CMD state shows counting display", async () => {
    const first = await renderPage();

    expect(await screen.findByRole("button", { name: "棚卸しを開始する" })).toBeInTheDocument();
    expect(
      await screen.findByText("前回の棚卸し（2026-09-30 18:00:00）: 仕入原価総額 ¥2,000"),
    ).toBeInTheDocument();
    first.unmount();

    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    await renderPage();

    expect(await screen.findByText("棚卸し中（開始日: 2026-10-01 09:00:00）")).toBeInTheDocument();
    expect(await screen.findByText("入力済み 1 / 全 2")).toBeInTheDocument();
  });

  it("T2 start CTA calls startStocktake once and enters counting screen", async () => {
    const user = userEvent.setup();
    mockGetActive.mockResolvedValueOnce(ok(null)).mockResolvedValue(ok(activeStocktake()));
    const { invalidateSpy } = await renderPage();

    await user.click(await screen.findByRole("button", { name: "棚卸しを開始する" }));

    await waitFor(() => {
      expect(mockStart).toHaveBeenCalledTimes(1);
    });
    expect(await screen.findByText("棚卸し中（開始日: 2026-10-01 09:00:00）")).toBeInTheDocument();
    expect(mockGetItems).toHaveBeenCalledWith(77, null, null, 1, 50);
    expectExactInvalidations(invalidateSpy.mock.calls, d052InvalidationOracle.stocktakeStart());
  });

  it("T3 department filter and uncounted toggle change getStocktakeItems params", async () => {
    const user = userEvent.setup();
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    await renderPage();
    await screen.findByText("棚卸し中（開始日: 2026-10-01 09:00:00）");

    await user.click(screen.getByRole("combobox", { name: "部門" }));
    await user.click(screen.getByRole("option", { name: "毛糸" }));
    await user.click(screen.getByLabelText("未入力のみ表示"));

    await waitFor(() => {
      expect(mockGetItems).toHaveBeenLastCalledWith(77, 1, false, 1, 50);
    });
  });

  it("SC8 (AC13): changing the department filter resets page to 1 even after totalCount shrinks below the current page (existing reset handler, page-reset oracle)", async () => {
    const user = userEvent.setup();
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    // 開始時は総件数が多く page 3 でも範囲内、フィルタ変更後は総件数が減る想定でも
    // 既存 handler が page を 1 へリセットするため page > totalPages のまま描画されない。
    mockGetItems
      .mockResolvedValueOnce(listResponse({ total_count: 250, page: 3, per_page: 50 }))
      .mockResolvedValue(listResponse({ total_count: 1, page: 1, per_page: 50 }));
    await renderPage({ page: 3 });
    await screen.findByText("棚卸し中（開始日: 2026-10-01 09:00:00）");

    await user.click(screen.getByRole("combobox", { name: "部門" }));
    await user.click(screen.getByRole("option", { name: "毛糸" }));

    await waitFor(() => {
      expect(mockGetItems).toHaveBeenLastCalledWith(77, 1, null, 1, 50);
    });
  });

  it("T4 code/JAN resolve then quantity saves with found item id", async () => {
    const user = userEvent.setup();
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    await renderPage();
    await screen.findByText("棚卸し中（開始日: 2026-10-01 09:00:00）");

    await user.type(screen.getByLabelText("商品を検索・スキャン"), "4900000000001");
    await user.click(screen.getByRole("button", { name: "対象を確認" }));
    await user.clear(await screen.findByLabelText("実際の数"));
    await user.type(screen.getByLabelText("実際の数"), "8");
    await user.click(screen.getByRole("button", { name: "数を保存" }));

    expect(mockFindItem).toHaveBeenCalledWith(77, { kind: "number", number: "4900000000001" });
    await waitFor(() => {
      expect(mockSave).toHaveBeenCalledTimes(1);
    });
    expect(mockSave).toHaveBeenCalledWith(defaultCount(8));
  });

  it("DSR-17 T15: StocktakeCountEntry mount focus prevents native scroll", async () => {
    const focus = vi.spyOn(HTMLInputElement.prototype, "focus");
    mockGetActive.mockResolvedValue(ok(activeStocktake()));

    await renderPage();
    const codeInput = await screen.findByLabelText("商品を検索・スキャン");
    const callIndex = focus.mock.contexts.findIndex((context) => context === codeInput);

    expect(callIndex).toBeGreaterThanOrEqual(0);
    expect(focus.mock.calls[callIndex]).toEqual([{ preventScroll: true }]);
  });

  it("T17 focus moves code→quantity→code across scan cycle for continuous HID scanning (UI-10-D11)", async () => {
    const user = userEvent.setup();
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    await renderPage();
    await screen.findByText("棚卸し中（開始日: 2026-10-01 09:00:00）");

    await waitFor(() => {
      expect(screen.getByLabelText("商品を検索・スキャン")).toHaveFocus();
    });

    await user.type(screen.getByLabelText("商品を検索・スキャン"), "4900000000001{Enter}");
    await screen.findByLabelText("実際の数");

    await waitFor(() => {
      expect(screen.getByLabelText("実際の数")).toHaveFocus();
    });

    await user.clear(screen.getByLabelText("実際の数"));
    await user.type(screen.getByLabelText("実際の数"), "8{Enter}");

    await waitFor(() => {
      expect(mockSave).toHaveBeenCalledWith(defaultCount(8));
    });
    await waitFor(() => {
      expect(screen.getByLabelText("商品を検索・スキャン")).toHaveFocus();
    });
  });

  it("T5 target none shows recovery text and does not update count", async () => {
    const user = userEvent.setup();
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockFindItem.mockResolvedValueOnce(notFound()).mockResolvedValueOnce(notFound());
    await renderPage();
    await screen.findByText("棚卸し中（開始日: 2026-10-01 09:00:00）");

    await user.type(screen.getByLabelText("商品を検索・スキャン"), "NOPE");
    await user.click(screen.getByRole("button", { name: "対象を確認" }));

    expect(
      await screen.findByText(
        "この商品は棚卸しの対象にありません。商品コードまたはJANを確認してください。新しく登録した商品は自動で追加されます",
      ),
    ).toBeInTheDocument();
    expect(mockSave).not.toHaveBeenCalled();
  });

  it("T6 counted item can be overwritten without confirmation", async () => {
    const user = userEvent.setup();
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    // 明細の実数がある商品は効く計数も持つ（35 の読取り）。欄の文は「入れ直す」と同じ条件で出る
    mockFindItem.mockResolvedValueOnce(
      found(
        stocktakeItem({
          actual_count: 5,
          count_value: 5,
          count_kind: "default",
          count_business_date: "2026-10-01",
        }),
      ),
    );
    await renderPage();
    await screen.findByText("棚卸し中（開始日: 2026-10-01 09:00:00）");

    await user.type(screen.getByLabelText("商品を検索・スキャン"), "P-001");
    await user.click(screen.getByRole("button", { name: "対象を確認" }));

    expect(
      await screen.findByText(
        "数を直すときは「入れ直す」を押してください。同じ日付で「数を保存」から違う数を入れると、数え直しが必要になります",
      ),
    ).toBeInTheDocument();
    await user.clear(screen.getByLabelText("実際の数"));
    await user.type(screen.getByLabelText("実際の数"), "6");
    await user.click(screen.getByRole("button", { name: "数を保存" }));

    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    await waitFor(() => {
      expect(mockSave).toHaveBeenCalledWith(defaultCount(6));
    });
  });

  it("T7 progress display matches progress payload", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockGetItems.mockResolvedValueOnce(
      listResponse({ progress: { total_items: 10, counted_items: 7, uncounted_items: 3 } }),
    );
    await renderPage();

    expect(await screen.findByText("入力済み 7 / 全 10")).toBeInTheDocument();
    expect(screen.getByRole("progressbar", { name: "棚卸し進捗" })).toHaveAttribute(
      "aria-valuenow",
      "70",
    );
  });

  it("SF1 (T16) list shows the effective count's business date in the last-count column, blank for uncounted items (UI-10-D10)", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    // 行は BIZ の出す状態（count_business_date と difference は同じ効く計数から。35「読取り」）
    mockGetItems.mockResolvedValueOnce(
      listResponse({
        items: [
          stocktakeItem({
            id: 601,
            product_code: "P-901",
            name: "差異あり商品",
            system_stock: 10,
            current_stock: 12,
            actual_count: 9,
            counted_at: "2026-10-01T09:05:00",
            count_business_date: "2026-09-28",
            // 差異は BIZ の値（35「読取り」）。値の期待（+3）は変えない
            difference: 3,
          }),
          stocktakeItem({
            id: 602,
            product_code: "P-902",
            name: "未入力商品",
            current_stock: 5,
            actual_count: null,
            counted_at: null,
          }),
          stocktakeItem({
            id: 603,
            product_code: "P-903",
            name: "前に数えた未入力商品",
            actual_count: null,
            counted_at: null,
            count_business_date: "2026-09-20",
            difference: -1,
          }),
          stocktakeItem({
            id: 604,
            product_code: "P-904",
            name: "ゼロの商品",
            actual_count: 0,
            counted_at: "2026-09-27T17:00:00",
            count_business_date: "2026-09-27",
            difference: -2,
          }),
          stocktakeItem({
            id: 605,
            product_code: "P-905",
            name: "業務日の無い商品",
            actual_count: 4,
            counted_at: "2026-10-02T10:00:00",
            count_business_date: null,
          }),
        ],
      }),
    );
    await renderPage();

    const table = await screen.findByRole("table");
    const rowOf = (name: string) => {
      const row = within(table).getByText(name).closest("tr");
      if (row === null) throw new Error(`row not found: ${name}`);
      return row;
    };
    const lastCountCell = (row: HTMLElement) => {
      const cells = within(row).getAllByRole("cell");
      return cells[cells.length - 1];
    };

    const row = rowOf("差異あり商品");
    // 表示される在庫値は差異の計算根拠と同じ current_stock（12）であり、
    // system_stock（10）ではないことを検証する（Codex レビュー P2 是正）。
    expect(within(row).getByText("12")).toBeInTheDocument();
    expect(within(row).queryByText("10")).not.toBeInTheDocument();
    expect(within(row).getByText("+3")).toBeInTheDocument();
    expect(lastCountCell(row)).toHaveTextContent(/^2026-09-28$/);
    expect(within(row).queryByText(/2026-10-01/)).not.toBeInTheDocument();

    // 計数の無い未入力の行: 差異と最終カウントが「—」
    const uncountedRow = rowOf("未入力商品");
    expect(within(uncountedRow).getAllByText("—")).toHaveLength(2);
    expect(lastCountCell(uncountedRow)).toHaveTextContent(/^—$/);

    // 前の計数を持つ未入力の行: 最終カウントは「—」（差異は BIZ の値）
    const previouslyCountedRow = rowOf("前に数えた未入力商品");
    expect(lastCountCell(previouslyCountedRow)).toHaveTextContent(/^—$/);
    expect(within(previouslyCountedRow).queryByText(/2026-09-20/)).not.toBeInTheDocument();

    // actual_count 0 は計数
    expect(lastCountCell(rowOf("ゼロの商品"))).toHaveTextContent(/^2026-09-27$/);

    // 業務日が null なら保存の時刻へ戻さない
    const noDateRow = rowOf("業務日の無い商品");
    expect(lastCountCell(noDateRow)).toHaveTextContent(/^—$/);
    expect(within(noDateRow).queryByText(/2026-10-02/)).not.toBeInTheDocument();
  });

  it("T8 negative actual_count shows FieldError and is not sent", async () => {
    const user = userEvent.setup();
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    await renderPage();
    await screen.findByText("棚卸し中（開始日: 2026-10-01 09:00:00）");

    await user.type(screen.getByLabelText("商品を検索・スキャン"), "P-001");
    await user.click(screen.getByRole("button", { name: "対象を確認" }));
    await user.clear(await screen.findByLabelText("実際の数"));
    await user.type(screen.getByLabelText("実際の数"), "-1");
    await user.click(screen.getByRole("button", { name: "数を保存" }));

    expect(await screen.findByText("0以上の数値を入力してください")).toBeInTheDocument();
    expect(mockSave).not.toHaveBeenCalled();
  });

  it("T-C5-1 empty quantity + Enter shows FieldError and does not call saveStockCount", async () => {
    const user = userEvent.setup();
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    await renderPage();
    await screen.findByText("棚卸し中（開始日: 2026-10-01 09:00:00）");

    await user.type(screen.getByLabelText("商品を検索・スキャン"), "P-001{Enter}");
    const quantityInput = await screen.findByLabelText("実際の数");
    await user.clear(quantityInput);
    await user.type(quantityInput, "{Enter}");

    expect(await screen.findByText("数量を入力してください")).toBeInTheDocument();
    expect(mockSave).not.toHaveBeenCalled();
  });

  it("T-C5-2 empty quantity + save click shows FieldError and does not call saveStockCount", async () => {
    const user = userEvent.setup();
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    await renderPage();
    await screen.findByText("棚卸し中（開始日: 2026-10-01 09:00:00）");

    await user.type(screen.getByLabelText("商品を検索・スキャン"), "P-001{Enter}");
    await user.clear(await screen.findByLabelText("実際の数"));
    await user.click(screen.getByRole("button", { name: "数を保存" }));

    expect(await screen.findByText("数量を入力してください")).toBeInTheDocument();
    expect(mockSave).not.toHaveBeenCalled();
  });

  it("T-C5-3 whitespace-only quantity + Enter shows FieldError and does not call saveStockCount", async () => {
    const user = userEvent.setup();
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    await renderPage();
    await screen.findByText("棚卸し中（開始日: 2026-10-01 09:00:00）");

    await user.type(screen.getByLabelText("商品を検索・スキャン"), "P-001{Enter}");
    const quantityInput = await screen.findByLabelText("実際の数");
    await user.clear(quantityInput);
    await user.type(quantityInput, "  {Enter}");

    expect(await screen.findByText("数量を入力してください")).toBeInTheDocument();
    expect(mockSave).not.toHaveBeenCalled();
  });

  it('T-C5-4 explicit "0" + Enter calls saveStockCount with 0 and shows no FieldError', async () => {
    const user = userEvent.setup();
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    await renderPage();
    await screen.findByText("棚卸し中（開始日: 2026-10-01 09:00:00）");

    await user.type(screen.getByLabelText("商品を検索・スキャン"), "P-001{Enter}");
    const quantityInput = await screen.findByLabelText("実際の数");
    await user.clear(quantityInput);
    await user.type(quantityInput, "0{Enter}");

    await waitFor(() => {
      expect(mockSave).toHaveBeenCalledWith(defaultCount(0));
    });
    expect(screen.queryByText("数量を入力してください")).not.toBeInTheDocument();
  });

  it("T11 result shows total_cost, adjusted_items, and last comparison", async () => {
    const user = userEvent.setup();
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    await renderPage();

    await user.click(await screen.findByRole("button", { name: "棚卸しを確定する" }));
    await chooseBaseDate(user);
    await user.click(screen.getByRole("button", { name: "確定する" }));

    expect(await screen.findByRole("heading", { name: "棚卸し結果" })).toBeInTheDocument();
    expect(screen.getByText("仕入原価総額")).toBeInTheDocument();
    expect(screen.getByText("¥2,500")).toBeInTheDocument();
    expect(screen.getByText("前回の棚卸し（2026-09-30 18:00:00）")).toBeInTheDocument();
    expect(screen.getByText("仕入原価総額 ¥2,000")).toBeInTheDocument();
  });

  it("T19 result page keeps pre-complete last-stocktake snapshot after lastCompleted invalidation (Codex contract audit P2)", async () => {
    const user = userEvent.setup();
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    // invalidate 前は前回棚卸し、invalidate 後は「今確定した棚卸し自身」が返ってくる状況を再現する
    mockGetLast.mockResolvedValueOnce(
      ok({ stocktake_id: 10, completed_at: "2026-09-30T18:00:00", total_cost: 2000 }),
    );
    mockGetLast.mockResolvedValue(
      ok({ stocktake_id: 77, completed_at: "2026-10-08T10:00:00", total_cost: 2500 }),
    );
    await renderPage();

    await user.click(await screen.findByRole("button", { name: "棚卸しを確定する" }));
    await chooseBaseDate(user);
    await user.click(screen.getByRole("button", { name: "確定する" }));

    expect(await screen.findByRole("heading", { name: "棚卸し結果" })).toBeInTheDocument();
    // 確定直前にスナップショットした前回棚卸し（2026-09-30）を表示し続け、
    // invalidate 後の再取得値（今確定した棚卸し自身、2026-10-08）には差し替わらない
    expect(screen.getByText("前回の棚卸し（2026-09-30 18:00:00）")).toBeInTheDocument();
    expect(screen.getByText("仕入原価総額 ¥2,000")).toBeInTheDocument();
    await waitFor(() => {
      expect(mockGetLast).toHaveBeenCalledTimes(2);
    });
    expect(screen.queryByText("前回の棚卸し（2026-10-08 10:00:00）")).not.toBeInTheDocument();
  });

  it("T12 result shows integrity fallback when integrity_result is null", async () => {
    const user = userEvent.setup();
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockComplete.mockResolvedValueOnce(
      ok({ total_cost: 2500, total_items: 2, integrity_result: null }),
    );
    await renderPage();

    await user.click(await screen.findByRole("button", { name: "棚卸しを確定する" }));
    await chooseBaseDate(user);
    await user.click(screen.getByRole("button", { name: "確定する" }));

    expect(await screen.findByText("整合性チェックは実行できませんでした")).toBeInTheDocument();
  });

  it("T13 stocktake error kinds recover with operator-facing messages", async () => {
    const user = userEvent.setup();
    mockGetActive.mockResolvedValueOnce(ok(null)).mockResolvedValueOnce(ok(activeStocktake()));
    mockStart.mockResolvedValueOnce(cmdError("stocktake_in_progress", "進行中の棚卸しがあります"));
    await renderPage();

    await user.click(await screen.findByRole("button", { name: "棚卸しを開始する" }));
    expect(await screen.findByText("棚卸し中（開始日: 2026-10-01 09:00:00）")).toBeInTheDocument();
    expect(mockGetActive).toHaveBeenCalledTimes(2);

    mockGetActive.mockResolvedValue(ok(null));
    mockSave.mockResolvedValueOnce(
      cmdError("stocktake_not_in_progress", "この棚卸しは既に完了しています"),
    );
    await user.type(screen.getByLabelText("商品を検索・スキャン"), "P-001");
    await user.click(screen.getByRole("button", { name: "対象を確認" }));
    await user.clear(await screen.findByLabelText("実際の数"));
    await user.type(screen.getByLabelText("実際の数"), "8");
    await user.click(screen.getByRole("button", { name: "数を保存" }));

    expect(await screen.findByText("この棚卸しは既に完了しています")).toBeInTheDocument();
    // stocktake_not_in_progress は状態 query を invalidate/再取得し、not_started 表示へ切り替わる（73 §73.9）
    await waitFor(() => {
      expect(screen.getByRole("button", { name: "棚卸しを開始する" })).toBeInTheDocument();
    });
  });

  it("T18 complete_stocktake stocktake_not_in_progress recovers with operator-facing message (73 §73.9 contract audit)", async () => {
    const user = userEvent.setup();
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockGetItems.mockResolvedValueOnce(
      listResponse({ progress: { total_items: 2, counted_items: 2, uncounted_items: 0 } }),
    );
    mockComplete.mockResolvedValueOnce(
      cmdError("stocktake_not_in_progress", "他端末での並行操作による完了済みメッセージ"),
    );
    await renderPage();

    await user.click(await screen.findByRole("button", { name: "棚卸しを確定する" }));
    mockGetActive.mockResolvedValue(ok(null));
    await chooseBaseDate(user);
    await user.click(await screen.findByRole("button", { name: "確定する" }));

    expect(await screen.findByText("この棚卸しは既に完了しています")).toBeInTheDocument();
    await waitFor(() => {
      expect(screen.getByRole("button", { name: "棚卸しを開始する" })).toBeInTheDocument();
    });
    expect(screen.queryByRole("alertdialog")).toBeNull();

    // 窓を閉じたこと自体を見る（棚卸しが無い間は窓ごと unmount するので、進行中に戻して開き直さずに確かめる）
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    await user.click(screen.getByRole("button", { name: "棚卸しを開始する" }));
    expect(await screen.findByRole("button", { name: "棚卸しを確定する" })).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("T21 product name search fallback resolves item when a single candidate matches (owner L3 finding)", async () => {
    const user = userEvent.setup();
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockFindItem
      .mockResolvedValueOnce(notFound())
      .mockResolvedValueOnce(notFound())
      .mockResolvedValueOnce(found(baseStocktakeItem()));
    mockSearchProducts.mockResolvedValueOnce(
      ok({
        items: [makeMockProductWithRelations({ product_code: "P-001", name: "新商品テスト" })],
        total_count: 1,
        page: 1,
        per_page: 10,
      }),
    );
    await renderPage();
    await screen.findByText("棚卸し中（開始日: 2026-10-01 09:00:00）");

    await user.type(screen.getByLabelText("商品を検索・スキャン"), "新商品テスト");
    await user.click(screen.getByRole("button", { name: "対象を確認" }));

    expect(mockFindItem).toHaveBeenNthCalledWith(1, 77, { kind: "number", number: "新商品テスト" });
    expect(mockFindItem).toHaveBeenNthCalledWith(2, 77, {
      kind: "product_code",
      product_code: "新商品テスト",
    });
    expect(mockFindItem).toHaveBeenNthCalledWith(3, 77, {
      kind: "product_code",
      product_code: "P-001",
    });
    await waitFor(() => {
      expect(screen.getByLabelText("実際の数")).toHaveFocus();
    });
  });

  it("T22 product name search fallback shows candidate list when multiple products match", async () => {
    const user = userEvent.setup();
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockFindItem
      .mockResolvedValueOnce(notFound())
      .mockResolvedValueOnce(notFound())
      .mockResolvedValueOnce(found(baseStocktakeItem()));
    mockSearchProducts.mockResolvedValueOnce(
      ok({
        items: [
          makeMockProductWithRelations({ product_code: "P-001", name: "赤い糸セット" }),
          makeMockProductWithRelations({ product_code: "P-002", name: "青い糸セット" }),
        ],
        total_count: 2,
        page: 1,
        per_page: 10,
      }),
    );
    await renderPage();
    await screen.findByText("棚卸し中（開始日: 2026-10-01 09:00:00）");

    await user.type(screen.getByLabelText("商品を検索・スキャン"), "糸セット");
    await user.click(screen.getByRole("button", { name: "対象を確認" }));

    expect(await screen.findByText("候補から商品を選んでください")).toBeInTheDocument();
    expect(screen.getByText("赤い糸セット")).toBeInTheDocument();
    expect(screen.getByText("青い糸セット")).toBeInTheDocument();

    const targetRow = screen.getByRole("row", { name: /赤い糸セット/ });
    await user.click(within(targetRow).getByRole("button", { name: "選択" }));

    expect(mockFindItem).toHaveBeenNthCalledWith(2, 77, {
      kind: "product_code",
      product_code: "糸セット",
    });
    expect(mockFindItem).toHaveBeenNthCalledWith(3, 77, {
      kind: "product_code",
      product_code: "P-001",
    });
    await waitFor(() => {
      expect(screen.getByLabelText("実際の数")).toHaveFocus();
    });
    expect(screen.queryByText("候補から商品を選んでください")).not.toBeInTheDocument();
  });

  it("T23 IME composition Enter does not trigger search/save (Codex review P2)", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    await renderPage();
    await screen.findByText("棚卸し中（開始日: 2026-10-01 09:00:00）");

    const codeInput = screen.getByLabelText("商品を検索・スキャン");
    fireEvent.change(codeInput, { target: { value: "しんしょうひん" } });
    fireEvent.keyDown(codeInput, { key: "Enter", isComposing: true });

    expect(mockFindItem).not.toHaveBeenCalled();

    fireEvent.change(codeInput, { target: { value: "P-001" } });
    fireEvent.keyDown(codeInput, { key: "Enter" });

    const quantityInput = await screen.findByLabelText("実際の数");
    fireEvent.change(quantityInput, { target: { value: "8" } });
    fireEvent.keyDown(quantityInput, { key: "Enter", isComposing: true });

    expect(mockSave).not.toHaveBeenCalled();
  });

  it("T14 complete pending shows spinner text and disables operations", async () => {
    const user = userEvent.setup();
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockComplete.mockImplementationOnce(() => new Promise(() => undefined));
    await renderPage();

    // 送信中は窓が開いたまま（窓の外は aria-hidden）なので、背景の「棚卸しを確定する」は送信の前に取っておく
    const trigger = await screen.findByRole("button", { name: "棚卸しを確定する" });
    await user.click(trigger);
    const dialog = screen.getByRole("alertdialog");
    await chooseBaseDate(user);
    await user.click(within(dialog).getByRole("button", { name: "確定する" }));

    expect(await within(dialog).findByText("確定しています")).toBeInTheDocument();
    expect(screen.getByLabelText("商品を検索・スキャン")).toBeDisabled();
    expect(trigger).toBeDisabled();
  });

  it("T15 update success invalidates list so auto-added item appears without dedicated notification", async () => {
    const user = userEvent.setup();
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    const { invalidateSpy } = await renderPage();
    await screen.findByText("棚卸し中（開始日: 2026-10-01 09:00:00）");

    await user.type(screen.getByLabelText("商品を検索・スキャン"), "P-001");
    await user.click(screen.getByRole("button", { name: "対象を確認" }));
    await user.clear(await screen.findByLabelText("実際の数"));
    await user.type(screen.getByLabelText("実際の数"), "8");
    await user.click(screen.getByRole("button", { name: "数を保存" }));

    await waitFor(() => {
      expectExactInvalidations(
        invalidateSpy.mock.calls,
        d052InvalidationOracle.stocktakeCountUpdate(),
      );
    });
    expect(screen.queryByText("新しい商品を追加しました")).not.toBeInTheDocument();
    expect(within(screen.getByRole("table")).getByText("青い糸")).toBeInTheDocument();
  });

  it("SC7 (UI-10-D13): counted list shows 廃番 badge with border-border only for discontinued items", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockGetItems.mockResolvedValue(
      listResponse({
        items: [
          stocktakeItem({
            id: 601,
            product_code: "D-101",
            name: "廃番の毛糸",
            is_discontinued: true,
          }),
          stocktakeItem({
            id: 602,
            product_code: "N-101",
            name: "通常の毛糸",
            is_discontinued: false,
          }),
        ],
      }),
    );
    await renderPage();

    const discontinuedRow = await screen.findByRole("row", { name: /廃番の毛糸/ });
    const badge = within(discontinuedRow).getByText("廃番");
    expect(badge).toHaveClass("border-border");
    expect(badge.querySelector("svg")).toBeNull();

    const normalRow = screen.getByRole("row", { name: /通常の毛糸/ });
    expect(within(normalRow).queryByText("廃番")).not.toBeInTheDocument();
  });

  it("SC9 (UI-10-D13): candidate row badge is also corrected to border-border (no border-border-strong left in file)", async () => {
    const user = userEvent.setup();
    const discontinued = makeMockProductWithRelations({
      product_code: "D-201",
      name: "廃番候補の糸",
      is_discontinued: true,
    });
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockFindItem.mockResolvedValueOnce(notFound()).mockResolvedValueOnce(notFound());
    mockSearchProducts.mockResolvedValueOnce(
      ok({
        items: [discontinued, makeMockProductWithRelations({ product_code: "P-202" })],
        total_count: 2,
        page: 1,
        per_page: 10,
      }),
    );
    await renderPage();
    await user.type(await screen.findByLabelText("商品を検索・スキャン"), "廃番{Enter}");

    const row = await screen.findByRole("row", { name: /廃番候補の糸/ });
    const badge = within(row).getByText("廃番");
    expect(badge).toHaveClass("border-border");
  });

  it("SC1: counting screen has exactly one primary-styled button while a selected item and a candidate table coexist", async () => {
    const user = userEvent.setup();
    const candidates = [
      makeMockProductWithRelations({ product_code: "P-101", name: "候補の糸A" }),
      makeMockProductWithRelations({ product_code: "P-102", name: "候補の糸B" }),
    ];
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockFindItem
      .mockResolvedValueOnce(notFound())
      .mockResolvedValueOnce(notFound())
      .mockResolvedValueOnce(found(stocktakeItem({ product_code: "P-101", name: "候補の糸A" })))
      .mockResolvedValueOnce(notFound())
      .mockResolvedValueOnce(notFound());
    mockSearchProducts
      .mockResolvedValueOnce(ok({ items: candidates, total_count: 2, page: 1, per_page: 10 }))
      .mockResolvedValueOnce(ok({ items: candidates, total_count: 2, page: 1, per_page: 10 }));
    await renderPage();

    const codeInput = await screen.findByLabelText("商品を検索・スキャン");
    await user.type(codeInput, "候補{Enter}");
    await screen.findByText("候補から商品を選んでください");
    expect(
      screen
        .getAllByRole("button")
        .filter((button) => button.className.includes("bg-primary text-primary-foreground")),
    ).toHaveLength(0);

    await user.click(within(screen.getByRole("row", { name: /候補の糸A/ })).getByRole("button"));
    expect(await screen.findByText("候補の糸A")).toBeInTheDocument();
    await user.clear(codeInput);
    await user.type(codeInput, "別候補{Enter}");
    await screen.findByText("候補から商品を選んでください");

    const primaryButtons = screen
      .getAllByRole("button")
      .filter((button) => button.className.includes("bg-primary text-primary-foreground"));
    expect(primaryButtons).toHaveLength(1);
    expect(primaryButtons[0]).toHaveAccessibleName("数を保存");
  });

  it("SC2: switching target via candidate selection clears previous FieldError", async () => {
    const user = userEvent.setup();
    const nextCandidates = [
      makeMockProductWithRelations({ product_code: "P-201", name: "切替先商品A" }),
      makeMockProductWithRelations({ product_code: "P-202", name: "切替先商品B" }),
    ];
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockFindItem
      .mockResolvedValueOnce(found(baseStocktakeItem()))
      .mockResolvedValueOnce(found(stocktakeItem({ product_code: "P-201", name: "切替先商品A" })));
    mockSearchProducts.mockResolvedValueOnce(
      ok({ items: nextCandidates, total_count: 2, page: 1, per_page: 10 }),
    );
    await renderPage();

    const codeInput = await screen.findByLabelText("商品を検索・スキャン");
    await user.type(codeInput, "P-001{Enter}");
    const quantityInput = await screen.findByLabelText("実際の数");
    await user.clear(quantityInput);
    await user.type(quantityInput, "-1{Enter}");
    expect(await screen.findByText("0以上の数値を入力してください")).toBeInTheDocument();

    await user.clear(codeInput);
    await user.type(codeInput, "切替先");
    await user.click(
      within(await screen.findByRole("listbox")).getByRole("option", { name: /切替先商品A/ }),
    );

    expect(await screen.findByText("切替先商品A")).toBeInTheDocument();
    expect(screen.queryByText("0以上の数値を入力してください")).not.toBeInTheDocument();
  });

  it("SC3: FieldError slot renders at fixed height with and without an error", async () => {
    const user = userEvent.setup();
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    await renderPage();
    await user.type(await screen.findByLabelText("商品を検索・スキャン"), "P-001{Enter}");

    const quantityInput = await screen.findByLabelText("実際の数");
    const slot = quantityInput.parentElement?.querySelector(".min-h-5");
    expect(slot).toBeInTheDocument();
    expect(slot).toHaveAttribute("aria-live", "polite");

    await user.clear(quantityInput);
    await user.type(quantityInput, "-1{Enter}");
    expect(await screen.findByRole("alert")).toHaveTextContent("0以上の数値を入力してください");
    expect(quantityInput.parentElement?.querySelector(".min-h-5")).toBe(slot);
  });

  it("SC3b: save button top edge stays aligned with the quantity input's top edge regardless of FieldError", async () => {
    const user = userEvent.setup();
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    await renderPage();
    await user.type(await screen.findByLabelText("商品を検索・スキャン"), "P-001{Enter}");

    const saveButton = await screen.findByRole("button", { name: "数を保存" });
    const buttonColumn = saveButton.closest(".flex");
    // 案(a) 採用: button column に min-h-5 相当の予約 slot（Label 高さ分の spacer を含む）を持たせ、
    // items-end ではなく items-start へ切り替えて入力欄の上端と揃える。
    expect(buttonColumn).toHaveClass("items-start");
    expect(buttonColumn?.querySelector(".min-h-5")).toBeInTheDocument();
    // mutation X3b-iii 是正: spacer 撤去（items-start と min-h-5 slot だけ残す）を kill するため、
    // ボタン直前に invisible + aria-hidden の spacer が実在することも独立に assert する。
    const spacer = buttonColumn?.firstElementChild;
    expect(spacer).toHaveAttribute("aria-hidden", "true");
    expect(spacer).toHaveClass("invisible");
    expect(spacer?.nextElementSibling).toBe(saveButton);

    // FieldError の出入りでこの構造が崩れないことも確認する。
    const quantityInput = await screen.findByLabelText("実際の数");
    await user.clear(quantityInput);
    await user.type(quantityInput, "-1{Enter}");
    expect(await screen.findByRole("alert")).toBeInTheDocument();
    const saveButtonAfterError = await screen.findByRole("button", { name: "数を保存" });
    const buttonColumnAfterError = saveButtonAfterError.closest(".flex");
    expect(buttonColumnAfterError).toHaveClass("items-start");
    expect(buttonColumnAfterError?.querySelector(".min-h-5")).toBeInTheDocument();
    const spacerAfterError = buttonColumnAfterError?.firstElementChild;
    expect(spacerAfterError).toHaveAttribute("aria-hidden", "true");
    expect(spacerAfterError).toHaveClass("invisible");
    expect(spacerAfterError?.nextElementSibling).toBe(saveButtonAfterError);
  });

  it("SC4: target-not-found message renders as status info, not an alert", async () => {
    const user = userEvent.setup();
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockFindItem.mockResolvedValueOnce(notFound()).mockResolvedValueOnce(notFound());
    await renderPage();
    await user.type(await screen.findByLabelText("商品を検索・スキャン"), "NOPE{Enter}");

    const status = await screen.findByRole("status");
    expect(status).toHaveTextContent("この商品は棚卸しの対象にありません");
    expect(status).toHaveClass("text-muted-foreground");
    expect(status).not.toHaveClass("text-destructive");
    expect(status.querySelector('svg[aria-hidden="true"]')).toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("SC5: uncounted badge tone switches between warning and success", () => {
    const { rerender } = render(
      <StocktakeProgressHeader
        startedAt="2026-10-01T09:00:00"
        progress={{ total_items: 1, counted_items: 0, uncounted_items: 1 }}
      />,
    );
    const warningBadge = screen.getByText("未入力 1").closest('[data-slot="badge"]');
    expect(warningBadge).toHaveAttribute("data-tone", "warning");
    expect(warningBadge).toHaveClass(
      "border-warning-border",
      "bg-warning-soft",
      "text-warning-strong",
    );
    expect(warningBadge?.querySelector('svg[aria-hidden="true"]')).toBeInTheDocument();

    rerender(
      <StocktakeProgressHeader
        startedAt="2026-10-01T09:00:00"
        progress={{ total_items: 1, counted_items: 1, uncounted_items: 0 }}
      />,
    );
    const successBadge = screen.getByText("未入力 0").closest('[data-slot="badge"]');
    // SC7 / DSR-22: 完了をsoft toneとiconで伝え、旧直塗りは残さない。
    expect(successBadge).toHaveAttribute("data-variant", "outline");
    expect(successBadge).toHaveAttribute("data-tone", "success");
    expect(successBadge).toHaveClass(
      "border-success-border",
      "bg-success-soft",
      "text-success-strong",
    );
    expect(successBadge).not.toHaveClass("bg-success");
    expect(successBadge).not.toHaveClass("text-primary-foreground");
    expect(successBadge?.querySelector('svg[aria-hidden="true"]')).toBeInTheDocument();
  });

  it("SC6: product-name search fallback query includes discontinued products and marks them", async () => {
    const user = userEvent.setup();
    const discontinued = makeMockProductWithRelations({
      product_code: "D-001",
      name: "廃番の糸",
      is_discontinued: true,
    });
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockFindItem.mockResolvedValueOnce(notFound()).mockResolvedValueOnce(notFound());
    mockSearchProducts.mockResolvedValueOnce(
      ok({
        items: [discontinued, makeMockProductWithRelations({ product_code: "P-002" })],
        total_count: 2,
        page: 1,
        per_page: 10,
      }),
    );
    await renderPage();
    await user.type(await screen.findByLabelText("商品を検索・スキャン"), "廃番{Enter}");

    expect(mockSearchProducts).toHaveBeenCalledWith({
      department_id: null,
      is_discontinued: null,
      sort_key: "ProductCode",
      sort_order: "Asc",
      page: 1,
      per_page: 10,
      keyword: "廃番",
    });
    const row = await screen.findByRole("row", { name: /廃番の糸/ });
    expect(within(row).getByText("廃番")).toBeInTheDocument();
  });

  it("SC8a: default per_page in the initial items query is 50", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    await renderPage();
    await waitFor(() => {
      expect(mockGetItems).toHaveBeenCalledWith(77, null, null, 1, 50);
    });
  });

  it("SC8b: changing per_page resets page to 1", async () => {
    const user = userEvent.setup();
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    await renderPage({ page: 3 });
    await user.click(await screen.findByRole("combobox", { name: "表示件数" }));
    await user.click(screen.getByRole("option", { name: "100 件" }));

    await waitFor(() => {
      expect(mockGetItems).toHaveBeenLastCalledWith(77, null, null, 1, 100);
    });
  });

  it("SC8c': list pagination uses the canonical ProductPagination component", async () => {
    const user = userEvent.setup();
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    // AC7（round 1/3 是正）: Pagination は totalPages<=1 で null を返す（S2）ため、
    // ボタンの存在を確認するには total_count を per_page 超へ上げて totalPages>1 にする。
    mockGetItems.mockResolvedValue(listResponse({ total_count: 250 }));
    await renderPage();

    expect(await screen.findByRole("button", { name: "前のページ" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "次のページ" })).toBeInTheDocument();
    await user.click(screen.getByRole("combobox", { name: "表示件数" }));
    expect(screen.getByRole("option", { name: "50 件" })).toBeInTheDocument();
    expect(screen.getByRole("option", { name: "100 件" })).toBeInTheDocument();
    expect(screen.getByRole("option", { name: "200 件" })).toBeInTheDocument();
  });

  it("SC10 (S4a rewrite): filter row lists department filter, then uncounted-only checkbox, then per-page select in that DOM order", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    await renderPage();

    const departmentTrigger = await screen.findByRole("combobox", { name: "部門" });
    const perPageTrigger = screen.getByRole("combobox", { name: "表示件数" });
    const uncountedCheckbox = screen.getByRole("checkbox", { name: "未入力のみ表示" });
    // SPEC-FILTER-LABEL-RT-1 D-RT7 GA3: Checkbox は入力と同じ高さの箱の中で縦中央に置く。
    expect(screen.getByLabelText("未入力のみ表示")).toBe(uncountedCheckbox);
    const checkboxLabel = uncountedCheckbox.closest("label");
    expect(checkboxLabel).toHaveClass("h-9", "items-center", "self-end");
    expect(checkboxLabel).toHaveAttribute("for", uncountedCheckbox.id);

    // S4a（round 1 是正）: 部門 → 未入力のみ表示 → 表示件数 の順で DOM 上に並ぶことを
    // compareDocumentPosition で assert する（表示件数 Select を枠内の最後尾へ移動）。
    expect(
      departmentTrigger.compareDocumentPosition(uncountedCheckbox) &
        Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    expect(
      uncountedCheckbox.compareDocumentPosition(perPageTrigger) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    // Codex review 5129977808 P2 是正: 文書順だけでは表示件数ブロックが filter-row の
    // 外へ出ても検出できない。filter-row root への containment + lastElementChild を
    // 追加で assert する。
    const filterRow = perPageTrigger.closest(".flex.flex-wrap.items-end.gap-3");
    expect(filterRow).not.toBeNull();
    expect(filterRow).toContainElement(perPageTrigger);
    expect(filterRow?.lastElementChild).toContainElement(perPageTrigger);
  });

  it("SC4a: filter row root has rounded-lg border bg-card p-4 (old borderless frame removed)", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockGetItems.mockResolvedValue(listResponse());
    const { container } = await renderPage();
    await screen.findByRole("combobox", { name: "部門" });
    expect(container.querySelector(".rounded-lg.border.bg-card.p-4")).not.toBeNull();
    // 旧 frame（枠なし、`flex flex-wrap items-center gap-4` のみ）が残っていないこと。
    const oldFrame = Array.from(container.querySelectorAll("div")).find(
      (el) => el.className === "flex flex-wrap items-center gap-4",
    );
    expect(oldFrame).toBeUndefined();
  });

  it("SC3a: renders the top PaginationSummary above the results table when totalCount > 0", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockGetItems.mockResolvedValue(listResponse({ total_count: 2, per_page: 200 }));
    await renderPage();
    expect(
      await screen.findByText("全 2 件のうち 1〜2 件を表示（1 / 1 ページ）"),
    ).toBeInTheDocument();
  });

  it("SC6: the fieldset wrapping the bottom Pagination is absent when totalPages<=1", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockGetItems.mockResolvedValue(listResponse({ total_count: 2, per_page: 200 }));
    const { container } = await renderPage();
    await screen.findByText("全 2 件のうち 1〜2 件を表示（1 / 1 ページ）");
    // 「カウント入力」の fieldset（disabled 制御、常設）以外に一覧側の fieldset が
    // 残っていないこと（単一ページで空 <fieldset> を残さない、S5）。
    expect(container.querySelectorAll("fieldset")).toHaveLength(1);
    expect(screen.queryByRole("button", { name: "前のページ" })).not.toBeInTheDocument();
  });

  it("SC11 (Codex review 5129977808 P1 是正): saving the last uncounted item on the last page keeps the previous-page recovery control", async () => {
    const user = userEvent.setup();
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    // 未入力のみ表示・51 件・50 件表示の 2 ページ目（残り 1 件）を初期表示。
    mockGetItems.mockResolvedValueOnce(
      listResponse({
        items: [stocktakeItem({ id: 999, product_code: "P-051", name: "最後の糸" })],
        progress: { total_items: 51, counted_items: 0, uncounted_items: 51 },
        total_count: 51,
        page: 2,
        per_page: 50,
      }),
    );
    // 保存 → invalidate 後の再取得: 未入力が 50 件に減り、2 ページ目は空になる
    // （totalPages は 1 に縮むが page は 2 のまま残る）。
    mockGetItems.mockResolvedValueOnce(
      listResponse({
        items: [],
        progress: { total_items: 51, counted_items: 1, uncounted_items: 50 },
        total_count: 50,
        page: 2,
        per_page: 50,
      }),
    );
    mockFindItem.mockResolvedValueOnce(
      found(stocktakeItem({ id: 999, product_code: "P-051", name: "最後の糸" })),
    );
    await renderPage({ page: 2, counted_only: false });
    await screen.findByText("棚卸し中（開始日: 2026-10-01 09:00:00）");

    await user.type(screen.getByLabelText("商品を検索・スキャン"), "P-051");
    await user.click(screen.getByRole("button", { name: "対象を確認" }));
    await user.clear(await screen.findByLabelText("実際の数"));
    await user.type(screen.getByLabelText("実際の数"), "10");
    await user.click(screen.getByRole("button", { name: "数を保存" }));

    await waitFor(() => {
      expect(mockGetItems).toHaveBeenLastCalledWith(77, null, false, 2, 50);
    });
    expect(await screen.findByRole("button", { name: "前のページ" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "前のページ" })).toBeEnabled();
  });

  it("SC4a: filter row root has rounded-lg border bg-card p-4 (old borderless frame removed)", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockGetItems.mockResolvedValue(listResponse());
    const { container } = await renderPage();
    await screen.findByRole("combobox", { name: "部門" });
    expect(container.querySelector(".rounded-lg.border.bg-card.p-4")).not.toBeNull();
    // 旧 frame（枠なし、`flex flex-wrap items-center gap-4` のみ）が残っていないこと。
    const oldFrame = Array.from(container.querySelectorAll("div")).find(
      (el) => el.className === "flex flex-wrap items-center gap-4",
    );
    expect(oldFrame).toBeUndefined();
  });

  it("SC3a: renders the top PaginationSummary above the results table when totalCount > 0", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockGetItems.mockResolvedValue(listResponse({ total_count: 2, per_page: 200 }));
    await renderPage();
    expect(
      await screen.findByText("全 2 件のうち 1〜2 件を表示（1 / 1 ページ）"),
    ).toBeInTheDocument();
  });

  it("SC6: the fieldset wrapping the bottom Pagination is absent when totalPages<=1", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockGetItems.mockResolvedValue(listResponse({ total_count: 2, per_page: 200 }));
    const { container } = await renderPage();
    await screen.findByText("全 2 件のうち 1〜2 件を表示（1 / 1 ページ）");
    // 「カウント入力」の fieldset（disabled 制御、常設）以外に一覧側の fieldset が
    // 残っていないこと（単一ページで空 <fieldset> を残さない、S5）。
    expect(container.querySelectorAll("fieldset")).toHaveLength(1);
    expect(screen.queryByRole("button", { name: "前のページ" })).not.toBeInTheDocument();
  });
});

describe("StocktakePage SPEC-UIBB-1/2（filter-empty reset action、73 §73.6）", () => {
  function emptyListResponse() {
    return listResponse({
      items: [],
      progress: { total_items: 0, counted_items: 0, uncounted_items: 0 },
      total_count: 0,
    });
  }

  it("SPEC-UIBB-1 絞り込み該当なしで解除ボタンを表示する", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockGetItems.mockResolvedValue(emptyListResponse());
    await renderPage({ dept: 1 });
    expect(await screen.findByRole("button", { name: "絞り込みを解除" })).toBeInTheDocument();
  });

  it("SPEC-UIBB-1 既定条件の0件では解除ボタンを出さない", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockGetItems.mockResolvedValue(emptyListResponse());
    await renderPage({});
    expect(await screen.findByText("この条件に一致する商品がありません")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "絞り込みを解除" })).not.toBeInTheDocument();
  });

  it("SPEC-UIBB-2 解除で部門フィルタ・未入力のみ・pageが既定値に戻る", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockGetItems.mockResolvedValue(emptyListResponse());
    const { onSearchChange } = await renderPage({ dept: 1, counted_only: false, page: 3 });

    const resetButton = await screen.findByRole("button", { name: "絞り込みを解除" });
    await userEvent.setup().click(resetButton);

    const mockedOnSearchChange = vi.mocked(onSearchChange);
    const updater =
      mockedOnSearchChange.mock.calls[mockedOnSearchChange.mock.calls.length - 1]?.[0];
    const result = updater({ dept: 1, counted_only: false, page: 3 });
    expect(result.dept).toBeUndefined();
    expect(result.counted_only).toBeUndefined();
    expect(result.page).toBeUndefined();
  });
});

describe("StocktakePage perPage scroll（UI-10）", () => {
  it("SC9a: 表示件数変更で画面を先頭へ戻す", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    await renderPage({ page: 3 });

    const user = userEvent.setup();
    await user.click(await screen.findByRole("combobox", { name: "表示件数" }));
    await user.click(screen.getByRole("option", { name: "100 件" }));

    expect(mockScrollPageToTop).toHaveBeenCalledTimes(1);
  });
});

it.each([
  [2, "+2", "text-success-strong"],
  [-3, "-3", "text-destructive-strong"],
  [0, "0", "text-muted-foreground"],
  [null, "—", null],
] as const)(
  "SC9 / REQ-205: difference %s retains sign and tone; uncounted stays neutral",
  async (difference, label, color) => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockGetItems.mockResolvedValue(
      listResponse({
        items: [
          stocktakeItem({
            name: "SC9商品",
            current_stock: 10,
            actual_count: difference === null ? null : 10 - difference,
            counted_at: difference === null ? null : "2026-10-01T09:05:00",
            difference,
          }),
        ],
        progress: {
          total_items: 1,
          counted_items: difference === null ? 0 : 1,
          uncounted_items: difference === null ? 1 : 0,
        },
        total_count: 1,
      }),
    );
    if (difference === null) {
      // SC9 / S3: 未入力は確定結果へ進めず、「—」と無着色を維持する。
      await renderPage();
      const row = (await screen.findByText("SC9商品")).closest("tr");
      if (!row) throw new Error("uncounted row missing");
      const cell = within(row).getAllByRole("cell")[5];
      expect(cell).toHaveTextContent(/^—$/);
      expect(cell).toHaveClass("text-right");
      expect(cell).not.toHaveClass("text-muted-foreground");
      expect(cell).not.toHaveClass("text-success-strong");
      expect(cell).not.toHaveClass("text-destructive-strong");
      return;
    }
    await renderPage();
    const activeRow = (await screen.findByText("SC9商品")).closest("tr");
    if (!activeRow) throw new Error("active row missing");
    expect(within(activeRow).getByText(label).closest("td")).toHaveClass(color);
  },
);

it.each([0, 1])(
  "SPEC-FILTER-LABEL-RT-1 D-RT6: 進捗は見出し行・説明行・barの順（未入力=%s）",
  (uncounted) => {
    render(
      <StocktakeProgressHeader
        startedAt="2026-10-01T09:00:00"
        progress={{ total_items: 2, counted_items: 2 - uncounted, uncounted_items: uncounted }}
      />,
    );
    const heading = screen.getByRole("heading", { level: 2 });
    const row = heading.parentElement;
    const description = screen.getByText(`入力済み ${String(2 - uncounted)} / 全 2`);
    expect(heading).toHaveClass("min-w-0", "flex-1");
    expect(row).toHaveClass("flex", "flex-wrap", "items-start", "justify-between", "gap-3");
    expect(description.tagName).toBe("P");
    expect(row?.nextElementSibling).toBe(description);
    expect(row?.parentElement).toHaveClass("space-y-1");
    expect(screen.getByText(`未入力 ${String(uncounted)}`)).toHaveClass("shrink-0");
    expect(
      screen
        .getByText(`未入力 ${String(uncounted)}`)
        .querySelector(uncounted ? "svg.lucide-triangle-alert" : "svg.lucide-circle-check"),
    ).toBeInTheDocument();
    const progress = screen.getByRole("progressbar", { name: "棚卸し進捗" });
    expect(progress.parentElement).toHaveClass("space-y-2");
    expect(progress.previousElementSibling).toBe(row?.parentElement);
  },
);

// ---- D-118 b1 の計数・要再確認・完了（73 の D-118 の節。Matrix の U1〜U9・U15・U16） ----

function recheckTarget(overrides: Partial<CountRecoveryTarget> = {}): CountRecoveryTarget {
  return {
    product_code: "P-003",
    product_name: "黄色い糸",
    stock_unit: "pcs",
    stock: 3,
    stock_range_low: 3,
    stock_range_high: 6,
    stocktake_item_id: 503,
    stocktake_id: 77,
    action: "active_count",
    block_reason: null,
    recount_reasons: ["undetermined_settlement"],
    ...overrides,
  };
}

function placement(overrides: Partial<Awaited<ReturnType<typeof placementData>>> = {}) {
  return ok({ ...placementData(), ...overrides });
}

function placementData() {
  return {
    later_count_exists: false,
    product_name: "黄色い糸",
    stock_unit: "pcs" as const,
    stock: 3,
    stock_range_low: 3 as number | null,
    stock_range_high: 6 as number | null,
    recount_reasons: ["undetermined_settlement"] as CountRecoveryTarget["recount_reasons"],
    count_value: 4 as number | null,
    count_kind: "default" as "default" | "fresh" | null,
    count_business_date: "2026-10-01" as string | null,
  };
}

async function selectItemByCode(code = "P-001") {
  const user = userEvent.setup();
  await user.type(await screen.findByLabelText("商品を検索・スキャン"), `${code}{Enter}`);
  await screen.findByLabelText(/^実際の数/);
  return user;
}

function renderWithReturn(search: StocktakeSearch, onReturnTo = vi.fn()) {
  const onSearchChange = vi.fn();
  const utils = renderWithClient(
    <StocktakePage search={search} onSearchChange={onSearchChange} onReturnTo={onReturnTo} />,
    { onSearchChange },
  );
  return { ...utils, onReturnTo };
}

describe("StocktakePage D-118 b1（73）", () => {
  it("U1 default count saves with today's date and returns focus", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    await renderPage();
    const user = await selectItemByCode();

    expect(screen.getByText(`保存の日付: ${TODAY}（今日）`)).toBeInTheDocument();
    expect(screen.getByLabelText(/^実際の数/)).toHaveValue("");
    await user.type(screen.getByLabelText(/^実際の数/), "8{Enter}");

    await waitFor(() => {
      expect(mockSave).toHaveBeenCalledWith(defaultCount(8));
    });
    expect(await screen.findByText(`赤い糸 を 8 個（${TODAY}）で保存しました`)).toBeInTheDocument();
    await waitFor(() => {
      expect(screen.getByLabelText("商品を検索・スキャン")).toHaveFocus();
    });
  });

  it("U1 save result with recheck reasons tells the operator in text", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockSave.mockResolvedValueOnce(
      saveResult({
        stock_range_low: 7,
        stock_range_high: 8,
        recount_reasons: ["same_date_movement"],
      }),
    );
    await renderPage();
    const user = await selectItemByCode();
    await user.type(screen.getByLabelText(/^実際の数/), "8{Enter}");
    expect(
      await screen.findByText(
        `赤い糸 を 8 個（${TODAY}）で保存しました。要再確認: 数えた日に売り買い（入出庫）がありました`,
      ),
    ).toBeInTheDocument();
  });

  it("U1 pending count save locks switching the product until the response (73, Final Review F1)", async () => {
    let resolveSave: (value: ReturnType<typeof saveResult>) => void = () => undefined;
    mockSave.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          resolveSave = resolve;
        }),
    );
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    await renderPage();
    const user = await selectItemByCode();

    await user.type(screen.getByLabelText(/^実際の数/), "8{Enter}");
    await waitFor(() => {
      expect(mockSave).toHaveBeenCalledWith(defaultCount(8));
    });
    expect(screen.getByLabelText("商品を検索・スキャン")).toBeDisabled();
    expect(screen.getByRole("button", { name: "対象を確認" })).toBeDisabled();

    resolveSave(saveResult());
    expect(await screen.findByText(`赤い糸 を 8 個（${TODAY}）で保存しました`)).toBeInTheDocument();
    expect(screen.getByLabelText("商品を検索・スキャン")).toBeEnabled();
  });

  it("U1 late save response for product A keeps product B's field (73, Final Review F1)", async () => {
    let resolveSave: (value: ReturnType<typeof saveResult>) => void = () => undefined;
    let resolveFind: (value: ReturnType<typeof found>) => void = () => undefined;
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    await renderPage();
    const user = await selectItemByCode();
    await user.type(screen.getByLabelText(/^実際の数/), "8");

    // B の検索の応答を保留したまま A の数を保存し、A の保存の応答も保留する
    mockFindItem.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          resolveFind = resolve;
        }),
    );
    mockSave.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          resolveSave = resolve;
        }),
    );
    await user.clear(screen.getByLabelText("商品を検索・スキャン"));
    await user.type(screen.getByLabelText("商品を検索・スキャン"), "P-003{Enter}");
    await user.click(screen.getByRole("button", { name: "数を保存" }));
    await waitFor(() => {
      expect(mockSave).toHaveBeenCalledWith(defaultCount(8));
    });
    resolveFind(found(stocktakeItem({ id: 503, product_code: "P-003", name: "緑の糸" })));
    await screen.findByText("緑の糸");

    resolveSave(saveResult());
    expect(await screen.findByText(`赤い糸 を 8 個（${TODAY}）で保存しました`)).toBeInTheDocument();
    // A の応答は B の欄を消さない
    await user.type(await screen.findByLabelText(/^実際の数/), "7{Enter}");
    await waitFor(() => {
      expect(mockSave).toHaveBeenLastCalledWith({
        ...defaultCount(7, 503),
        product_code: "P-003",
      });
    });
  });

  it("U9 late count_now save for product A keeps product B's field after the route changes (73, Final Review G1)", async () => {
    let resolveSave: (value: ReturnType<typeof saveResult>) => void = () => undefined;
    mockGetActive.mockResolvedValue(ok(null));
    mockPreviewPlacement.mockImplementation((productCode) =>
      Promise.resolve(
        placement({
          product_name: productCode === "P-005" ? "連動なしの糸" : "緑の糸",
          count_value: null,
          count_kind: null,
          count_business_date: null,
        }),
      ),
    );
    mockSave.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          resolveSave = resolve;
        }),
    );
    const { onReturnTo, onSearchChange, queryClient, rerender } = renderWithReturn({
      product: "P-005",
      returnTo: "/products/P-005/edit",
    });
    const user = userEvent.setup();
    await screen.findByText("連動なしの糸");
    await user.type(screen.getByLabelText(/^実際の数/), "9");
    await user.click(screen.getByRole("button", { name: "今の数を保存" }));
    await waitFor(() => {
      expect(mockSave).toHaveBeenCalledTimes(1);
    });

    // A の保存の応答の保留中に route の product が B に変わる
    rerender(
      <QueryClientProvider client={queryClient}>
        <StocktakePage
          search={{ product: "P-006" }}
          onSearchChange={onSearchChange}
          onReturnTo={onReturnTo}
        />
      </QueryClientProvider>,
    );
    await screen.findByText("緑の糸");
    resolveSave(saveResult());

    // A の遅い成功は B の欄を閉じず、A の編集画面へも戻らない
    await waitFor(() => {
      expect(screen.getByRole("button", { name: "今の数を保存" })).toBeEnabled();
    });
    expect(screen.getByText("緑の糸")).toBeInTheDocument();
    expect(onReturnTo).not.toHaveBeenCalled();
    await user.type(screen.getByLabelText(/^実際の数/), "7");
    await user.click(screen.getByRole("button", { name: "今の数を保存" }));
    await waitFor(() => {
      expect(mockSave).toHaveBeenLastCalledWith({
        product_code: "P-006",
        count_value: 7,
        fresh: true,
        business_date: TODAY,
        stocktake_item_id: null,
      });
    });
  });

  it("U9 count_now save for product A closes A's field after the route's product B fails to load (73, Final Review N1)", async () => {
    let resolveSave: (value: ReturnType<typeof saveResult>) => void = () => undefined;
    mockGetActive.mockResolvedValue(ok(null));
    mockPreviewPlacement.mockImplementation((productCode) =>
      Promise.resolve(
        productCode === "P-005"
          ? placement({
              product_name: "連動なしの糸",
              count_value: null,
              count_kind: null,
              count_business_date: null,
            })
          : cmdError("not_found", "商品が見つかりません"),
      ),
    );
    mockSave.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          resolveSave = resolve;
        }),
    );
    const { onReturnTo, onSearchChange, queryClient, rerender } = renderWithReturn({
      product: "P-005",
      returnTo: "/products/P-005/edit",
    });
    const user = userEvent.setup();
    await screen.findByText("連動なしの糸");
    await user.type(screen.getByLabelText(/^実際の数/), "9");
    await user.click(screen.getByRole("button", { name: "今の数を保存" }));
    await waitFor(() => {
      expect(mockSave).toHaveBeenCalledTimes(1);
    });

    // A の保存の応答の保留中に route の product が B に変わり、B の読込みが失敗する
    rerender(
      <QueryClientProvider client={queryClient}>
        <StocktakePage
          search={{ product: "P-006" }}
          onSearchChange={onSearchChange}
          onReturnTo={onReturnTo}
        />
      </QueryClientProvider>,
    );
    expect(await screen.findByText("商品が見つかりません")).toBeInTheDocument();
    expect(screen.getByText("連動なしの糸")).toBeInTheDocument();
    resolveSave(saveResult());

    // 欄は A のままなので、A の保存の成功で欄が閉じ、A の編集画面へ戻る
    await waitFor(() => {
      expect(onReturnTo).toHaveBeenCalledWith("/products/P-005/edit");
    });
    expect(screen.queryByText("連動なしの糸")).not.toBeInTheDocument();
  });

  it("U9 count_now save for product A closes A's field after a recount of C supersedes route B and fails to load (73, Final Review N1c)", async () => {
    mockGetActive.mockResolvedValue(ok(null));
    mockListRecheck.mockResolvedValue(
      ok([
        recheckTarget({
          product_code: "P-007",
          product_name: "生成りの紐",
          stocktake_item_id: null,
          action: "count_now",
        }),
      ]),
    );
    mockPreviewPlacement.mockImplementation((productCode) =>
      productCode === "P-005"
        ? Promise.resolve(
            placement({
              product_name: "連動なしの糸",
              count_value: null,
              count_kind: null,
              count_business_date: null,
            }),
          )
        : productCode === "P-006"
          ? new Promise(() => undefined)
          : Promise.resolve(cmdError("not_found", "商品が見つかりません")),
    );
    const { onSearchChange, queryClient, rerender } = renderWithReturn({
      product: "P-005",
      returnTo: "/products/P-005/edit",
    });
    const user = userEvent.setup();
    await screen.findByText("連動なしの糸");

    // route の product が B に変わり、B の読込みの決着の前に「入れ直す」C を押す。C の読込みは失敗する
    rerender(
      <QueryClientProvider client={queryClient}>
        <StocktakePage search={{ product: "P-006" }} onSearchChange={onSearchChange} />
      </QueryClientProvider>,
    );
    await waitFor(() => {
      expect(mockPreviewPlacement).toHaveBeenCalledWith("P-006", expect.anything());
    });
    const list = await screen.findByRole("region", { name: "数え直しが必要な商品" });
    await user.click(
      within(within(list).getByRole("row", { name: /生成りの紐/ })).getByRole("button", {
        name: "入れ直す",
      }),
    );
    expect(await screen.findByText("商品が見つかりません")).toBeInTheDocument();
    expect(screen.getByText("連動なしの糸")).toBeInTheDocument();

    // 欄は A のままなので、A の保存の成功で欄が閉じる
    await user.type(screen.getByLabelText(/^実際の数/), "9");
    await user.click(screen.getByRole("button", { name: "今の数を保存" }));
    await waitFor(() => {
      expect(mockSave).toHaveBeenCalledTimes(1);
    });
    await waitFor(() => {
      expect(screen.queryByText("連動なしの糸")).not.toBeInTheDocument();
    });
  });

  // A の保存の応答の保留中に route を B へ変え、B の読込みを保留したまま A の保存を成功させる
  async function saveAThenSettleB(settleB: "fail" | "succeed") {
    let resolveSave: (value: ReturnType<typeof saveResult>) => void = () => undefined;
    let settlePreviewB: () => void = () => undefined;
    mockGetActive.mockResolvedValue(ok(null));
    mockPreviewPlacement.mockImplementation((productCode) =>
      productCode === "P-005"
        ? Promise.resolve(
            placement({
              product_name: "連動なしの糸",
              count_value: null,
              count_kind: null,
              count_business_date: null,
            }),
          )
        : new Promise((resolve) => {
            settlePreviewB = () => {
              resolve(
                settleB === "fail"
                  ? cmdError("not_found", "商品が見つかりません")
                  : placement({
                      product_name: "緑の糸",
                      count_value: null,
                      count_kind: null,
                      count_business_date: null,
                    }),
              );
            };
          }),
    );
    mockSave.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          resolveSave = resolve;
        }),
    );
    const { onReturnTo, onSearchChange, queryClient, rerender } = renderWithReturn({
      product: "P-005",
      returnTo: "/products/P-005/edit",
    });
    const user = userEvent.setup();
    await screen.findByText("連動なしの糸");
    await user.type(screen.getByLabelText(/^実際の数/), "9");
    await user.click(screen.getByRole("button", { name: "今の数を保存" }));
    await waitFor(() => {
      expect(mockSave).toHaveBeenCalledTimes(1);
    });
    rerender(
      <QueryClientProvider client={queryClient}>
        <StocktakePage
          search={{ product: "P-006" }}
          onSearchChange={onSearchChange}
          onReturnTo={onReturnTo}
        />
      </QueryClientProvider>,
    );
    await waitFor(() => {
      expect(mockPreviewPlacement).toHaveBeenCalledWith("P-006", expect.anything());
    });
    resolveSave(saveResult());
    await waitFor(() => {
      expect(screen.getByRole("button", { name: "今の数を保存" })).toBeEnabled();
    });
    await waitFor(() => {
      expect(queryClient.isFetching()).toBe(0);
    });
    // B の読込みの決着の前は欄が A のまま残る
    expect(screen.getByText("連動なしの糸")).toBeInTheDocument();
    expect(onReturnTo).not.toHaveBeenCalled();
    settlePreviewB();
    return { onReturnTo, user };
  }

  it("U9 count_now save for product A closes A's field when it succeeds before the route's product B fails to load (73, Final Review N1b)", async () => {
    const { onReturnTo } = await saveAThenSettleB("fail");

    // B の読込みが失敗して欄が A のまま決まった時点で、A の保存の成功の後始末をする
    expect(await screen.findByText("商品が見つかりません")).toBeInTheDocument();
    await waitFor(() => {
      expect(onReturnTo).toHaveBeenCalledWith("/products/P-005/edit");
    });
    expect(screen.queryByText("連動なしの糸")).not.toBeInTheDocument();
  });

  it("U9 count_now save for product A keeps product B's field when it succeeds before B loads (73, Final Review N1b)", async () => {
    const { onReturnTo, user } = await saveAThenSettleB("succeed");

    // B の欄が開いたなら、A の先に届いた成功は B の欄を閉じない
    expect(await screen.findByText("緑の糸")).toBeInTheDocument();
    expect(screen.queryByText("連動なしの糸")).not.toBeInTheDocument();
    expect(onReturnTo).not.toHaveBeenCalled();
    await user.type(screen.getByLabelText(/^実際の数/), "7");
    await user.click(screen.getByRole("button", { name: "今の数を保存" }));
    await waitFor(() => {
      expect(mockSave).toHaveBeenLastCalledWith({
        product_code: "P-006",
        count_value: 7,
        fresh: true,
        business_date: TODAY,
        stocktake_item_id: null,
      });
    });
    expect(onReturnTo).not.toHaveBeenCalled();
  });

  // route の product が外れる経路（73 の D-118 の節「今の数を入れる」）。P-005 = A、P-006 = B
  function renderCountNowRoute(previewB: Promise<ReturnType<typeof placement>>) {
    mockGetActive.mockResolvedValue(ok(null));
    mockPreviewPlacement.mockImplementation((productCode) =>
      productCode === "P-005"
        ? Promise.resolve(
            placement({
              product_name: "連動なしの糸",
              count_value: null,
              count_kind: null,
              count_business_date: null,
            }),
          )
        : previewB,
    );
    const utils = renderWithReturn({ product: "P-005", returnTo: "/products/P-005/edit" });
    const setRoute = (search: StocktakeSearch) => {
      utils.rerender(
        <QueryClientProvider client={utils.queryClient}>
          <StocktakePage
            search={search}
            onSearchChange={utils.onSearchChange}
            onReturnTo={utils.onReturnTo}
          />
        </QueryClientProvider>,
      );
    };
    return { ...utils, setRoute };
  }

  function placementB() {
    return placement({
      product_name: "緑の糸",
      count_value: null,
      count_kind: null,
      count_business_date: null,
    });
  }

  function holdSave() {
    const held: { resolve: (value: ReturnType<typeof saveResult>) => void } = {
      resolve: () => undefined,
    };
    mockSave.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          held.resolve = resolve;
        }),
    );
    return held;
  }

  // 応答を解いた後の microtask と invalidate の await を流し切る
  async function flushSaveFollowUp(invalidateSpy: { mock: { calls: unknown[] } }) {
    await waitFor(() => {
      expect(invalidateSpy.mock.calls.length).toBeGreaterThan(0);
    });
    await act(async () => {
      for (let i = 0; i < 5; i += 1) await new Promise((resolve) => setTimeout(resolve, 0));
    });
  }

  it("SF4 count_now field for A closes on save after the route's product is removed while B loads (73)", async () => {
    let resolvePreviewB: () => void = () => undefined;
    const { onReturnTo, setRoute } = renderCountNowRoute(
      new Promise((resolve) => {
        resolvePreviewB = () => {
          resolve(placementB());
        };
      }),
    );
    const user = userEvent.setup();
    await screen.findByText("連動なしの糸");

    setRoute({ product: "P-006" });
    await waitFor(() => {
      expect(mockPreviewPlacement).toHaveBeenCalledWith("P-006", expect.anything());
    });
    setRoute({});
    expect(screen.queryByText("操作できませんでした")).not.toBeInTheDocument();
    expect(screen.getByText("連動なしの糸")).toBeInTheDocument();

    await user.type(screen.getByLabelText(/^実際の数/), "9");
    await user.click(screen.getByRole("button", { name: "今の数を保存" }));
    await waitFor(() => {
      expect(screen.queryByRole("heading", { name: "今の数を入れる" })).not.toBeInTheDocument();
    });
    expect(onReturnTo).not.toHaveBeenCalled();

    // 途中の B の読込みの応答は捨てる
    resolvePreviewB();
    await act(async () => {
      for (let i = 0; i < 5; i += 1) await new Promise((resolve) => setTimeout(resolve, 0));
    });
    expect(screen.queryByText("緑の糸")).not.toBeInTheDocument();
    expect(screen.queryByText("操作できませんでした")).not.toBeInTheDocument();
  });

  it.each([
    ["a: removed before the response"],
    ["b: removed after the pending close"],
    ["c: removed without another product"],
    ["d: page unmounts"],
  ] as const)(
    "SF5 count_now save for A started with returnTo does not return after the route's product is removed or the page unmounts (%s) (73)",
    async (label) => {
      const save = holdSave();
      const { onReturnTo, onSearchChange, invalidateSpy, queryClient, setRoute, unmount } =
        renderCountNowRoute(new Promise(() => undefined));
      const user = userEvent.setup();
      await screen.findByText("連動なしの糸");
      await user.type(screen.getByLabelText(/^実際の数/), "9");
      await user.click(screen.getByRole("button", { name: "今の数を保存" }));
      await waitFor(() => {
        expect(mockSave).toHaveBeenCalledTimes(1);
      });

      if (label.startsWith("d")) {
        // サイドバーで別の画面へ移った後に保存の成功が届く
        const searchCalls = vi.mocked(onSearchChange).mock.calls.length;
        unmount();
        save.resolve(saveResult());
        await flushSaveFollowUp(invalidateSpy);
        expect(onReturnTo).not.toHaveBeenCalled();
        expect(onSearchChange).toHaveBeenCalledTimes(searchCalls);
        return;
      }

      if (!label.startsWith("c")) {
        setRoute({ product: "P-006" });
        await waitFor(() => {
          expect(mockPreviewPlacement).toHaveBeenCalledWith("P-006", expect.anything());
        });
      }
      if (label.startsWith("b")) {
        save.resolve(saveResult());
        await waitFor(() => {
          expect(screen.getByRole("button", { name: "今の数を保存" })).toBeEnabled();
        });
        await waitFor(() => {
          expect(queryClient.isFetching()).toBe(0);
        });
        await flushSaveFollowUp(invalidateSpy);
        // A の欄は B の読込みの決着を待つ閉じ待ちで残る
        expect(screen.getByText("連動なしの糸")).toBeInTheDocument();
        setRoute({});
      } else {
        setRoute({});
        // 外れた時点では欄を閉じない（未保存の入力を失わない）
        expect(screen.getByText("連動なしの糸")).toBeInTheDocument();
        expect(screen.queryByText("操作できませんでした")).not.toBeInTheDocument();
        save.resolve(saveResult());
      }

      await waitFor(() => {
        expect(screen.queryByRole("heading", { name: "今の数を入れる" })).not.toBeInTheDocument();
      });
      expect(onReturnTo).not.toHaveBeenCalled();
      expect(screen.queryByText("操作できませんでした")).not.toBeInTheDocument();
    },
  );

  it("SF6 pending count_now save for A keeps B's field after B loads and the route's product is removed (73)", async () => {
    const save = holdSave();
    const { onReturnTo, invalidateSpy, setRoute } = renderCountNowRoute(
      Promise.resolve(placementB()),
    );
    const user = userEvent.setup();
    await screen.findByText("連動なしの糸");
    await user.type(screen.getByLabelText(/^実際の数/), "9");
    await user.click(screen.getByRole("button", { name: "今の数を保存" }));
    await waitFor(() => {
      expect(mockSave).toHaveBeenCalledTimes(1);
    });

    setRoute({ product: "P-006" });
    await screen.findByText("緑の糸");
    setRoute({});
    save.resolve(saveResult());
    await flushSaveFollowUp(invalidateSpy);

    expect(screen.getByRole("heading", { name: "今の数を入れる" })).toBeInTheDocument();
    expect(screen.getByText("緑の糸")).toBeInTheDocument();
    expect(onReturnTo).not.toHaveBeenCalled();
  });

  it("U8 confirm is locked while a count save is pending (73, Final Review G2)", async () => {
    let resolveSave: (value: ReturnType<typeof saveResult>) => void = () => undefined;
    mockSave.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          resolveSave = resolve;
        }),
    );
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    await renderPage();
    const user = await selectItemByCode();
    await user.type(screen.getByLabelText(/^実際の数/), "8{Enter}");
    await waitFor(() => {
      expect(mockSave).toHaveBeenCalledTimes(1);
    });
    expect(screen.getByRole("button", { name: "棚卸しを確定する" })).toBeDisabled();

    resolveSave(saveResult());
    expect(await screen.findByText(`赤い糸 を 8 個（${TODAY}）で保存しました`)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "棚卸しを確定する" })).toBeEnabled();
  });

  it("U7 zero actions run once while pending and lock the other saves (73, Final Review G3)", async () => {
    let resolveZero: (value: ReturnType<typeof ok<[]>>) => void = () => undefined;
    const pendingZero = () =>
      new Promise<ReturnType<typeof ok<[]>>>((resolve) => {
        resolveZero = resolve;
      });
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockComplete.mockResolvedValueOnce({
      status: "error",
      error: {
        kind: "stocktake_guard",
        message: "棚卸しを完了できません",
        field: null,
        error_id: null,
        stocktake_recovery: {
          code: "completion_blocked",
          targets: [
            recheckTarget({
              product_code: "P-002",
              product_name: "青い糸",
              block_reason: "uncounted",
              stock_range_low: null,
              stock_range_high: null,
              recount_reasons: [],
            }),
            recheckTarget({
              product_code: "P-005",
              product_name: "白い糸",
              block_reason: "uncounted",
              stock_range_low: null,
              stock_range_high: null,
              recount_reasons: [],
            }),
          ],
          settlement_pending: null,
        },
      },
    });
    await renderPage();
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "棚卸しを確定する" }));
    await chooseBaseDate(user);
    await user.click(screen.getByRole("button", { name: "確定する" }));
    await user.click(await screen.findByRole("button", { name: "閉じる" }));
    const panel = await screen.findByRole("region", { name: "棚卸しを確定できない理由" });
    const group = within(panel).getByRole("group", { name: "まだ数えていない" });

    // 「0 にする」の保留中は同じ button も他の保存・確定も押せない
    mockZero.mockImplementationOnce(pendingZero);
    const blueRow = within(group).getByText("青い糸").closest("li");
    if (blueRow === null) throw new Error("row missing");
    const zeroOne = within(blueRow).getByRole("button", { name: "0 にする" });
    await user.click(zeroOne);
    await waitFor(() => {
      expect(mockZero).toHaveBeenCalledTimes(1);
    });
    expect(zeroOne).toBeDisabled();
    expect(within(group).getByRole("button", { name: "残りをまとめて 0 にする" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "棚卸しを確定する" })).toBeDisabled();
    expect(screen.getByLabelText("商品を検索・スキャン")).toBeDisabled();
    await user.click(zeroOne);
    expect(mockZero).toHaveBeenCalledTimes(1);
    resolveZero(ok([]));
    await waitFor(() => {
      expect(within(group).queryByText("青い糸")).not.toBeInTheDocument();
    });

    // 「残りをまとめて 0 にする」も保留中は開き直せない
    mockZero.mockImplementationOnce(pendingZero);
    const zeroAll = within(group).getByRole("button", { name: "残りをまとめて 0 にする" });
    await user.click(zeroAll);
    await user.click(
      within(screen.getByRole("alertdialog")).getByRole("button", { name: "0 にする" }),
    );
    await waitFor(() => {
      expect(mockZero).toHaveBeenCalledTimes(2);
    });
    expect(zeroAll).toBeDisabled();
    expect(screen.getByRole("button", { name: "棚卸しを確定する" })).toBeDisabled();
    resolveZero(ok([]));
    await waitFor(() => {
      expect(screen.getByRole("button", { name: "棚卸しを確定する" })).toBeEnabled();
    });
    expect(mockZero).toHaveBeenCalledTimes(2);
  });

  it("U5 confirming today's date in the date-change dialog saves once (73, Final Review G3)", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    await renderPage();
    let user = await selectItemByCode();
    await user.type(screen.getByLabelText(/^実際の数/), "8{Enter}");
    await waitFor(() => {
      expect(mockSave).toHaveBeenCalledTimes(1);
    });
    vi.setSystemTime(new Date(2026, 9, 3, 0, 5, 0));
    user = await selectItemByCode();
    await user.type(screen.getByLabelText(/^実際の数/), "6{Enter}");
    let resolveSave: (value: ReturnType<typeof saveResult>) => void = () => undefined;
    mockSave.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          resolveSave = resolve;
        }),
    );
    await user.dblClick(await screen.findByRole("button", { name: "今日の分として保存する" }));
    await waitFor(() => {
      expect(mockSave).toHaveBeenCalledTimes(2);
    });
    expect(screen.getByRole("button", { name: "数を保存" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "棚卸しを確定する" })).toBeDisabled();
    resolveSave(saveResult());
    expect(
      await screen.findByText("赤い糸 を 6 個（2026-10-03）で保存しました"),
    ).toBeInTheDocument();
    expect(mockSave).toHaveBeenCalledTimes(2);
  });

  it("U1 late search response does not replace the later search's field (73, Final Review G4)", async () => {
    let resolveFind: (value: ReturnType<typeof found>) => void = () => undefined;
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockFindItem
      .mockImplementationOnce(
        () =>
          new Promise((resolve) => {
            resolveFind = resolve;
          }),
      )
      .mockResolvedValueOnce(
        found(stocktakeItem({ id: 502, product_code: "P-002", name: "青い糸" })),
      );
    await renderPage();
    const user = userEvent.setup();
    const code = await screen.findByLabelText("商品を検索・スキャン");
    await user.type(code, "P-001{Enter}");
    await user.clear(code);
    await user.type(code, "P-002{Enter}");
    expect(await screen.findByText(/^P-002 \//)).toBeInTheDocument();

    resolveFind(found(baseStocktakeItem()));
    await waitFor(() => {
      expect(mockFindItem).toHaveBeenCalledTimes(2);
    });
    // 遅い P-001 の応答は P-002 の欄を置き換えない
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(screen.getByText(/^P-002 \//)).toBeInTheDocument();
    expect(screen.queryByText(/^P-001 \//)).not.toBeInTheDocument();
    await user.type(screen.getByLabelText(/^実際の数/), "7{Enter}");
    await waitFor(() => {
      expect(mockSave).toHaveBeenCalledWith({
        ...defaultCount(7, 502),
        product_code: "P-002",
      });
    });
  });

  it("U6 late recount load does not replace the later recount's field (73, Final Review G4)", async () => {
    let resolvePreview: (value: ReturnType<typeof placement>) => void = () => undefined;
    mockGetActive.mockResolvedValue(ok(null));
    mockListRecheck.mockResolvedValue(
      ok([
        recheckTarget({ stocktake_item_id: null, action: "count_now" }),
        recheckTarget({
          product_code: "P-004",
          product_name: "生成りの紐",
          stocktake_item_id: null,
          action: "count_now",
        }),
      ]),
    );
    mockPreviewPlacement
      .mockImplementationOnce(
        () =>
          new Promise((resolve) => {
            resolvePreview = resolve;
          }),
      )
      .mockResolvedValueOnce(placement({ product_name: "生成りの紐" }));
    await renderPage();
    const list = await screen.findByRole("region", { name: "数え直しが必要な商品" });
    const user = userEvent.setup();
    await user.click(
      within(within(list).getByRole("row", { name: /黄色い糸/ })).getByRole("button", {
        name: "入れ直す",
      }),
    );
    await user.click(
      within(within(list).getByRole("row", { name: /生成りの紐/ })).getByRole("button", {
        name: "入れ直す",
      }),
    );
    const panel = (await screen.findByRole("heading", { name: "今の数を入れる" })).closest(
      "section",
    );
    if (panel === null) throw new Error("panel missing");
    expect(within(panel).getByText("生成りの紐")).toBeInTheDocument();

    resolvePreview(placement());
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(within(panel).getByText("生成りの紐")).toBeInTheDocument();
    expect(within(panel).queryByText("黄色い糸")).not.toBeInTheDocument();
  });

  it("U2 late back-date preview does not replace the later date's warning (73, Final Review G4)", async () => {
    let resolvePreview: (value: ReturnType<typeof placement>) => void = () => undefined;
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockPreviewPlacement
      .mockImplementationOnce(
        () =>
          new Promise((resolve) => {
            resolvePreview = resolve;
          }),
      )
      .mockResolvedValueOnce(placement({ later_count_exists: false }));
    await renderPage();
    const user = await selectItemByCode();
    await user.click(screen.getByRole("button", { name: "前の日の分を入れる" }));
    fireEvent.change(screen.getByLabelText("数えた日"), { target: { value: "2026-09-30" } });
    fireEvent.change(screen.getByLabelText("数えた日"), { target: { value: "2026-09-29" } });
    await waitFor(() => {
      expect(mockPreviewPlacement).toHaveBeenCalledWith("P-001", "2026-09-29");
    });

    resolvePreview(placement({ later_count_exists: true }));
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(screen.queryByText("後の数が既にあり、そちらが効きます")).not.toBeInTheDocument();
  });

  it("U2 back-dated count warns when a later count exists", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockPreviewPlacement.mockResolvedValue(placement({ later_count_exists: true }));
    await renderPage();
    const user = await selectItemByCode();

    await user.click(screen.getByRole("button", { name: "前の日の分を入れる" }));
    const date = screen.getByLabelText("数えた日");
    expect(date).toHaveAttribute("type", "date");
    expect(date).toHaveAttribute("max", TODAY);
    expect(screen.queryByRole("button", { name: "入れ直す" })).not.toBeInTheDocument();
    fireEvent.change(date, { target: { value: "2026-09-30" } });

    await waitFor(() => {
      expect(mockPreviewPlacement).toHaveBeenCalledWith("P-001", "2026-09-30");
    });
    expect(await screen.findByText("後の数が既にあり、そちらが効きます")).toBeInTheDocument();
    expect(mockSave).not.toHaveBeenCalled();
    await user.type(screen.getByLabelText(/^実際の数/), "10");
    await user.click(screen.getByRole("button", { name: "数を保存" }));
    await waitFor(() => {
      expect(mockSave).toHaveBeenCalledWith({ ...defaultCount(10), business_date: "2026-09-30" });
    });
  });

  it("U2 back-dated count without a later count shows no warning and a future date is refused", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockPreviewPlacement.mockResolvedValue(placement({ later_count_exists: false }));
    await renderPage();
    const user = await selectItemByCode();
    await user.click(screen.getByRole("button", { name: "前の日の分を入れる" }));
    fireEvent.change(screen.getByLabelText("数えた日"), { target: { value: "2026-09-29" } });
    await waitFor(() => {
      expect(mockPreviewPlacement).toHaveBeenCalledWith("P-001", "2026-09-29");
    });
    expect(screen.queryByText("後の数が既にあり、そちらが効きます")).not.toBeInTheDocument();

    fireEvent.change(screen.getByLabelText("数えた日"), { target: { value: "2026-10-05" } });
    await user.type(screen.getByLabelText(/^実際の数/), "3");
    await user.click(screen.getByRole("button", { name: "数を保存" }));
    expect(await screen.findByText("未来の日付には保存できません")).toBeInTheDocument();
    expect(mockSave).not.toHaveBeenCalled();
  });

  it("U3 recount sends fresh true with today only", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockFindItem.mockResolvedValueOnce(found(baseStocktakeItem())).mockResolvedValueOnce(
      found(
        stocktakeItem({
          count_value: 5,
          count_kind: "default",
          count_business_date: "2026-10-01",
          actual_count: 5,
        }),
      ),
    );
    await renderPage();
    // 前に保存した数が無いときは「入れ直す」を出さない
    const user = await selectItemByCode();
    expect(screen.queryByRole("button", { name: "入れ直す" })).not.toBeInTheDocument();

    await user.clear(screen.getByLabelText("商品を検索・スキャン"));
    await user.type(screen.getByLabelText("商品を検索・スキャン"), "P-001{Enter}");
    expect(await screen.findByText("前に保存した数: 5 個（2026-10-01）")).toBeInTheDocument();
    await user.type(screen.getByLabelText(/^実際の数/), "4");
    await user.click(screen.getByRole("button", { name: "入れ直す" }));

    await waitFor(() => {
      expect(mockSave).toHaveBeenCalledWith({ ...defaultCount(4), fresh: true });
    });
  });

  it("U4 length product count converts meters to cm", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockFindItem.mockResolvedValue(found(stocktakeItem({ stock_unit: "m", current_stock: 500 })));
    await renderPage();
    const user = await selectItemByCode();
    const input = screen.getByLabelText("実際の数（m、小数 2 桁まで）");
    expect(input).toHaveAttribute("inputmode", "decimal");

    for (const [text, error] of [
      ["1.234", "数量は0以上で、小数は2桁までの m で入力してください"],
      ["-1", "数量は0以上で、小数は2桁までの m で入力してください"],
      ["10000000", "数が大きすぎます"],
    ] as const) {
      await user.clear(input);
      await user.type(input, `${text}{Enter}`);
      expect(await screen.findByText(error)).toBeInTheDocument();
    }
    expect(mockSave).not.toHaveBeenCalled();

    await user.clear(input);
    await user.type(input, "0.29{Enter}");
    await waitFor(() => {
      expect(mockSave).toHaveBeenCalledWith(defaultCount(29));
    });
  });

  it("U5 date change since last save asks before saving", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    await renderPage();
    let user = await selectItemByCode();
    await user.type(screen.getByLabelText(/^実際の数/), "8{Enter}");
    await waitFor(() => {
      expect(mockSave).toHaveBeenCalledTimes(1);
    });

    // 画面を開いたまま PC の日付が変わる
    vi.setSystemTime(new Date(2026, 9, 3, 0, 5, 0));
    user = await selectItemByCode();
    await user.type(screen.getByLabelText(/^実際の数/), "6{Enter}");
    expect(
      await screen.findByText(
        "日付が変わりました（2026-10-02 → 2026-10-03）。今日の分として保存しますか",
      ),
    ).toBeInTheDocument();
    expect(mockSave).toHaveBeenCalledTimes(1);

    await user.click(screen.getByRole("button", { name: "キャンセル" }));
    expect(mockSave).toHaveBeenCalledTimes(1);
    await user.click(screen.getByRole("button", { name: "数を保存" }));
    await user.click(await screen.findByRole("button", { name: "今日の分として保存する" }));
    await waitFor(() => {
      expect(mockSave).toHaveBeenLastCalledWith({
        ...defaultCount(6),
        business_date: "2026-10-03",
      });
    });
  });

  it("U6 recheck list shows range and recount resolves the row", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockListRecheck
      .mockResolvedValueOnce(
        ok([
          recheckTarget(),
          recheckTarget({
            product_code: "P-004",
            product_name: "生成りの紐",
            stock_unit: "m",
            stock: 450,
            stock_range_low: 450,
            stock_range_high: 520,
            stocktake_item_id: null,
            action: "count_now",
            recount_reasons: ["conflicting_counts"],
          }),
        ]),
      )
      .mockResolvedValue(
        ok([
          recheckTarget({
            product_code: "P-004",
            product_name: "生成りの紐",
            stock_unit: "m",
            stock: 450,
            stock_range_low: 450,
            stock_range_high: 520,
            stocktake_item_id: null,
          }),
        ]),
      );
    mockPreviewPlacement.mockResolvedValue(placement());
    const { invalidateSpy } = await renderPage();

    const list = await screen.findByRole("region", { name: "数え直しが必要な商品" });
    const row = within(list).getByRole("row", { name: /黄色い糸/ });
    expect(within(row).getByText("3〜6 個")).toBeInTheDocument();
    expect(within(row).getByText("要再確認")).toBeInTheDocument();
    expect(within(row).getByText("数えた日に売り買い（入出庫）がありました")).toBeInTheDocument();
    const lengthRow = within(list).getByRole("row", { name: /生成りの紐/ });
    expect(within(lengthRow).getByText("4.5〜5.2 m")).toBeInTheDocument();
    expect(within(lengthRow).getByText("同じ日に違う数が保存されています")).toBeInTheDocument();

    const user = userEvent.setup();
    await user.click(within(row).getByRole("button", { name: "入れ直す" }));
    await waitFor(() => {
      expect(mockPreviewPlacement).toHaveBeenCalledWith("P-003", TODAY);
    });
    const panel = (await screen.findByRole("heading", { name: "今の数を入れる" })).closest(
      "section",
    );
    if (panel === null) throw new Error("panel missing");
    expect(within(panel).getByText("黄色い糸")).toBeInTheDocument();
    expect(within(panel).getByText("前に保存した数: 4 個（2026-10-01）")).toBeInTheDocument();
    invalidateSpy.mockClear();
    await user.type(within(panel).getByLabelText(/^実際の数/), "5");
    await user.click(within(panel).getByRole("button", { name: "今の数を保存" }));

    await waitFor(() => {
      expect(mockSave).toHaveBeenCalledWith({
        product_code: "P-003",
        count_value: 5,
        fresh: true,
        business_date: TODAY,
        stocktake_item_id: 503,
      });
    });
    await waitFor(() => {
      expect(within(list).queryByRole("row", { name: /黄色い糸/ })).not.toBeInTheDocument();
    });
    expectExactInvalidations(
      invalidateSpy.mock.calls,
      d052InvalidationOracle.stocktakeCountUpdate(),
    );
    expect(screen.queryByRole("heading", { name: "今の数を入れる" })).not.toBeInTheDocument();
  });

  it("U7 completion blocked lists reasons, settlement hint and zero actions", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    const blockTarget = (
      code: string,
      name: string,
      reason: "recheck" | "uncounted" | "settlement_pending",
    ) =>
      recheckTarget({
        product_code: code,
        product_name: name,
        block_reason: reason,
        stock_range_low: reason === "recheck" ? 3 : null,
        stock_range_high: reason === "recheck" ? 6 : null,
        recount_reasons: reason === "recheck" ? ["same_date_movement"] : [],
      });
    mockComplete.mockResolvedValueOnce({
      status: "error",
      error: {
        kind: "stocktake_guard",
        message: "棚卸しを完了できません",
        field: null,
        error_id: null,
        stocktake_recovery: {
          code: "completion_blocked",
          targets: [
            blockTarget("P-001", "赤い糸", "recheck"),
            blockTarget("P-002", "青い糸", "uncounted"),
            blockTarget("P-005", "白い糸", "uncounted"),
            blockTarget("P-003", "黄色い糸", "settlement_pending"),
          ],
          settlement_pending: {
            missing: [
              { from: 103, to: 103 },
              { from: 105, to: 107 },
            ],
            on_or_after: "2026-10-01",
            before: "2026-09-28",
          },
        },
      },
    });
    await renderPage();
    const user = userEvent.setup();

    await user.click(await screen.findByRole("button", { name: "棚卸しを確定する" }));
    const dialog = screen.getByRole("alertdialog");
    expect(within(dialog).getByRole("heading", { name: "棚卸しの確定" })).toBeInTheDocument();
    const warning = within(dialog)
      .getByText("確定すると取り消せません")
      .closest('[data-slot="alert"]');
    expect(warning).toHaveAttribute("data-variant", "warning");
    expect(
      within(dialog).getByText(
        "基準日の最後の精算（締め）を取り込みましたか。取り込む前に完了すると、その精算の売上は棚卸しに入りません",
      ),
    ).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "確定する" })).toHaveAttribute(
      "data-variant",
      "destructive",
    );
    await chooseBaseDate(user);
    await user.click(within(dialog).getByRole("button", { name: "確定する" }));
    await waitFor(() => {
      expect(mockComplete).toHaveBeenCalledWith(77, TODAY, {}, [], [], true);
    });

    await user.click(await within(dialog).findByRole("button", { name: "閉じる" }));
    const panel = await screen.findByRole("region", { name: "棚卸しを確定できない理由" });
    const recheckGroup = within(panel).getByRole("group", { name: "数え直しが必要" });
    expect(within(recheckGroup).getByText("赤い糸")).toBeInTheDocument();
    expect(within(recheckGroup).getByText("3〜6 個")).toBeInTheDocument();
    expect(within(recheckGroup).queryByText("青い糸")).not.toBeInTheDocument();
    const uncountedGroup = within(panel).getByRole("group", { name: "まだ数えていない" });
    expect(within(uncountedGroup).getByText("青い糸")).toBeInTheDocument();
    expect(within(uncountedGroup).getByText("白い糸")).toBeInTheDocument();
    expect(within(uncountedGroup).queryByText("赤い糸")).not.toBeInTheDocument();
    const pendingGroup = within(panel).getByRole("group", { name: "取り込んでいない精算がある" });
    expect(within(pendingGroup).getByText("黄色い糸")).toBeInTheDocument();
    for (const line of [
      "精算 103 を取り込んでください",
      "精算 105〜107 を取り込んでください",
      "精算日が 2026-10-01 以降の精算を取り込んでください",
      "精算日が 2026-09-28 より前の精算を 1 本取り込んでください",
    ]) {
      expect(within(pendingGroup).getByText(line)).toBeInTheDocument();
    }

    // 「0 にする」は選んだ商品、日付は既定で今日
    const blueRow = within(uncountedGroup).getByText("青い糸").closest("li");
    if (blueRow === null) throw new Error("row missing");
    await user.click(within(blueRow).getByRole("button", { name: "0 にする" }));
    await waitFor(() => {
      expect(mockZero).toHaveBeenCalledWith(77, ["P-002"], TODAY);
    });
    await waitFor(() => {
      expect(within(uncountedGroup).queryByText("青い糸")).not.toBeInTheDocument();
    });

    // 「残りをまとめて 0 にする」は確認を挟み、日付を選べる
    fireEvent.change(within(uncountedGroup).getByLabelText("0 にする日付"), {
      target: { value: "2026-10-01" },
    });
    await user.click(
      within(uncountedGroup).getByRole("button", { name: "残りをまとめて 0 にする" }),
    );
    expect(
      await screen.findByText("まだ数えていない 1件を、2026-10-01 の数 0 として保存します。"),
    ).toBeInTheDocument();
    expect(mockZero).toHaveBeenCalledTimes(1);
    await user.click(
      within(screen.getByRole("alertdialog")).getByRole("button", { name: "0 にする" }),
    );
    await waitFor(() => {
      expect(mockZero).toHaveBeenLastCalledWith(77, ["P-005"], "2026-10-01");
    });
    // 理由ごとの一覧は残る（精算の理由は取込みで解ける）
    expect(
      within(panel).getByRole("group", { name: "取り込んでいない精算がある" }),
    ).toBeInTheDocument();
  });

  it("U7 unknown recovery code is not treated as completion", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockComplete.mockResolvedValueOnce({
      status: "error",
      error: {
        kind: "stocktake_guard",
        message: "棚卸しを完了できません（合成の未知の code）",
        field: null,
        error_id: null,
        stocktake_recovery: {
          code: "future_code",
          targets: [],
          settlement_pending: null,
        } as unknown as NonNullable<CmdErrorShape["stocktake_recovery"]>,
      },
    });
    await renderPage();
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "棚卸しを確定する" }));
    await chooseBaseDate(user);
    await user.click(screen.getByRole("button", { name: "確定する" }));
    expect(
      await screen.findByText("棚卸しを完了できません（合成の未知の code）"),
    ).toBeInTheDocument();
    // 窓が開いたままでも窓の外の要素を見落とさないよう hidden も引く
    expect(
      screen.queryByRole("heading", { name: "棚卸し結果", hidden: true }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole("region", { name: "棚卸しを確定できない理由", hidden: true }),
    ).not.toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("U8 completion result shows valuation without adjustments", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    await renderPage();
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "棚卸しを確定する" }));
    await chooseBaseDate(user);
    await user.click(screen.getByRole("button", { name: "確定する" }));

    expect(await screen.findByRole("heading", { name: "棚卸し結果" })).toBeInTheDocument();
    expect(screen.getByText("¥2,500")).toBeInTheDocument();
    expect(screen.getByText("明細の数: 2件")).toBeInTheDocument();
    expect(
      screen.getByText("確定では在庫は動きません（数を保存したときに在庫へ入っています）"),
    ).toBeInTheDocument();
    expect(screen.queryByText("差異のあった商品")).not.toBeInTheDocument();
  });

  it.each([
    ["no active stocktake", null, null],
    ["active stocktake with the item", activeStocktake(), 505],
  ] as const)("U9 count_now entry saves fresh and returns (%s)", async (_label, active, itemId) => {
    mockGetActive.mockResolvedValue(ok(active));
    mockFindItem.mockResolvedValue(
      found(stocktakeItem({ id: 505, product_code: "P-005", name: "連動なしの糸" })),
    );
    mockPreviewPlacement.mockResolvedValue(
      placement({
        product_name: "連動なしの糸",
        stock: 10,
        stock_range_low: null,
        stock_range_high: null,
        recount_reasons: [],
        count_value: null,
        count_kind: null,
        count_business_date: null,
      }),
    );
    const { onReturnTo } = renderWithReturn({ product: "P-005", returnTo: "/products/P-005/edit" });

    const panel = (await screen.findByRole("heading", { name: "今の数を入れる" })).closest(
      "section",
    );
    if (panel === null) throw new Error("panel missing");
    expect(await within(panel).findByText("連動なしの糸")).toBeInTheDocument();
    expect(within(panel).getByText(/現在在庫 10 個/)).toBeInTheDocument();
    expect(mockPreviewPlacement).toHaveBeenCalledWith("P-005", TODAY);
    const user = userEvent.setup();
    await user.type(within(panel).getByLabelText(/^実際の数/), "9");
    await user.click(within(panel).getByRole("button", { name: "今の数を保存" }));

    await waitFor(() => {
      expect(mockSave).toHaveBeenCalledWith({
        product_code: "P-005",
        count_value: 9,
        fresh: true,
        business_date: TODAY,
        stocktake_item_id: itemId,
      });
    });
    await waitFor(() => {
      expect(onReturnTo).toHaveBeenCalledWith("/products/P-005/edit");
    });
  });

  it("U9 count_now save failure does not return", async () => {
    mockGetActive.mockResolvedValue(ok(null));
    mockPreviewPlacement.mockResolvedValue(placement({ product_name: "連動なしの糸" }));
    mockSave.mockResolvedValueOnce(cmdError("validation", "数が大きすぎます"));
    const { onReturnTo } = renderWithReturn({ product: "P-005", returnTo: "/products/P-005/edit" });
    const user = userEvent.setup();
    await user.type(await screen.findByLabelText(/^実際の数/), "9");
    await user.click(screen.getByRole("button", { name: "今の数を保存" }));
    expect(await screen.findByText("数が大きすぎます")).toBeInTheDocument();
    expect(onReturnTo).not.toHaveBeenCalled();
  });

  it.each([["/settings"], ["/products/P-999/edit"], [undefined]] as const)(
    "U9 returnTo outside the product's edit form stays on stocktake (%s)",
    async (returnTo) => {
      mockGetActive.mockResolvedValue(ok(null));
      mockPreviewPlacement.mockResolvedValue(placement({ product_name: "連動なしの糸" }));
      const { onReturnTo, onSearchChange } = renderWithReturn({ product: "P-005", returnTo });
      const user = userEvent.setup();
      await user.type(await screen.findByLabelText(/^実際の数/), "9");
      await user.click(screen.getByRole("button", { name: "今の数を保存" }));
      await waitFor(() => {
        expect(mockSave).toHaveBeenCalledTimes(1);
      });
      await waitFor(() => {
        expect(screen.queryByRole("heading", { name: "今の数を入れる" })).not.toBeInTheDocument();
      });
      expect(onReturnTo).not.toHaveBeenCalled();
      const updater =
        vi.mocked(onSearchChange).mock.calls[vi.mocked(onSearchChange).mock.calls.length - 1]?.[0];
      expect(updater({ product: "P-005", returnTo, dept: 1 })).toEqual({
        product: undefined,
        returnTo: undefined,
        dept: 1,
      });
    },
  );

  it("U15 count save and zero use the stocktakeCountUpdate entry", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockComplete.mockResolvedValueOnce({
      status: "error",
      error: {
        kind: "stocktake_guard",
        message: "棚卸しを完了できません",
        field: null,
        error_id: null,
        stocktake_recovery: {
          code: "completion_blocked",
          targets: [
            recheckTarget({
              product_code: "P-002",
              product_name: "青い糸",
              block_reason: "uncounted",
              stock_range_low: null,
              stock_range_high: null,
              recount_reasons: [],
            }),
          ],
          settlement_pending: null,
        },
      },
    });
    const { invalidateSpy } = await renderPage();
    const user = await selectItemByCode();
    invalidateSpy.mockClear();
    await user.type(screen.getByLabelText(/^実際の数/), "8{Enter}");
    await waitFor(() => {
      expect(mockSave).toHaveBeenCalledTimes(1);
    });
    await waitFor(() => {
      expectExactInvalidations(
        invalidateSpy.mock.calls,
        d052InvalidationOracle.stocktakeCountUpdate(),
      );
    });

    await user.click(screen.getByRole("button", { name: "棚卸しを確定する" }));
    await chooseBaseDate(user);
    await user.click(screen.getByRole("button", { name: "確定する" }));
    await user.click(await screen.findByRole("button", { name: "閉じる" }));
    const panel = await screen.findByRole("region", { name: "棚卸しを確定できない理由" });
    invalidateSpy.mockClear();
    await user.click(within(panel).getByRole("button", { name: "0 にする" }));
    await waitFor(() => {
      expect(mockZero).toHaveBeenCalledTimes(1);
    });
    await waitFor(() => {
      expectExactInvalidations(
        invalidateSpy.mock.calls,
        d052InvalidationOracle.stocktakeCountUpdate(),
      );
    });
  });

  it("U16 stocktake and z004 writes are enabled", async () => {
    const first = await renderPage();
    expect(await screen.findByRole("button", { name: "棚卸しを開始する" })).toBeEnabled();
    expect(screen.queryByText(/停止中/)).not.toBeInTheDocument();
    first.unmount();

    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    await renderPage();
    await screen.findByText("棚卸し中（開始日: 2026-10-01 09:00:00）");
    expect(screen.queryByText(/停止中/)).not.toBeInTheDocument();
    expect(screen.getByLabelText("商品を検索・スキャン")).toBeEnabled();
    expect(screen.getByRole("button", { name: "対象を確認" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "棚卸しを確定する" })).toBeEnabled();
    const user = await selectItemByCode();
    expect(screen.getByRole("button", { name: "数を保存" })).toBeEnabled();
    await user.click(screen.getByRole("button", { name: "棚卸しを確定する" }));
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
  });
});

type CmdErrorShape = import("@/lib/bindings").CmdError;

// ---- 基準日（D-167、73 UI-10-D4、packet 2026-11-24-stocktake-base-date の T10） ----

describe("T10 基準日の確認の窓（D-167）", () => {
  const BASE_LABEL = "基準日（この日の終わりの在庫で評価します）";
  const YESTERDAY = "2026-10-01";

  function blocked(
    targets: CountRecoveryTarget[],
    settlementPending: NonNullable<
      CmdErrorShape["stocktake_recovery"]
    >["settlement_pending"] = null,
  ) {
    return {
      status: "error" as const,
      error: {
        kind: "stocktake_guard" as const,
        message: "棚卸しを完了できません",
        field: null,
        error_id: null,
        stocktake_recovery: {
          code: "completion_blocked" as const,
          targets,
          settlement_pending: settlementPending,
        },
      },
    };
  }

  function target(
    code: string,
    name: string,
    reason: NonNullable<CountRecoveryTarget["block_reason"]>,
  ) {
    return recheckTarget({
      product_code: code,
      product_name: name,
      block_reason: reason,
      stock_range_low: null,
      stock_range_high: null,
      recount_reasons: [],
    });
  }

  async function openDialog(user: ReturnType<typeof userEvent.setup>) {
    await user.click(await screen.findByRole("button", { name: "棚卸しを確定する" }));
    return screen.getByRole("alertdialog");
  }

  it("T10 選ぶまで・範囲の外・12/31 以外の確認の前は押せず、送る要求と結果に基準日が入る", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    await renderPage();
    const user = userEvent.setup();
    const dialog = await openDialog(user);
    const input = within(dialog).getByLabelText(BASE_LABEL);
    const confirm = within(dialog).getByRole("button", { name: "確定する" });
    expect(input).toHaveValue("");
    expect(input).toHaveAttribute("min", "2025-12-31");
    expect(input).toHaveAttribute("max", TODAY);
    expect(
      within(dialog).getByText("基準日より後の入出庫と精算は評価額に入りません"),
    ).toBeVisible();
    expect(confirm).toBeDisabled();
    // 窓は画面に収まり、問う品が多くても縦に送って「確定する」に届く（RollbackConfirmDialog と同じ）
    expect(dialog).toHaveClass("max-h-[90vh]", "overflow-y-auto");
    // 手で打った未来の日付と、開始日の前年の 12/31 より前は押せない（12/31 の日で、確認の条件でなく範囲で止まることを見る）
    for (const value of ["2026-12-31", "2024-12-31"]) {
      fireEvent.change(input, { target: { value } });
      expect(confirm).toBeDisabled();
    }
    // 12/31 ちょうどは確認なしで押せる
    fireEvent.change(input, { target: { value: "2025-12-31" } });
    expect(within(dialog).queryByRole("checkbox")).not.toBeInTheDocument();
    await waitFor(() => {
      expect(confirm).toBeEnabled();
    });
    // 12/31 以外は確認を入れるまで押せない
    fireEvent.change(input, { target: { value: YESTERDAY } });
    expect(confirm).toBeDisabled();
    await user.click(
      within(dialog).getByLabelText(`${YESTERDAY} の時点で評価します（12/31 ではありません）`),
    );
    await waitFor(() => {
      expect(confirm).toBeEnabled();
    });
    await user.click(confirm);
    await waitFor(() => {
      expect(mockComplete).toHaveBeenCalledWith(77, YESTERDAY, {}, [], [], true);
    });
    expect(await screen.findByText(`基準日: ${YESTERDAY}`)).toBeInTheDocument();
  });

  it("T10 確認と初期在庫の問い・選択は棚卸し ID と基準日の組に結び、基準日を変えると外れる", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    const asked = target("P-009", "今日登録した糸", "initial_stock_after_base_date");
    mockComplete
      .mockResolvedValueOnce(blocked([asked]))
      .mockResolvedValueOnce(blocked([], { missing: [], on_or_after: YESTERDAY, before: null }));
    await renderPage();
    const user = userEvent.setup();

    // 昨日を基準日にすると、今日登録した初期在庫の品が問われる（窓は閉じず、同じ窓で問う。O1、TD-1005）
    let dialog = await openDialog(user);
    fireEvent.change(within(dialog).getByLabelText(BASE_LABEL), { target: { value: YESTERDAY } });
    await user.click(within(dialog).getByRole("checkbox"));
    await user.click(within(dialog).getByRole("button", { name: "確定する" }));
    const question = await within(dialog).findByRole("radiogroup", {
      name: "今日登録した糸（P-009）",
    });
    // 窓の裏の欄（aria-hidden）にも理由が出ている
    const panel = screen.getByRole("region", { name: "棚卸しを確定できない理由", hidden: true });
    const group = within(panel).getByRole("group", {
      name: "基準日の後に登録した初期在庫",
      hidden: true,
    });
    expect(within(group).getByText("今日登録した糸")).toBeInTheDocument();
    expect(
      within(group).getByText("「棚卸しを確定する」で商品ごとに選んでください"),
    ).toBeInTheDocument();

    // 同じ窓のまま同じ基準日の確認は残り、品を選ぶまで押せない
    expect(within(dialog).getByLabelText(BASE_LABEL)).toHaveValue(YESTERDAY);
    expect(within(dialog).getByRole("checkbox")).toBeChecked();
    const confirm = within(dialog).getByRole("button", { name: "確定する" });
    expect(confirm).toBeDisabled();
    await user.click(within(question).getByLabelText("基準日の後に届いた（外す）"));
    await waitFor(() => {
      expect(confirm).toBeEnabled();
    });
    await user.click(confirm);
    await waitFor(() => {
      expect(mockComplete).toHaveBeenLastCalledWith(
        77,
        YESTERDAY,
        { "P-009": false },
        [],
        [],
        true,
      );
    });

    // 同じ組の再試行では答えが残り、基準日を今日に変えると確認・問い・選択が外れる
    await user.click(await within(dialog).findByRole("button", { name: "閉じる" }));
    dialog = await openDialog(user);
    expect(
      within(
        within(dialog).getByRole("radiogroup", { name: "今日登録した糸（P-009）" }),
      ).getByLabelText("基準日の後に届いた（外す）"),
    ).toBeChecked();
    fireEvent.change(within(dialog).getByLabelText(BASE_LABEL), { target: { value: TODAY } });
    expect(within(dialog).queryByRole("radiogroup")).not.toBeInTheDocument();
    expect(within(dialog).getByRole("checkbox")).not.toBeChecked();
    expect(within(dialog).getByRole("button", { name: "確定する" })).toBeDisabled();
    await user.click(within(dialog).getByRole("checkbox"));
    await user.click(within(dialog).getByRole("button", { name: "確定する" }));
    await waitFor(() => {
      expect(mockComplete).toHaveBeenLastCalledWith(77, TODAY, {}, [], [], true);
    });
    expect(await screen.findByText(`基準日: ${TODAY}`)).toBeInTheDocument();
  });

  it("T10 商品の無い settlement_pending は欄を残し、最後の未計数を「0 にする」で片付けても直し方の文が残る", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockComplete.mockResolvedValueOnce(
      blocked([target("P-002", "青い糸", "uncounted")], {
        missing: [],
        on_or_after: TODAY,
        before: null,
      }),
    );
    await renderPage();
    const user = userEvent.setup();
    await openDialog(user);
    await chooseBaseDate(user);
    await user.click(screen.getByRole("button", { name: "確定する" }));
    await user.click(await screen.findByRole("button", { name: "閉じる" }));
    const panel = await screen.findByRole("region", { name: "棚卸しを確定できない理由" });
    const pendingLine = `精算日が ${TODAY} 以降の精算を取り込んでください`;
    expect(
      within(within(panel).getByRole("group", { name: "取り込んでいない精算がある" })).getByText(
        pendingLine,
      ),
    ).toBeInTheDocument();
    await user.click(
      within(within(panel).getByRole("group", { name: "まだ数えていない" })).getByRole("button", {
        name: "0 にする",
      }),
    );
    await waitFor(() => {
      expect(within(panel).queryByRole("group", { name: "まだ数えていない" })).toBeNull();
    });
    expect(
      within(within(panel).getByRole("group", { name: "取り込んでいない精算がある" })).getByText(
        pendingLine,
      ),
    ).toBeInTheDocument();
  });

  it("T10 「数を保存」で最後の未計数の品を片付けても、精算の直し方の文と初期在庫の問いは残る", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockComplete.mockResolvedValueOnce(
      blocked(
        [
          target("P-001", "テスト毛糸", "uncounted"),
          target("P-001", "テスト毛糸", "initial_stock_after_base_date"),
        ],
        { missing: [], on_or_after: TODAY, before: null },
      ),
    );
    await renderPage();
    const user = userEvent.setup();
    await openDialog(user);
    await chooseBaseDate(user);
    await user.click(screen.getByRole("button", { name: "確定する" }));
    await user.click(await screen.findByRole("button", { name: "閉じる" }));
    const panel = await screen.findByRole("region", { name: "棚卸しを確定できない理由" });

    await selectItemByCode("P-001");
    await user.clear(screen.getByLabelText(/^実際の数/));
    await user.type(screen.getByLabelText(/^実際の数/), "8");
    await user.click(screen.getByRole("button", { name: "数を保存" }));
    await waitFor(() => {
      expect(within(panel).queryByRole("group", { name: "まだ数えていない" })).toBeNull();
    });
    expect(
      within(panel).getByRole("group", { name: "取り込んでいない精算がある" }),
    ).toBeInTheDocument();
    expect(
      within(panel).getByRole("group", { name: "基準日の後に登録した初期在庫" }),
    ).toBeInTheDocument();
  });

  it("T10 未計数 1 件と商品に依らない精算の案内だけの拒否で、その品を「数を保存」しても直し方の文が残る", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockComplete.mockResolvedValueOnce(
      blocked([target("P-001", "テスト毛糸", "uncounted")], {
        missing: [],
        on_or_after: TODAY,
        before: null,
      }),
    );
    await renderPage();
    const user = userEvent.setup();
    await openDialog(user);
    await chooseBaseDate(user);
    await user.click(screen.getByRole("button", { name: "確定する" }));
    await user.click(await screen.findByRole("button", { name: "閉じる" }));
    await screen.findByRole("region", { name: "棚卸しを確定できない理由" });

    await selectItemByCode("P-001");
    await user.clear(screen.getByLabelText(/^実際の数/));
    await user.type(screen.getByLabelText(/^実際の数/), "8");
    await user.click(screen.getByRole("button", { name: "数を保存" }));
    await waitFor(() => {
      expect(screen.queryByRole("group", { name: "まだ数えていない" })).toBeNull();
    });
    // 画面から取り直す（欄が消えて前の要素だけが残る形を見逃さない）
    const panel = screen.getByRole("region", { name: "棚卸しを確定できない理由" });
    expect(
      within(within(panel).getByRole("group", { name: "取り込んでいない精算がある" })).getByText(
        `精算日が ${TODAY} 以降の精算を取り込んでください`,
      ),
    ).toBeInTheDocument();
  });

  it("T10 基準日を変えて「キャンセル」すると、前の日の精算と初期在庫の理由は欄から外れ、未計数は残る", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockComplete.mockResolvedValueOnce(
      blocked(
        [
          target("P-002", "青い糸", "uncounted"),
          target("P-009", "今日登録した糸", "initial_stock_after_base_date"),
        ],
        { missing: [], on_or_after: YESTERDAY, before: null },
      ),
    );
    await renderPage();
    const user = userEvent.setup();

    // 昨日を基準日にして拒まれる
    let dialog = await openDialog(user);
    fireEvent.change(within(dialog).getByLabelText(BASE_LABEL), { target: { value: YESTERDAY } });
    await user.click(within(dialog).getByRole("checkbox"));
    await user.click(within(dialog).getByRole("button", { name: "確定する" }));
    await user.click(await within(dialog).findByRole("button", { name: "閉じる" }));
    await screen.findByRole("group", { name: "基準日の後に登録した初期在庫" });

    // 開き直して今日に変え、キャンセルする
    dialog = await openDialog(user);
    fireEvent.change(within(dialog).getByLabelText(BASE_LABEL), { target: { value: TODAY } });
    await user.click(within(dialog).getByRole("button", { name: "キャンセル" }));
    await waitFor(() => {
      expect(screen.queryByRole("alertdialog")).toBeNull();
    });

    const panel = screen.getByRole("region", { name: "棚卸しを確定できない理由" });
    expect(within(panel).getByRole("group", { name: "まだ数えていない" })).toBeInTheDocument();
    expect(within(panel).queryByRole("group", { name: "基準日の後に登録した初期在庫" })).toBeNull();
    expect(within(panel).queryByRole("group", { name: "取り込んでいない精算がある" })).toBeNull();
    expect(screen.queryByText("今日登録した糸")).toBeNull();
  });

  // 翌年の分（D-178。packet 2026-11-30-stocktake-next-year-purchases の Test Plan T11・T12）
  describe("翌年の分（REQ-205 / 73 UI-10-D4 / D-178）", () => {
    const NOTICE =
      "翌年請求の品も、別に置いた箱を含めて数えてください。評価額からはアプリが外します";
    const LOADING = "翌年の仕入れを読み込んでいます";
    const IN_YEAR = "年内の仕入れ（評価に入れる）";
    const CLAMP_TITLE = "翌年の分が基準日の在庫より多い商品があります。評価数量は 0 にします";

    const candidate = (
      overrides: Partial<NextYearPreview["candidates"][number]> = {},
    ): NextYearPreview["candidates"][number] => ({
      receiving_item_id: 31,
      receiving_record_id: 11,
      wholesaler_name: "問屋 A",
      slip_date: "2026-09-28",
      receiving_date: "2026-09-29",
      product_code: "P-001",
      product_name: "赤い糸",
      quantity: 3,
      stock_unit: "pcs",
      ...overrides,
    });
    const clamped: NextYearPreview["clamped"][number] = {
      product_code: "P-001",
      product_name: "赤い糸",
      stock_unit: "pcs",
      stock_at_base_date: 2,
      next_year_quantity: 3,
    };
    /** 手で決着させる読取りの応答 */
    function deferred() {
      let settle!: (value: Awaited<ReturnType<typeof commands.previewNextYearPurchases>>) => void;
      const promise = new Promise<Awaited<ReturnType<typeof commands.previewNextYearPurchases>>>(
        (resolve) => {
          settle = resolve;
        },
      );
      return { promise, settle };
    }
    function nextYearChanged(message: string) {
      return {
        status: "error" as const,
        error: {
          kind: "stocktake_guard" as const,
          message,
          field: null,
          error_id: null,
          stocktake_recovery: {
            code: "next_year_changed" as const,
            targets: [],
            settlement_pending: null,
          },
        },
      };
    }
    const confirmButton = (dialog: HTMLElement) =>
      within(dialog).getByRole("button", { name: "確定する" });

    it("T12 REQ-205: 翌年請求の品を数える案内が、開始の直後と再開の時に計数の欄の上に出る", async () => {
      // 開始の直後
      mockGetActive.mockResolvedValueOnce(ok(null)).mockResolvedValue(ok(activeStocktake()));
      const first = await renderPage();
      expect(screen.queryByText(NOTICE)).toBeNull();
      await userEvent
        .setup()
        .click(await screen.findByRole("button", { name: "棚卸しを開始する" }));
      const notice = await screen.findByText(NOTICE);
      const entry = screen.getByRole("heading", { name: "カウント入力" });
      expect(notice.compareDocumentPosition(entry) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
      first.unmount();
      // 再開の時（進行中の棚卸しで画面を開く）
      await renderPage();
      expect(await screen.findByText(NOTICE)).toBeInTheDocument();
    });

    it("T12 REQ-205: 拒否の理由が無くても確定の前に一覧と名指しと数え忘れの確認が出て、選択と名指しが要求に入る", async () => {
      mockGetActive.mockResolvedValue(ok(activeStocktake()));
      // 最初の応答は 0 で止める品あり。年内の仕入れを選んだ後の応答は名指しなし（画面で計算しない）
      mockPreviewNextYear.mockImplementation((_id, _date, _choices, inYear) =>
        Promise.resolve(
          ok(
            nextYear({
              candidates: [candidate()],
              clamped: inYear.length === 0 ? [clamped] : [],
              cutoff_exists: false,
            }),
          ),
        ),
      );
      await renderPage();
      const user = userEvent.setup();
      const dialog = await openDialog(user);
      expect(mockPreviewNextYear).not.toHaveBeenCalled();
      await chooseBaseDate(user);

      expect(mockComplete).not.toHaveBeenCalled();
      expect(mockPreviewNextYear).toHaveBeenLastCalledWith(77, TODAY, {}, []);
      expect(
        within(dialog).getByText("翌年として外す明細（評価額から外します）"),
      ).toBeInTheDocument();
      expect(within(dialog).getByText(/問屋 A 伝票の日付 2026-09-28 赤い糸/)).toHaveTextContent(
        "P-001 3 個",
      );
      expect(within(dialog).getByText(CLAMP_TITLE)).toBeInTheDocument();
      expect(
        within(dialog).getByText("赤い糸 P-001: 基準日の在庫 2 個、翌年の分 3 個"),
      ).toBeInTheDocument();
      expect(
        within(dialog).getByText(
          "年内の境のある問屋が登録されていません。翌年の請求の仕入れは評価額から外していません（取引先の管理で問屋と境を入れてください）",
        ),
      ).toBeInTheDocument();
      expect(
        within(dialog).getByText(
          "翌年請求の品も、別に置いた箱を含めて数えましたか。評価額からはアプリが外します。数えていない箱があれば、確定せずに窓を閉じ、数えてから確定してください",
        ),
      ).toBeInTheDocument();

      // 年内の仕入れを選ぶと今の選択で読み直し、0 で止めた品の名指しが消える
      await user.click(within(dialog).getByLabelText(IN_YEAR));
      await waitFor(() => {
        expect(mockPreviewNextYear).toHaveBeenLastCalledWith(77, TODAY, {}, [31]);
      });
      await waitFor(() => {
        expect(within(dialog).queryByText(CLAMP_TITLE)).toBeNull();
      });
      expect(within(dialog).getByLabelText(IN_YEAR)).toBeChecked();

      await user.click(confirmButton(dialog));
      await waitFor(() => {
        expect(mockComplete).toHaveBeenCalledWith(
          77,
          TODAY,
          {},
          [{ receiving_item_id: 31, in_year: true }],
          [],
          false,
        );
      });
    });

    it("T11 REQ-201: 問屋を選んでいない入庫は入庫記録 #ID ごとに名指し、明細を単位つきで出し、id を要求に入れる", async () => {
      mockGetActive.mockResolvedValue(ok(activeStocktake()));
      // 届いた日・商品・数量が同じ 2 件と、個数の品 2 と長さの品 130 cm の 1 枚
      const same = [
        { product_code: "P-001", product_name: "赤い糸", quantity: 2, stock_unit: "pcs" as const },
      ];
      mockPreviewNextYear.mockResolvedValue(
        ok(
          nextYear({
            unassigned: [
              { receiving_record_id: 12, receiving_date: "2026-09-29", items: same },
              { receiving_record_id: 13, receiving_date: "2026-09-29", items: same },
              {
                receiving_record_id: 14,
                receiving_date: "2026-09-30",
                items: [
                  ...same,
                  { product_code: "L-001", product_name: "ゴム紐", quantity: 130, stock_unit: "m" },
                ],
              },
            ],
          }),
        ),
      );
      const onSearchChange = vi.fn();
      renderWithClient(
        <StocktakePage
          search={{}}
          onSearchChange={onSearchChange}
          renderReceivingRecordLink={(recordId) => (
            <a href={`/inventory/receiving/records/${String(recordId)}`}>入庫記録 #{recordId}</a>
          )}
        />,
      );
      const user = userEvent.setup();
      const dialog = await openDialog(user);
      await chooseBaseDate(user);

      expect(within(dialog).getByText("問屋を選んでいない入庫があります")).toBeInTheDocument();
      for (const id of [12, 13, 14]) {
        expect(
          within(dialog).getByRole("link", { name: `入庫記録 #${String(id)}` }),
        ).toHaveAttribute("href", `/inventory/receiving/records/${String(id)}`);
      }
      const mixed = within(dialog).getByRole("link", { name: "入庫記録 #14" }).closest("li");
      expect(mixed).toHaveTextContent("届いた日 2026-09-30");
      expect(mixed).toHaveTextContent("赤い糸 P-001 2 個");
      expect(mixed).toHaveTextContent("ゴム紐 L-001 1.3 m");
      expect(
        within(dialog).getByText(
          "このまま年内として確定できます。問屋が違うときは、入庫の記録を取り消し、問屋を選んで入れ直してください",
        ),
      ).toBeInTheDocument();

      await user.click(confirmButton(dialog));
      await waitFor(() => {
        expect(mockComplete).toHaveBeenCalledWith(77, TODAY, {}, [], [12, 13, 14], true);
      });
    });

    it("T12 REQ-205: 読込み中と読取りの失敗では確定できず、再試行の成功で確定できる", async () => {
      mockGetActive.mockResolvedValue(ok(activeStocktake()));
      const first = deferred();
      mockPreviewNextYear.mockReturnValueOnce(first.promise);
      await renderPage();
      const user = userEvent.setup();
      const dialog = await openDialog(user);
      fireEvent.change(within(dialog).getByLabelText(BASE_LABEL), {
        target: { value: "2025-12-31" },
      });

      expect(await within(dialog).findByText(LOADING)).toBeInTheDocument();
      expect(confirmButton(dialog)).toBeDisabled();
      first.settle(cmdError("internal", "読取りに失敗しました"));
      expect(
        await within(dialog).findByText("翌年の仕入れを読み込めませんでした"),
      ).toBeInTheDocument();
      expect(within(dialog).getByText(/読取りに失敗しました/)).toBeInTheDocument();
      expect(confirmButton(dialog)).toBeDisabled();

      await user.click(within(dialog).getByRole("button", { name: "再試行" }));
      expect(await within(dialog).findByText("翌年として外す明細はありません")).toBeInTheDocument();
      expect(mockPreviewNextYear).toHaveBeenCalledTimes(2);
      expect(confirmButton(dialog)).toBeEnabled();
    });

    it.each([
      {
        label: "成功",
        stale: ok(nextYear({ candidates: [candidate({ product_name: "古い応答の糸" })] })),
      },
      { label: "失敗", stale: cmdError("internal", "古い応答の失敗") },
    ])(
      "T12 REQ-205: 基準日を A→B→A と選び、最初の A の応答（$label）が最後に届いても当てない",
      async ({ stale }) => {
        mockGetActive.mockResolvedValue(ok(activeStocktake()));
        const firstA = deferred();
        const b = deferred();
        const lastA = deferred();
        mockPreviewNextYear
          .mockReturnValueOnce(firstA.promise)
          .mockReturnValueOnce(b.promise)
          .mockReturnValueOnce(lastA.promise);
        await renderPage();
        const user = userEvent.setup();
        const dialog = await openDialog(user);
        const input = within(dialog).getByLabelText(BASE_LABEL);
        for (const value of ["2025-12-31", TODAY, "2025-12-31"]) {
          fireEvent.change(input, { target: { value } });
          await within(dialog).findByText(LOADING);
        }
        await waitFor(() => {
          expect(mockPreviewNextYear).toHaveBeenCalledTimes(3);
        });

        lastA.settle(ok(nextYear({ candidates: [candidate({ product_name: "今の応答の糸" })] })));
        expect(await within(dialog).findByText(/今の応答の糸/)).toBeInTheDocument();
        b.settle(ok(nextYear({ candidates: [candidate({ product_name: "別の日の糸" })] })));
        firstA.settle(stale);
        // 遅れて届いた応答を当てる余地を与えてから確かめる
        await act(async () => {
          await Promise.resolve();
        });
        expect(within(dialog).getByText(/今の応答の糸/)).toBeInTheDocument();
        expect(within(dialog).queryByText(/古い応答の糸|別の日の糸/)).toBeNull();
        expect(within(dialog).queryByText("翌年の仕入れを読み込めませんでした")).toBeNull();
        expect(confirmButton(dialog)).toBeEnabled();
      },
    );

    it.each([
      { label: "名指しが出る", before: [], after: [clamped] },
      { label: "名指しが消える", before: [clamped], after: [] },
    ])(
      "T12 REQ-205: 窓を閉じて同じ基準日で開き直すと読み直し、成功まで確定できず、0 で止めた品の$label",
      async ({ before, after }) => {
        mockGetActive.mockResolvedValue(ok(activeStocktake()));
        const reopened = deferred();
        mockPreviewNextYear
          .mockResolvedValueOnce(ok(nextYear({ candidates: [candidate()], clamped: before })))
          .mockReturnValueOnce(reopened.promise);
        await renderPage();
        const user = userEvent.setup();
        let dialog = await openDialog(user);
        fireEvent.change(within(dialog).getByLabelText(BASE_LABEL), {
          target: { value: "2025-12-31" },
        });
        await within(dialog).findByText(/問屋 A 伝票の日付/);
        expect(within(dialog).queryAllByText(CLAMP_TITLE)).toHaveLength(before.length);
        await user.click(within(dialog).getByRole("button", { name: "キャンセル" }));
        await waitFor(() => {
          expect(screen.queryByRole("alertdialog")).toBeNull();
        });

        // 閉じている間に数え直した。同じ基準日でも前の応答を使わない
        dialog = await openDialog(user);
        expect(within(dialog).getByLabelText(BASE_LABEL)).toHaveValue("2025-12-31");
        expect(await within(dialog).findByText(LOADING)).toBeInTheDocument();
        expect(within(dialog).queryByText(CLAMP_TITLE)).toBeNull();
        expect(confirmButton(dialog)).toBeDisabled();
        reopened.settle(ok(nextYear({ candidates: [candidate()], clamped: after })));
        await within(dialog).findByText(/問屋 A 伝票の日付/);
        expect(within(dialog).queryAllByText(CLAMP_TITLE)).toHaveLength(after.length);
        expect(confirmButton(dialog)).toBeEnabled();
        expect(mockPreviewNextYear).toHaveBeenCalledTimes(2);
      },
    );

    it("T12 REQ-205: 初期在庫の選択で読み直して新しく当たる品を名指し、基準日を変えると前の日の年内の選択を使わない", async () => {
      mockGetActive.mockResolvedValue(ok(activeStocktake()));
      mockComplete.mockResolvedValueOnce(
        blocked([target("P-009", "今日登録した糸", "initial_stock_after_base_date")]),
      );
      // 初期在庫を外すと選んだ時だけ 0 で止まる
      mockPreviewNextYear.mockImplementation((_id, _date, choices) =>
        Promise.resolve(
          ok(
            nextYear({
              candidates: [candidate()],
              clamped: "P-009" in choices && !choices["P-009"] ? [clamped] : [],
            }),
          ),
        ),
      );
      await renderPage();
      const user = userEvent.setup();
      let dialog = await openDialog(user);
      await chooseBaseDate(user, YESTERDAY);
      await user.click(within(dialog).getByLabelText(IN_YEAR));
      await waitFor(() => {
        expect(mockPreviewNextYear).toHaveBeenLastCalledWith(77, YESTERDAY, {}, [31]);
      });
      await nextYearSettled();
      await user.click(confirmButton(dialog));
      // 初期在庫だけの拒否は同じ窓で問う（73 §73.7 の 4）。「キャンセル」で閉じて欄を見てから開き直す
      await within(dialog).findByText("確定できませんでした");
      await user.click(within(dialog).getByRole("button", { name: "キャンセル" }));
      await screen.findByRole("group", { name: "基準日の後に登録した初期在庫" });

      // 同じ組で開き直すと年内の選択は残り、初期在庫を選ぶとその選択で読み直す
      dialog = await openDialog(user);
      await within(dialog).findByText(/問屋 A 伝票の日付/);
      expect(within(dialog).getByLabelText(IN_YEAR)).toBeChecked();
      expect(within(dialog).queryByText(CLAMP_TITLE)).toBeNull();
      await user.click(within(dialog).getByLabelText("基準日の後に届いた（外す）"));
      await waitFor(() => {
        expect(mockPreviewNextYear).toHaveBeenLastCalledWith(
          77,
          YESTERDAY,
          { "P-009": false },
          [31],
        );
      });
      expect(await within(dialog).findByText(CLAMP_TITLE)).toBeInTheDocument();

      // 基準日を変えると、前の日の応答と選択を使わない
      fireEvent.change(within(dialog).getByLabelText(BASE_LABEL), { target: { value: TODAY } });
      await waitFor(() => {
        expect(mockPreviewNextYear).toHaveBeenLastCalledWith(77, TODAY, {}, []);
      });
      await within(dialog).findByText(/問屋 A 伝票の日付/);
      expect(within(dialog).getByLabelText(IN_YEAR)).not.toBeChecked();
      expect(within(dialog).queryByText(CLAMP_TITLE)).toBeNull();
    });

    it("T12 REQ-205: next_year_changed の拒否は code で見分けて同じ窓で読み直し、成功まで確定できず、残る明細の選択を残す", async () => {
      mockGetActive.mockResolvedValue(ok(activeStocktake()));
      // 文言は BIZ の文と違うものにする（文言で分岐していないことを確かめる）
      mockComplete.mockResolvedValueOnce(nextYearChanged("合成の拒否の文"));
      // 拒否の後の読み直しでは、明細 32 が無くなり 33 が増えている。その応答は手で決着させる
      const reread = deferred();
      // 読み直しを呼んだ時点（拒否の後の描画が済んだ所）の「確定する」が押せるか
      const enabledAtReread: boolean[] = [];
      mockPreviewNextYear.mockImplementation(() => {
        if (mockComplete.mock.calls.length === 0) {
          return Promise.resolve(
            ok(
              nextYear({
                candidates: [
                  candidate(),
                  candidate({ receiving_item_id: 32, product_name: "消える糸" }),
                ],
              }),
            ),
          );
        }
        enabledAtReread.push(
          !screen.getByRole("button", { name: "確定する" }).hasAttribute("disabled"),
        );
        return reread.promise;
      });
      await renderPage();
      const user = userEvent.setup();
      let dialog = await openDialog(user);
      await chooseBaseDate(user);
      for (const box of within(dialog).getAllByLabelText(IN_YEAR)) {
        await user.click(box);
      }
      await waitFor(() => {
        expect(mockPreviewNextYear).toHaveBeenLastCalledWith(77, TODAY, {}, [31, 32]);
      });
      await nextYearSettled();
      const callsBefore = mockPreviewNextYear.mock.calls.length;
      await user.click(confirmButton(dialog));

      // 同じ窓に BIZ の文が出て、一覧を読み直す（完了の拒否の一覧には行かない）。前の一覧では確定できない
      dialog = await screen.findByRole("alertdialog");
      expect(await within(dialog).findByText("合成の拒否の文")).toBeInTheDocument();
      expect(confirmButton(dialog)).toBeDisabled();
      expect(within(dialog).getByRole("button", { name: "キャンセル" })).toBeEnabled();
      await waitFor(() => {
        expect(enabledAtReread.length).toBeGreaterThan(0);
      });
      expect(enabledAtReread).not.toContain(true);
      expect(confirmButton(dialog)).toBeDisabled();
      reread.settle(
        ok(
          nextYear({
            candidates: [
              candidate(),
              candidate({ receiving_item_id: 33, product_name: "増えた糸" }),
            ],
          }),
        ),
      );
      expect(await within(dialog).findByText(/増えた糸/)).toBeInTheDocument();
      expect(confirmButton(dialog)).toBeEnabled();
      expect(mockPreviewNextYear.mock.calls.length).toBeGreaterThan(callsBefore);
      expect(screen.queryByRole("region", { name: "棚卸しを確定できない理由" })).toBeNull();
      const [kept, added] = within(dialog).getAllByLabelText(IN_YEAR);
      expect(kept).toBeChecked();
      expect(added).not.toBeChecked();

      // 無くなった明細の選択は送らない
      await user.click(confirmButton(dialog));
      await waitFor(() => {
        expect(mockComplete).toHaveBeenLastCalledWith(
          77,
          TODAY,
          {},
          [
            { receiving_item_id: 31, in_year: true },
            { receiving_item_id: 33, in_year: false },
          ],
          [],
          true,
        );
      });
      expect(await screen.findByText(`基準日: ${TODAY}`)).toBeInTheDocument();
    });

    it("T12 REQ-205: 画面を離れて戻ると基準日と選択は残らず、読取りは空の選択で呼ばれる", async () => {
      mockGetActive.mockResolvedValue(ok(activeStocktake()));
      mockPreviewNextYear.mockResolvedValue(ok(nextYear({ candidates: [candidate()] })));
      const first = await renderPage();
      const user = userEvent.setup();
      let dialog = await openDialog(user);
      await chooseBaseDate(user);
      await user.click(within(dialog).getByLabelText(IN_YEAR));
      await waitFor(() => {
        expect(mockPreviewNextYear).toHaveBeenLastCalledWith(77, TODAY, {}, [31]);
      });
      // 入庫記録 #ID のリンクで移って戻る（page の state は残らない）
      first.unmount();
      await renderPage();
      dialog = await openDialog(user);
      expect(within(dialog).getByLabelText(BASE_LABEL)).toHaveValue("");
      await chooseBaseDate(user);
      expect(mockPreviewNextYear).toHaveBeenLastCalledWith(77, TODAY, {}, []);
      expect(within(dialog).getByLabelText(IN_YEAR)).not.toBeChecked();
    });
  });

  // ---- 確定の応答は確認の窓で受ける（packet 2026-12-02-stocktake-blocked-dialog、73 §73.7、TD-1002・TD-1003・TD-1006） ----

  const BLOCKED_TITLE = "棚卸しを確定できません";
  const PANEL_HEADING = "棚卸しを確定できません。次の理由を片付けてください";
  const CLOSE_HINT = "閉じた後、画面の「棚卸しを確定できない理由」で片付けてください";

  function panelHeading() {
    const panel = screen.getByRole("region", { name: "棚卸しを確定できない理由" });
    return within(panel).getByRole("heading", { name: PANEL_HEADING });
  }

  it("T10-B1 画面で片付ける理由の拒否は窓を「棚卸しを確定できません」に替え、「閉じる」でも Esc でも閉じた後の focus は欄の見出し", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    const reasons = [
      target("P-002", "青い糸", "uncounted"),
      target("P-003", "白い糸", "settlement_pending"),
    ];
    mockComplete.mockResolvedValueOnce(blocked(reasons)).mockResolvedValueOnce(blocked(reasons));
    await renderPage();
    const user = userEvent.setup();

    let dialog = await openDialog(user);
    await chooseBaseDate(user);
    await user.click(within(dialog).getByRole("button", { name: "確定する" }));
    const close = await within(dialog).findByRole("button", { name: "閉じる" });
    expect(screen.getByRole("alertdialog")).toBe(dialog);
    expect(within(dialog).getByRole("heading", { name: BLOCKED_TITLE })).toBeInTheDocument();
    expect(within(dialog).getByText("まだ数えていない（1件）")).toBeInTheDocument();
    // 精算の group は商品の数を添えない（精算の本数に読めるため。TD-1007）
    expect(within(dialog).getByText("取り込んでいない精算がある")).toBeInTheDocument();
    expect(within(dialog).getByText(CLOSE_HINT)).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "確定する" })).toBeNull();
    expect(within(dialog).queryByRole("button", { name: "キャンセル" })).toBeNull();
    await waitFor(() => {
      expect(close).toHaveFocus();
    });
    await user.click(close);
    await waitFor(() => {
      expect(screen.queryByRole("alertdialog")).toBeNull();
    });
    expect(panelHeading()).toHaveFocus();

    // Esc も「閉じる」と同じ結果（TD-1006）
    dialog = await openDialog(user);
    await user.click(within(dialog).getByRole("button", { name: "確定する" }));
    await within(dialog).findByRole("button", { name: "閉じる" });
    await user.keyboard("{Escape}");
    await waitFor(() => {
      expect(screen.queryByRole("alertdialog")).toBeNull();
    });
    expect(panelHeading()).toBeVisible();
    expect(panelHeading()).toHaveFocus();
  });

  it("T10-B2 送信中は窓が開いたまま「確定しています」を出し、Esc・外側のクリック・「キャンセル」・入庫記録のリンクで離れず、成功で窓が閉じて結果画面へ", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    // 問屋を選んでいない入庫（窓に入庫記録 #ID のリンクが出る）
    mockPreviewNextYear.mockResolvedValue(
      ok(
        nextYear({
          unassigned: [
            {
              receiving_record_id: 12,
              receiving_date: "2026-09-29",
              items: [
                { product_code: "P-001", product_name: "赤い糸", quantity: 2, stock_unit: "pcs" },
              ],
            },
          ],
        }),
      ),
    );
    let resolveComplete: (
      value: Awaited<ReturnType<typeof commands.completeStocktake>>,
    ) => void = () => undefined;
    mockComplete.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          resolveComplete = resolve;
        }),
    );
    const onSearchChange = vi.fn();
    renderWithClient(
      <StocktakePage
        search={{}}
        onSearchChange={onSearchChange}
        renderReceivingRecordLink={(recordId) => (
          <a href={`/inventory/receiving/records/${String(recordId)}`}>入庫記録 #{recordId}</a>
        )}
      />,
    );
    const user = userEvent.setup();

    const dialog = await openDialog(user);
    await chooseBaseDate(user);
    expect(within(dialog).getByRole("link", { name: "入庫記録 #12" })).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "確定する" }));
    expect(await within(dialog).findByText("確定しています")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "確定する" })).toBeDisabled();
    // 送信中は番号を文字で出し、リンクで入庫の詳細へ離れられない（応答を同じ窓で受ける。73 §73.7 の 3）
    expect(within(dialog).queryByRole("link")).toBeNull();
    expect(within(dialog).getByText(/入庫記録 #12/)).toBeInTheDocument();
    const cancel = within(dialog).getByRole("button", { name: "キャンセル" });
    expect(cancel).toBeDisabled();
    await user.click(cancel);
    await user.keyboard("{Escape}");
    fireEvent.pointerDown(document.body);
    expect(screen.getByRole("alertdialog")).toBe(dialog);

    resolveComplete(ok({ total_cost: 2500, total_items: 2, integrity_result: null }));
    expect(await screen.findByRole("heading", { name: "棚卸し結果" })).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("T10-B3 初期在庫だけの拒否は同じ窓に「確定できませんでした」と問いを出し、選んで押すと送られ、基準日を変えると外れ、「キャンセル」の後の focus は欄の見出し", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockComplete
      .mockResolvedValueOnce(
        blocked([target("P-009", "今日登録した糸", "initial_stock_after_base_date")]),
      )
      .mockResolvedValueOnce(
        blocked([target("P-010", "あとで登録した糸", "initial_stock_after_base_date")]),
      )
      .mockResolvedValueOnce(
        blocked([target("P-011", "今日の糸", "initial_stock_after_base_date")]),
      );
    await renderPage();
    const user = userEvent.setup();

    const dialog = await openDialog(user);
    fireEvent.change(within(dialog).getByLabelText(BASE_LABEL), { target: { value: YESTERDAY } });
    await user.click(within(dialog).getByRole("checkbox"));
    await user.click(within(dialog).getByRole("button", { name: "確定する" }));

    // 窓は閉じず、題は確認の窓のまま、問いの上に destructive の知らせが出る
    const notice = (await within(dialog).findByText("確定できませんでした")).closest(
      '[data-slot="alert"]',
    );
    expect(notice).toHaveAttribute("data-variant", "destructive");
    // 三角 icon は部品が描く 1 つだけ（catalog ⑥）
    expect(notice?.querySelectorAll("svg")).toHaveLength(1);
    expect(
      within(dialog).getByText("下の商品を選んでから、もう一度「確定する」を押してください"),
    ).toBeInTheDocument();
    expect(screen.getByRole("alertdialog")).toBe(dialog);
    expect(within(dialog).getByRole("heading", { name: "棚卸しの確定" })).toBeInTheDocument();
    expect(within(dialog).queryByRole("heading", { name: BLOCKED_TITLE })).toBeNull();
    const confirm = within(dialog).getByRole("button", { name: "確定する" });
    expect(confirm).toBeDisabled();
    await user.click(
      within(
        within(dialog).getByRole("radiogroup", { name: "今日登録した糸（P-009）" }),
      ).getByLabelText("基準日の後に届いた（外す）"),
    );
    await user.click(confirm);
    await waitFor(() => {
      expect(mockComplete).toHaveBeenLastCalledWith(
        77,
        YESTERDAY,
        { "P-009": false },
        [],
        [],
        true,
      );
    });

    // 次の品が問われても前の答えは残る。基準日を変えると知らせと問いが消え、確認の窓の中身に戻る
    await within(dialog).findByRole("radiogroup", { name: "あとで登録した糸（P-010）" });
    expect(within(dialog).getByText("確定できませんでした")).toBeInTheDocument();
    fireEvent.change(within(dialog).getByLabelText(BASE_LABEL), { target: { value: TODAY } });
    expect(within(dialog).queryByText("確定できませんでした")).toBeNull();
    expect(within(dialog).queryByRole("radiogroup")).toBeNull();
    expect(within(dialog).getByRole("checkbox")).not.toBeChecked();
    await user.click(within(dialog).getByRole("checkbox"));
    await user.click(within(dialog).getByRole("button", { name: "確定する" }));
    await waitFor(() => {
      expect(mockComplete).toHaveBeenLastCalledWith(77, TODAY, {}, [], [], true);
    });

    // 「キャンセル」で閉じると欄に初期在庫の理由が出て、focus は欄の見出し
    await within(dialog).findByRole("radiogroup", { name: "今日の糸（P-011）" });
    await user.click(within(dialog).getByRole("button", { name: "キャンセル" }));
    await waitFor(() => {
      expect(screen.queryByRole("alertdialog")).toBeNull();
    });
    expect(panelHeading()).toHaveFocus();
    expect(
      within(screen.getByRole("region", { name: "棚卸しを確定できない理由" })).getByRole("group", {
        name: "基準日の後に登録した初期在庫",
      }),
    ).toBeInTheDocument();
  });

  const pendingToday: Parameters<typeof blocked>[1] = {
    missing: [],
    on_or_after: TODAY,
    before: null,
  };

  it.each([
    [
      "(a) 数え直し・未計数と初期在庫が混ざった拒否",
      [
        target("P-001", "赤い糸", "recheck"),
        target("P-002", "青い糸", "uncounted"),
        target("P-009", "今日登録した糸", "initial_stock_after_base_date"),
      ],
      null,
      ["数え直しが必要（1件）", "まだ数えていない（1件）", "基準日の後に登録した初期在庫（1件）"],
      true,
    ],
    ["(b) targets が空で精算の案内だけ", [], pendingToday, ["取り込んでいない精算がある"], false],
    [
      "(c) 商品に依らない精算の案内と初期在庫の品だけ",
      [target("P-009", "今日登録した糸", "initial_stock_after_base_date")],
      pendingToday,
      ["取り込んでいない精算がある", "基準日の後に登録した初期在庫（1件）"],
      true,
    ],
  ] as const)(
    "T10-B4 %s は「棚卸しを確定できません」に替わり、理由の group を全部出し、開き直すと初期在庫の問いが出る",
    async (_label, targets, settlementPending, groupLines, asksInitialStock) => {
      mockGetActive.mockResolvedValue(ok(activeStocktake()));
      mockComplete.mockResolvedValueOnce(blocked([...targets], settlementPending));
      await renderPage();
      const user = userEvent.setup();

      let dialog = await openDialog(user);
      await chooseBaseDate(user);
      await user.click(within(dialog).getByRole("button", { name: "確定する" }));
      expect(
        await within(dialog).findByRole("heading", { name: BLOCKED_TITLE }),
      ).toBeInTheDocument();
      for (const line of groupLines) {
        expect(within(dialog).getByText(line)).toBeInTheDocument();
      }
      await user.click(within(dialog).getByRole("button", { name: "閉じる" }));
      await waitFor(() => {
        expect(screen.queryByRole("alertdialog")).toBeNull();
      });

      dialog = await openDialog(user);
      if (asksInitialStock) {
        expect(
          within(dialog).getByRole("radiogroup", { name: "今日登録した糸（P-009）" }),
        ).toBeInTheDocument();
      } else {
        expect(within(dialog).queryByRole("radiogroup")).toBeNull();
      }
    },
  );

  it("T10-B5 「閉じる」の後に開き直すと題は「棚卸しの確定」で、基準日と確認は残る", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockComplete.mockResolvedValueOnce(blocked([target("P-002", "青い糸", "uncounted")]));
    await renderPage();
    const user = userEvent.setup();

    let dialog = await openDialog(user);
    fireEvent.change(within(dialog).getByLabelText(BASE_LABEL), { target: { value: YESTERDAY } });
    await user.click(within(dialog).getByRole("checkbox"));
    await user.click(within(dialog).getByRole("button", { name: "確定する" }));
    await user.click(await within(dialog).findByRole("button", { name: "閉じる" }));
    await waitFor(() => {
      expect(screen.queryByRole("alertdialog")).toBeNull();
    });

    dialog = await openDialog(user);
    expect(within(dialog).getByRole("heading", { name: "棚卸しの確定" })).toBeInTheDocument();
    expect(within(dialog).queryByRole("heading", { name: BLOCKED_TITLE })).toBeNull();
    expect(within(dialog).getByLabelText(BASE_LABEL)).toHaveValue(YESTERDAY);
    expect(within(dialog).getByRole("checkbox")).toBeChecked();
    expect(within(dialog).getByRole("button", { name: "確定する" })).toBeEnabled();
  });

  it("T10-B6 validation の失敗は応答まで窓を開いたまま待ち、応答で窓を閉じて上部の Alert を出す", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    let resolveComplete: (
      value: Awaited<ReturnType<typeof commands.completeStocktake>>,
    ) => void = () => undefined;
    mockComplete.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          resolveComplete = resolve;
        }),
    );
    await renderPage();
    const user = userEvent.setup();

    const dialog = await openDialog(user);
    await chooseBaseDate(user);
    await user.click(within(dialog).getByRole("button", { name: "確定する" }));
    expect(screen.getByRole("alertdialog")).toBe(dialog);

    resolveComplete(cmdError("validation", "合計金額が大きすぎます"));
    await waitFor(() => {
      expect(screen.queryByRole("alertdialog")).toBeNull();
    });
    const alert = screen.getByRole("alert");
    expect(within(alert).getByText("操作できませんでした")).toBeInTheDocument();
    expect(within(alert).getByText("合計金額が大きすぎます")).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "棚卸し結果" })).toBeNull();

    // 開き直すと lock は外れている（Final の closure round 2）
    const reopened = await openDialog(user);
    expect(within(reopened).queryByRole("status")).toBeNull();
    expect(within(reopened).getByRole("button", { name: "キャンセル" })).toBeEnabled();
    expect(within(reopened).getByRole("button", { name: "確定する" })).toBeEnabled();
  });

  it("T10-B7 「確定する」を同じ tick に 2 回押しても送るのは 1 回で、窓は開いたまま（73 §73.7 の 3、Final Review round 1）", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockComplete.mockImplementation(() => new Promise(() => undefined));
    await renderPage();
    const user = userEvent.setup();

    const dialog = await openDialog(user);
    await chooseBaseDate(user);
    const confirm = within(dialog).getByRole("button", { name: "確定する" });
    // 1 つの act の中で 2 回押す（間に描画を挟まない。state の disabled より先に再入の guard が要る）
    act(() => {
      confirm.click();
      confirm.click();
    });
    expect(await within(dialog).findByRole("status")).toHaveTextContent("確定しています");
    expect(mockComplete).toHaveBeenCalledTimes(1);
    expect(dialog).toHaveAttribute("data-state", "open");
    // 押したその場から「キャンセル」も Esc も効かない（Final の closure round 2）
    expect(within(dialog).getByRole("button", { name: "キャンセル" })).toBeDisabled();
    await user.keyboard("{Escape}");
    expect(dialog).toHaveAttribute("data-state", "open");
  });

  it.each([
    [
      "「キャンセル」",
      (dialog: HTMLElement) => {
        within(dialog).getByRole("button", { name: "キャンセル" }).click();
      },
    ],
    [
      "Esc",
      (dialog: HTMLElement) => {
        fireEvent.keyDown(dialog, { key: "Escape" });
      },
    ],
  ] as const)(
    "T10-B9 「確定する」の直後（描画を挟まず）に%sが届いても窓は応答まで残り、拒否なら「棚卸しを確定できません」を出す（73 §73.7 の 3、Final の closure round 2）",
    async (_label, dismiss) => {
      mockGetActive.mockResolvedValue(ok(activeStocktake()));
      let resolveComplete: (
        value: Awaited<ReturnType<typeof commands.completeStocktake>>,
      ) => void = () => undefined;
      mockComplete.mockImplementationOnce(
        () =>
          new Promise((resolve) => {
            resolveComplete = resolve;
          }),
      );
      await renderPage();
      const user = userEvent.setup();

      const dialog = await openDialog(user);
      await chooseBaseDate(user);
      act(() => {
        within(dialog).getByRole("button", { name: "確定する" }).click();
        dismiss(dialog);
      });
      expect(await within(dialog).findByRole("status")).toHaveTextContent("確定しています");
      expect(dialog).toHaveAttribute("data-state", "open");

      resolveComplete(blocked([target("P-002", "青い糸", "uncounted")]));
      expect(
        await within(dialog).findByRole("heading", { name: BLOCKED_TITLE }),
      ).toBeInTheDocument();
      expect(screen.getByRole("alertdialog")).toBe(dialog);
      expect(mockComplete).toHaveBeenCalledTimes(1);
    },
  );

  it("T10-B8 validation で窓が閉じる動きの間も「確定しています」と押せないままで、2 回目は送られない（73 §73.7 の 3、Final Review round 1）", async () => {
    // 閉じる動きを保留する（jsdom 系は animation を描かないので、窓の content だけ閉じた後に animation があると見せる）
    const realGetComputedStyle = window.getComputedStyle.bind(window);
    vi.spyOn(window, "getComputedStyle").mockImplementation((element, pseudo) => {
      const style = realGetComputedStyle(element, pseudo);
      if (!(element instanceof HTMLElement) || element.dataset.slot !== "alert-dialog-content") {
        return style;
      }
      return new Proxy(style, {
        get(target, prop) {
          if (prop === "animationName") return element.dataset.state === "closed" ? "exit" : "none";
          const value: unknown = Reflect.get(target, prop);
          return typeof value === "function" ? (value as () => unknown).bind(target) : value;
        },
      });
    });
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    let resolveComplete: (
      value: Awaited<ReturnType<typeof commands.completeStocktake>>,
    ) => void = () => undefined;
    mockComplete.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          resolveComplete = resolve;
        }),
    );
    await renderPage();
    const user = userEvent.setup();

    const dialog = await openDialog(user);
    await chooseBaseDate(user);
    await user.click(within(dialog).getByRole("button", { name: "確定する" }));
    expect(await within(dialog).findByRole("status")).toHaveTextContent("確定しています");

    resolveComplete(cmdError("validation", "合計金額が大きすぎます"));
    await waitFor(() => {
      expect(dialog).toHaveAttribute("data-state", "closed");
    });
    expect(await screen.findByText("合計金額が大きすぎます")).toBeInTheDocument();
    expect(dialog).toBeInTheDocument();
    expect(within(dialog).getByRole("status")).toHaveTextContent("確定しています");
    const fading = within(dialog).getByRole("button", { name: "確定する" });
    expect(fading).toBeDisabled();
    fireEvent.click(fading);
    await act(async () => {
      await Promise.resolve();
    });
    expect(mockComplete).toHaveBeenCalledTimes(1);
  });
});

// stocktake_select（73 UI-10-D2・D11・D12、§73.5・§73.8、35 §20.4）: 共有の元JAN は候補を選ぶまで数えず、取消は検索欄へ戻す。
// 指定済みの商品キーは番号として引かない
describe("stocktake_select REQ-205", () => {
  const SHARED = "4900000091011";
  const sharedCandidates = {
    kind: "candidates" as const,
    candidates: [
      { product_code: "L3S-BLUE", name: "合成 青", instore_code: "0200910100025" },
      { product_code: "L3S-RED", name: "合成 赤", instore_code: "0200910100018" },
    ],
  };

  it("stocktake_select REQ-205: a unique number goes straight to the quantity field", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockFindItem.mockResolvedValueOnce(
      found(stocktakeItem({ product_code: "L3S-OWN", name: "合成 固有の紙" })),
    );
    await renderPage();
    const user = userEvent.setup();
    await user.type(await screen.findByLabelText("商品を検索・スキャン"), "0200910200017{Enter}");
    expect(await screen.findByLabelText(/^実際の数/)).toBeInTheDocument();
    expect(mockFindItem).toHaveBeenCalledWith(77, { kind: "number", number: "0200910200017" });
    // 番号で当たれば、商品コードも品名も引かない（TD-1548 の後も今までどおり）
    expect(mockFindItem).toHaveBeenCalledTimes(1);
    expect(mockSearchProducts).not.toHaveBeenCalled();
  });

  it("stocktake_select REQ-205 (TD-1548): a product code that is neither a JAN nor an in-store code goes straight to the quantity field, without the candidate table", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockFindItem
      .mockResolvedValueOnce(notFound())
      .mockResolvedValueOnce(
        found(stocktakeItem({ product_code: "S-0001", name: "合成 商品コードの品" })),
      );
    // 同じ文字を含む別の品がある（品名の検索へ回れば候補の表になる）
    mockSearchProducts.mockResolvedValue(
      ok({
        items: [
          makeMockProductWithRelations({ product_code: "S-0001", name: "合成 商品コードの品" }),
          makeMockProductWithRelations({ product_code: "S-00011", name: "合成 S-0001 の仲間" }),
        ],
        total_count: 2,
        page: 1,
        per_page: 10,
      }),
    );
    await renderPage();
    const user = userEvent.setup();
    await user.type(await screen.findByLabelText("商品を検索・スキャン"), "S-0001{Enter}");

    expect(await screen.findByLabelText(/^実際の数/)).toBeInTheDocument();
    expect(mockFindItem).toHaveBeenNthCalledWith(1, 77, { kind: "number", number: "S-0001" });
    expect(mockFindItem).toHaveBeenNthCalledWith(2, 77, {
      kind: "product_code",
      product_code: "S-0001",
    });
    expect(mockSearchProducts).not.toHaveBeenCalled();
    expect(screen.queryByText("候補から商品を選んでください")).toBeNull();
  });

  it("stocktake_select REQ-205: a shared JAN lists candidates and counts only after choosing by product key", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockFindItem
      .mockResolvedValueOnce(ok(sharedCandidates))
      .mockResolvedValueOnce(found(stocktakeItem({ product_code: "L3S-RED", name: "合成 赤" })));
    await renderPage();
    const user = userEvent.setup();
    await user.type(await screen.findByLabelText("商品を検索・スキャン"), `${SHARED}{Enter}`);

    const list = await screen.findByLabelText("同じ元JAN の候補");
    expect(screen.queryByLabelText(/^実際の数/)).toBeNull();
    expect(within(list).getByRole("row", { name: /合成 青.*0200910100025/ })).toBeInTheDocument();
    await user.click(
      within(within(list).getByRole("row", { name: /合成 赤/ })).getByRole("button", {
        name: "選択",
      }),
    );

    expect(mockFindItem).toHaveBeenLastCalledWith(77, {
      kind: "product_code",
      product_code: "L3S-RED",
    });
    expect(await screen.findByLabelText(/^実際の数/)).toBeInTheDocument();
    expect(screen.queryByLabelText("同じ元JAN の候補")).toBeNull();
  });

  it("stocktake_select REQ-205: cancelling the candidates returns to an empty search field without saving, and the next scan looks up only the new number", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockFindItem
      .mockResolvedValueOnce(ok(sharedCandidates))
      .mockResolvedValueOnce(
        found(stocktakeItem({ product_code: "L3S-OWN", name: "合成 固有の紙" })),
      );
    await renderPage();
    const user = userEvent.setup();
    const search = await screen.findByLabelText("商品を検索・スキャン");
    await user.type(search, `${SHARED}{Enter}`);
    const list = await screen.findByLabelText("同じ元JAN の候補");
    await user.click(within(list).getByRole("button", { name: "取り消す" }));

    expect(screen.queryByLabelText("同じ元JAN の候補")).toBeNull();
    expect(screen.queryByLabelText(/^実際の数/)).toBeNull();
    await waitFor(() => {
      expect(search).toHaveFocus();
    });
    expect(search).toHaveValue("");
    expect(mockSave).not.toHaveBeenCalled();

    // 続けて固有の店内コードを読む（手で欄を消さずに次の品を数えられる）
    await user.keyboard("2401091020010{Enter}");
    expect(mockFindItem).toHaveBeenLastCalledWith(77, { kind: "number", number: "2401091020010" });
    expect(await screen.findByLabelText(/^実際の数/)).toBeInTheDocument();
  });

  it("stocktake_select REQ-205: a refused number shows the reason and the restore entry without a quantity field", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockFindItem.mockResolvedValueOnce(
      ok({
        kind: "refused" as const,
        issue: {
          product_code: "L3S-MIS",
          product_name: "合成 割当の合わない品",
          number: "0200910300014",
          counterpart: null,
          cause: "reservation_missing" as const,
        },
      }),
    );
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    renderWithRouter(
      <QueryClientProvider client={queryClient}>
        <StocktakePage search={{}} onSearchChange={vi.fn()} />
      </QueryClientProvider>,
      "/stocktake",
    );
    const user = userEvent.setup();
    await user.type(await screen.findByLabelText("商品を検索・スキャン"), "0200910300014{Enter}");

    const alert = await screen.findByRole("alert", { name: "割当の合わない番号" });
    expect(
      within(alert).getByText(
        "控えを戻した後の店内コードの割当が合いません。合成 割当の合わない品（商品コード L3S-MIS・番号 0200910300014）: 商品に番号はありますが、予約がありません",
      ),
    ).toBeInTheDocument();
    expect(within(alert).getByRole("link", { name: "復元の画面を開く" })).toHaveAttribute(
      "href",
      "/settings/backup",
    );
    expect(screen.queryByLabelText(/^実際の数/)).toBeNull();
    expect(mockSave).not.toHaveBeenCalled();
  });

  it("stocktake_select REQ-205: the previous item's quantity error does not stay for the chosen candidate", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockFindItem
      .mockResolvedValueOnce(found(baseStocktakeItem()))
      .mockResolvedValueOnce(ok(sharedCandidates))
      .mockResolvedValueOnce(found(stocktakeItem({ product_code: "L3S-BLUE", name: "合成 青" })));
    await renderPage();
    const user = userEvent.setup();
    const search = await screen.findByLabelText("商品を検索・スキャン");
    await user.type(search, "P-001{Enter}");
    const quantity = await screen.findByLabelText(/^実際の数/);
    await user.clear(quantity);
    await user.type(quantity, "-1{Enter}");
    expect(await screen.findByText("0以上の数値を入力してください")).toBeInTheDocument();

    await user.clear(search);
    await user.type(search, `${SHARED}{Enter}`);
    const list = await screen.findByLabelText("同じ元JAN の候補");
    await user.click(
      within(within(list).getByRole("row", { name: /合成 青/ })).getByRole("button", {
        name: "選択",
      }),
    );
    expect(await screen.findByText(/^L3S-BLUE \//)).toBeInTheDocument();
    expect(screen.queryByText("0以上の数値を入力してください")).toBeNull();
  });

  it("stocktake_select REQ-205: a direct link passes the product key, not a number", async () => {
    mockGetActive.mockResolvedValue(ok(activeStocktake()));
    mockFindItem.mockResolvedValue(
      found(stocktakeItem({ id: 505, product_code: "4900000000035", name: "番号に似たキー" })),
    );
    renderWithReturn({ product: "4900000000035", returnTo: "/products" });
    await waitFor(() => {
      expect(mockFindItem).toHaveBeenCalledWith(77, {
        kind: "product_code",
        product_code: "4900000000035",
      });
    });
    expect(mockFindItem).not.toHaveBeenCalledWith(77, expect.objectContaining({ kind: "number" }));
  });
});
