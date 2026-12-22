import { QueryClient, QueryClientProvider, QueryObserver } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactNode } from "react";
import { toast } from "sonner";
import { beforeEach, describe, expect, it, onTestFinished, vi } from "vitest";
import dateTimeSource from "./ReceivingPage.tsx?raw";

import {
  makeMockProductWithRelations,
  makeMockSupplier,
} from "@/features/products/lib/test-fixtures";
import { commands, type ReceivingDraft } from "@/lib/bindings";
import { createAppQueryClient } from "@/lib/query-client";
import { getLocalDateString } from "@/lib/request-helpers";
import { queryKeys } from "@/lib/query-keys";
import { newEntry } from "../products/lib/batch-entry";
import { d052InvalidationOracle, expectExactInvalidations } from "@/test/invalidation-oracle";
import { installDraftFixtures } from "./lib/draft-test-fixtures";
import { ReceivingPage } from "./ReceivingPage";

vi.mock("@/hooks/useUnsavedChangesWarning", () => ({
  useUnsavedChangesWarning: () => ({
    isBlocked: false,
    continueEditing: vi.fn(),
    discardAndProceed: vi.fn(),
  }),
}));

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
    const path =
      params === undefined
        ? to
        : Object.entries(params).reduce((path, [key, value]) => {
            return path.replace(`$${key}`, value);
          }, to);
    const query = search === undefined ? "" : `?${new URLSearchParams(search).toString()}`;
    const href = `${path}${query}`;
    return <a href={href}>{children}</a>;
  },
  useRouterState: ({ select }: { select: (state: { location: { href: string } }) => unknown }) =>
    select({ location: { href: "/inventory/receiving" } }),
}));

vi.mock("sonner", () => ({
  toast: { success: vi.fn(), error: vi.fn(), dismiss: vi.fn() },
}));

vi.mock("@/lib/bindings", () => ({
  commands: {
    listSuppliers: vi.fn(),
    listWholesalers: vi.fn(),
    createSupplier: vi.fn(),
    listReceivings: vi.fn(),
    searchProducts: vi.fn(),
    createReceiving: vi.fn(),
    listDepartments: vi.fn(),
    listReceivingDrafts: vi.fn(),
    lookupProductNumber: vi.fn(),
    saveReceivingDraft: vi.fn(),
    commitReceivingDraft: vi.fn(),
    setReceivingDraftDeleted: vi.fn(),
    getReceivingDraft: vi.fn(),
    getProduct: vi.fn(),
    reviseProductPrice: vi.fn(),
  },
}));

const mockListSuppliers = vi.mocked(commands.listSuppliers);
const mockListWholesalers = vi.mocked(commands.listWholesalers);
const mockListReceivings = vi.mocked(commands.listReceivings);
const mockSearchProducts = vi.mocked(commands.searchProducts);
const mockCreateReceiving = vi.mocked(commands.createReceiving);
const mockGetProduct = vi.mocked(commands.getProduct);
const mockReviseProductPrice = vi.mocked(commands.reviseProductPrice);
const mockScrollTo = vi.fn();

function renderWithClient(ui: ReactNode) {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false, gcTime: Number.POSITIVE_INFINITY } },
  });
  return {
    queryClient,
    ...render(<QueryClientProvider client={queryClient}>{ui}</QueryClientProvider>),
  };
}

function mockDefaultQueries() {
  mockListSuppliers.mockResolvedValue({
    status: "ok",
    data: [makeMockSupplier({ id: 1, name: "テスト商事" })],
  });
  mockListWholesalers.mockResolvedValue({
    status: "ok",
    data: [{ id: 5, name: "問屋 A", year_end_cutoff: "12-20" }],
  });
  mockListReceivings.mockResolvedValue({
    status: "ok",
    data: { items: [], total_count: 0, page: 1, per_page: 10 },
  });
}

function createDeferred<T>() {
  let resolve: (value: T) => void = () => {
    throw new Error("deferred promise is not initialized");
  };
  const promise = new Promise<T>((res) => {
    resolve = res;
  });
  return { promise, resolve };
}

async function addSingleProduct(user: ReturnType<typeof userEvent.setup>) {
  mockSearchProducts.mockResolvedValue({
    status: "ok",
    data: {
      items: [makeMockProductWithRelations({ product_code: "P-001", name: "はさみ" })],
      total_count: 1,
      page: 1,
      per_page: 10,
    },
  });

  await user.type(await screen.findByLabelText("入庫商品検索"), "P-001{enter}");
  expect(await screen.findByText("P-001")).toBeInTheDocument();
}

beforeEach(() => {
  installDraftFixtures();
  mockScrollTo.mockReset();
  vi.stubGlobal("scrollTo", mockScrollTo);
  mockListSuppliers.mockReset();
  mockListWholesalers.mockReset();
  mockListReceivings.mockReset();
  mockSearchProducts.mockReset();
  mockCreateReceiving.mockReset();
  mockGetProduct.mockReset();
  mockReviseProductPrice.mockReset();
  mockDefaultQueries();
});

describe("ReceivingPage (UI-02 / REQ-201)", () => {
  it("adds a single search result and returns focus to the search input", async () => {
    const user = userEvent.setup();
    renderWithClient(<ReceivingPage />);

    await addSingleProduct(user);

    expect(screen.getByText("はさみ")).toBeInTheDocument();
    await waitFor(() => {
      expect(screen.getByLabelText("入庫商品検索")).toHaveFocus();
    });
  });

  it("REQ-201 / UI-02-D7 / D-128: 明細の原価の列と欄の名に税抜を示す", async () => {
    const user = userEvent.setup();
    renderWithClient(<ReceivingPage />);

    await addSingleProduct(user);

    expect(screen.getByRole("columnheader", { name: "原価（税抜）" })).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "P-001 の原価（税抜）" })).toBeInTheDocument();
  });

  it("requires selection when product search returns multiple candidates", async () => {
    const user = userEvent.setup();
    mockSearchProducts.mockResolvedValue({
      status: "ok",
      data: {
        items: [
          makeMockProductWithRelations({ product_code: "P-001", name: "はさみ" }),
          makeMockProductWithRelations({ product_code: "P-002", name: "布" }),
        ],
        total_count: 2,
        page: 1,
        per_page: 10,
      },
    });

    renderWithClient(<ReceivingPage />);
    await user.type(await screen.findByLabelText("入庫商品検索"), "P{enter}");

    expect(await screen.findByText("候補から入庫する商品を選んでください")).toBeInTheDocument();
    expect(screen.queryByLabelText("P-001 の数量")).not.toBeInTheDocument();

    await user.click(screen.getAllByRole("button", { name: "入庫に追加" })[1]);

    expect(await screen.findByLabelText("P-002 の数量")).toBeInTheDocument();
  });

  it("shows product registration recovery when product search has no results", async () => {
    const user = userEvent.setup();
    mockSearchProducts.mockResolvedValue({
      status: "ok",
      data: { items: [], total_count: 0, page: 1, per_page: 10 },
    });

    renderWithClient(<ReceivingPage />);
    await user.type(await screen.findByLabelText("入庫商品検索"), "missing{enter}");

    expect(await screen.findByText("該当する商品がありません")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "＋ 新商品・別の色を追加" }));
    expect(await screen.findByLabelText("1行目の商品名（必須）")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "商品登録へ進む" })).not.toBeInTheDocument();
  });

  it("UI-02-D21: 未登録商品の入力でも以前の入庫行を残す", async () => {
    const user = userEvent.setup();
    renderWithClient(<ReceivingPage />);
    await addSingleProduct(user);
    mockSearchProducts.mockResolvedValue({
      status: "ok",
      data: { items: [], total_count: 0, page: 1, per_page: 10 },
    });

    await user.type(screen.getByLabelText("入庫商品検索"), "missing{enter}");

    await user.click(screen.getByRole("button", { name: "＋ 新商品・別の色を追加" }));
    expect(screen.getByLabelText("P-001 の数量")).toHaveValue("1");
    expect(screen.getByLabelText("1行目の商品名（必須）")).toBeInTheDocument();
    expect(mockCreateReceiving).not.toHaveBeenCalled();
  });

  it("allows no-supplier save when supplier options fail", async () => {
    const user = userEvent.setup();
    mockListSuppliers.mockResolvedValue({
      status: "error",
      error: {
        kind: "internal",
        message: "取引先取得失敗",
        field: null,
        error_id: null,
        stocktake_recovery: null,
      },
    });
    mockCreateReceiving.mockResolvedValue({
      status: "ok",
      data: {
        record_id: 10,
        created: true,
        idempotent_replay: false,
        stock_warnings: [],
        cost_diffs: [],
      },
    });

    renderWithClient(<ReceivingPage />);
    await addSingleProduct(user);
    await user.click(screen.getByRole("button", { name: "入庫を確定" }));

    await waitFor(() => {
      expect(mockCreateReceiving).toHaveBeenCalledWith(
        expect.objectContaining({ supplier_id: null }),
      );
    });
    expect(await screen.findByText("入庫を保存しました")).toBeInTheDocument();
  });

  it("UI-02-D3: selects supplier via picker and allows 指定なし", async () => {
    const user = userEvent.setup();
    mockCreateReceiving.mockResolvedValue({
      status: "ok",
      data: {
        record_id: 20,
        created: true,
        idempotent_replay: false,
        stock_warnings: [],
        cost_diffs: [],
      },
    });

    renderWithClient(<ReceivingPage />);
    await addSingleProduct(user);

    const supplierTrigger = await screen.findByLabelText("取引先");
    expect(supplierTrigger).toHaveAttribute("aria-haspopup", "dialog");
    expect(supplierTrigger.tagName).toBe("BUTTON");
    expect(supplierTrigger).toHaveTextContent("指定なし");

    await user.click(supplierTrigger);
    await user.click(await screen.findByRole("button", { name: "テスト商事" }));
    expect(supplierTrigger).toHaveTextContent("テスト商事");

    // P2-1: 実在取引先から「指定なし」へ解除する round-trip を保存前に確認する
    // （保存後は isFormLocked で trigger が disabled になるため、保存は 1 回だけ行う）。
    await user.click(supplierTrigger);
    await user.click(await screen.findByRole("button", { name: "指定なし" }));
    expect(supplierTrigger).toHaveTextContent("指定なし");

    await user.click(screen.getByRole("button", { name: "入庫を確定" }));
    await waitFor(() => {
      expect(mockCreateReceiving).toHaveBeenCalledWith(
        expect.objectContaining({ supplier_id: null }),
      );
    });
  });

  it("SC3b: 取引先pickerで実在取引先を選んだまま保存すると対応するnumberで保存される（P2-R2-2）", async () => {
    const user = userEvent.setup();
    mockCreateReceiving.mockResolvedValue({
      status: "ok",
      data: {
        record_id: 21,
        created: true,
        idempotent_replay: false,
        stock_warnings: [],
        cost_diffs: [],
      },
    });

    renderWithClient(<ReceivingPage />);
    await addSingleProduct(user);

    const supplierTrigger = await screen.findByLabelText("取引先");
    await user.click(supplierTrigger);
    await user.click(await screen.findByRole("button", { name: "テスト商事" }));
    expect(supplierTrigger).toHaveTextContent("テスト商事");

    await user.click(screen.getByRole("button", { name: "入庫を確定" }));
    await waitFor(() => {
      expect(mockCreateReceiving).toHaveBeenCalledWith(expect.objectContaining({ supplier_id: 1 }));
    });
  });

  it("successful submit shows result and invalidates receiving/product/inventory record queries", async () => {
    const user = userEvent.setup();
    mockCreateReceiving.mockResolvedValue({
      status: "ok",
      data: {
        record_id: 11,
        created: true,
        idempotent_replay: false,
        stock_warnings: ["P-001: 在庫がマイナスになりました（-1）"],
        cost_diffs: [],
      },
    });

    const { queryClient } = renderWithClient(<ReceivingPage />);
    const invalidateSpy = vi.spyOn(queryClient, "invalidateQueries");
    await addSingleProduct(user);
    await user.click(screen.getByRole("button", { name: "入庫を確定" }));

    await waitFor(() => {
      expect(mockScrollTo).toHaveBeenCalledWith({ top: 0, left: 0, behavior: "smooth" });
    });
    expect(await screen.findByText("記録ID")).toBeInTheDocument();
    expect(screen.getByText("11")).toBeInTheDocument();
    expect(screen.getByText("P-001: 在庫がマイナスになりました（-1）")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "詳細を見る" })).toHaveAttribute(
      "href",
      "/inventory/receiving/records/11?returnTo=%2Finventory%2Freceiving",
    );
    expect(screen.getByRole("button", { name: "入庫を確定" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "入庫を確定" }));
    expect(mockCreateReceiving).toHaveBeenCalledTimes(1);
    await waitFor(() => {
      expectExactInvalidations(invalidateSpy.mock.calls, d052InvalidationOracle.receiving());
    });
  });

  it("REQ-201 / UI-02-D20（T11）: 伝票の日付は直すまで届いた日に追い、問屋と一緒に要求に入る", async () => {
    const user = userEvent.setup();
    mockCreateReceiving.mockResolvedValue({
      status: "ok",
      data: {
        record_id: 12,
        created: true,
        idempotent_replay: false,
        stock_warnings: [],
        cost_diffs: [],
      },
    });
    renderWithClient(<ReceivingPage />);
    await addSingleProduct(user);
    const receivingDate = screen.getByLabelText("届いた日");
    const slipDate = screen.getByLabelText("伝票の日付");
    const wholesaler = screen.getByRole("combobox", { name: "問屋" });

    // 既定: 伝票の日付は届いた日、問屋は選ばない。届いた日を変えると追う
    expect(slipDate).toHaveValue((receivingDate as HTMLInputElement).value);
    expect(wholesaler).toHaveTextContent("選ばない");
    fireEvent.change(receivingDate, { target: { value: "2026-06-25" } });
    expect(slipDate).toHaveValue("2026-06-25");
    // 直した後は追わない
    fireEvent.change(slipDate, { target: { value: "2026-06-20" } });
    fireEvent.change(receivingDate, { target: { value: "2026-06-27" } });
    expect(slipDate).toHaveValue("2026-06-20");

    await user.click(wholesaler);
    await user.click(await screen.findByRole("option", { name: "問屋 A" }));
    await user.click(screen.getByRole("button", { name: "入庫を確定" }));
    await waitFor(() => {
      expect(mockCreateReceiving).toHaveBeenCalledWith(
        expect.objectContaining({
          receiving_date: "2026-06-27",
          slip_date: "2026-06-20",
          wholesaler_id: 5,
        }),
      );
    });
  });

  it("REQ-201 / UI-02-D20（T11）: 直していない伝票の日付と選んでいない問屋は null で送り、問屋の候補の失敗でも保存できる", async () => {
    const user = userEvent.setup();
    mockListWholesalers.mockResolvedValue({
      status: "error",
      error: {
        kind: "internal",
        message: "DBエラー",
        field: null,
        error_id: null,
        stocktake_recovery: null,
      },
    });
    mockCreateReceiving.mockResolvedValue({
      status: "ok",
      data: {
        record_id: 13,
        created: true,
        idempotent_replay: false,
        stock_warnings: [],
        cost_diffs: [],
      },
    });
    renderWithClient(<ReceivingPage />);
    await addSingleProduct(user);
    expect(await screen.findByText("問屋の候補を取得できませんでした")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "入庫を確定" }));
    await waitFor(() => {
      expect(mockCreateReceiving).toHaveBeenCalledWith(
        expect.objectContaining({ slip_date: null, wholesaler_id: null }),
      );
    });
  });

  it("REQ-201 / UI-02-D20（T11）: 届いた日より後の伝票の日付は、問屋を選んでいなくても保存の前に止まり、直すと消える", async () => {
    const user = userEvent.setup();
    renderWithClient(<ReceivingPage />);
    await addSingleProduct(user);
    fireEvent.change(screen.getByLabelText("届いた日"), { target: { value: "2026-06-25" } });
    const slipDate = screen.getByLabelText("伝票の日付");
    fireEvent.change(slipDate, { target: { value: "2026-06-26" } });
    await user.click(screen.getByRole("button", { name: "入庫を確定" }));

    expect(await screen.findByText("伝票の日付は届いた日より後にできません")).toBeInTheDocument();
    expect(slipDate).toHaveAttribute("aria-invalid", "true");
    expect(mockCreateReceiving).not.toHaveBeenCalled();
    // 入力は残り、直すと error が消える
    expect(screen.getByText("はさみ")).toBeInTheDocument();
    fireEvent.change(slipDate, { target: { value: "2026-06-25" } });
    expect(screen.queryByText("伝票の日付は届いた日より後にできません")).toBeNull();
  });

  it("REQ-201 / UI-02-D11（T11）: 最近の入庫に伝票の日付と問屋を出す（無い行は「届いた日と同じ」「—」）", async () => {
    const row = {
      supplier_id: null,
      supplier_name: null,
      note: "合成の備考",
      canceled_at: null,
    };
    mockListReceivings.mockResolvedValue({
      status: "ok",
      data: {
        items: [
          {
            ...row,
            id: 2,
            receiving_date: "2026-06-27",
            slip_date: "2026-06-20",
            wholesaler_name: "問屋 A",
            created_at: "2026-06-27T10:00:00",
          },
          {
            ...row,
            id: 1,
            receiving_date: "2026-06-25",
            slip_date: null,
            wholesaler_name: null,
            created_at: "2026-06-25T10:00:00",
          },
        ],
        total_count: 2,
        page: 1,
        per_page: 10,
      },
    });
    renderWithClient(<ReceivingPage />);
    const table = (await screen.findByRole("cell", { name: "問屋 A" })).closest(
      "table",
    ) as HTMLElement;
    expect(
      within(table)
        .getAllByRole("columnheader")
        .map((header) => header.textContent),
    ).toEqual(expect.arrayContaining(["届いた日", "伝票の日付", "問屋"]));
    const [, chosen, untouched] = within(table).getAllByRole("row");
    expect(within(chosen).getByText("2026-06-20")).toBeInTheDocument();
    expect(within(chosen).getByText("問屋 A")).toBeInTheDocument();
    expect(within(untouched).getByText("届いた日と同じ")).toBeInTheDocument();
    expect(within(untouched).getByText("—")).toBeInTheDocument();
  });

  // T2 (UI-02-D16): recent list returnTo contract.
  it("REQ-201/REQ-206: recent list exposes all-history and detail links", async () => {
    mockListReceivings.mockResolvedValue({
      status: "ok",
      data: {
        items: [
          {
            id: 11,
            receiving_date: "2026-06-27",
            slip_date: null,
            wholesaler_name: null,
            supplier_id: 1,
            supplier_name: "テスト商事",
            note: "午前便",
            created_at: "2026-06-27T09:00:00",
            canceled_at: null,
          },
        ],
        total_count: 1,
        page: 1,
        per_page: 5,
      },
    });

    renderWithClient(<ReceivingPage />);

    expect((await screen.findAllByText("テスト商事")).length).toBeGreaterThan(0);
    // ⑰ SC6 / UIDISP-D6: 記録日時セルの書体契約。
    expect(screen.getByRole("cell", { name: "2026-06-27 09:00:00" })).toHaveClass(
      "font-mono",
      "tabular-nums",
    );
    expect(screen.getByRole("link", { name: "すべての履歴を見る" })).toHaveAttribute(
      "href",
      "/inventory/records?recordType=receiving_record",
    );
    expect(screen.getByRole("link", { name: "詳細を見る" })).toHaveAttribute(
      "href",
      "/inventory/receiving/records/11?returnTo=%2Finventory%2Freceiving",
    );
  });

  it("REQ-201 clears row validation errors when an invalid row is removed and re-added", async () => {
    const user = userEvent.setup();
    renderWithClient(<ReceivingPage />);
    await addSingleProduct(user);

    fireEvent.change(screen.getByLabelText("P-001 の数量"), { target: { value: "0" } });
    await user.click(screen.getByRole("button", { name: "入庫を確定" }));

    expect(
      await screen.findByText("P-001: 数量は1以上の整数で入力してください"),
    ).toBeInTheDocument();
    expect(mockScrollTo).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: "P-001 を削除" }));
    await user.type(screen.getByLabelText("入庫商品検索"), "P-001{enter}");

    expect(
      screen.queryByText("P-001: 数量は1以上の整数で入力してください"),
    ).not.toBeInTheDocument();
    expect(screen.getByLabelText("P-001 の数量")).toHaveAttribute("aria-invalid", "false");
  });

  it("REQ-201 keeps validation errors for unchanged rows when another row changes", async () => {
    const user = userEvent.setup();
    mockSearchProducts
      .mockResolvedValueOnce({
        status: "ok",
        data: {
          items: [makeMockProductWithRelations({ product_code: "P-001", name: "はさみ" })],
          total_count: 1,
          page: 1,
          per_page: 10,
        },
      })
      .mockResolvedValueOnce({
        status: "ok",
        data: {
          items: [makeMockProductWithRelations({ product_code: "P-002", name: "布" })],
          total_count: 1,
          page: 1,
          per_page: 10,
        },
      });

    renderWithClient(<ReceivingPage />);
    await user.type(await screen.findByLabelText("入庫商品検索"), "P-001{enter}");
    await user.type(screen.getByLabelText("入庫商品検索"), "P-002{enter}");
    fireEvent.change(screen.getByLabelText("P-001 の数量"), { target: { value: "0" } });
    fireEvent.change(screen.getByLabelText("P-002 の数量"), { target: { value: "0" } });
    await user.click(screen.getByRole("button", { name: "入庫を確定" }));

    expect(
      await screen.findByText("P-001: 数量は1以上の整数で入力してください"),
    ).toBeInTheDocument();
    expect(screen.getByText("P-002: 数量は1以上の整数で入力してください")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "P-001 を削除" }));

    expect(
      screen.queryByText("P-001: 数量は1以上の整数で入力してください"),
    ).not.toBeInTheDocument();
    expect(screen.getByText("P-002: 数量は1以上の整数で入力してください")).toBeInTheDocument();
  });

  it("submit pending disables editing and hides back navigation action", async () => {
    const user = userEvent.setup();
    const deferred = createDeferred<{
      status: "ok";
      data: {
        record_id: number;
        created: boolean;
        idempotent_replay: boolean;
        stock_warnings: string[];
        cost_diffs: [];
      };
    }>();
    mockCreateReceiving.mockReturnValue(deferred.promise);

    renderWithClient(<ReceivingPage />);
    await addSingleProduct(user);
    mockSearchProducts.mockResolvedValue({
      status: "ok",
      data: {
        items: [
          makeMockProductWithRelations({ product_code: "P-002", name: "布" }),
          makeMockProductWithRelations({ product_code: "P-003", name: "糸" }),
        ],
        total_count: 2,
        page: 1,
        per_page: 10,
      },
    });
    await user.type(screen.getByLabelText("入庫商品検索"), "P{enter}");
    expect(await screen.findByText("候補から入庫する商品を選んでください")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "入庫を確定" }));

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "保存中..." })).toBeDisabled();
      expect(screen.getByRole("button", { name: "未保存の変更を戻す" })).toBeDisabled();
      expect(screen.getByLabelText("P-001 の数量")).toBeDisabled();
      for (const button of screen.getAllByRole("button", { name: "入庫に追加" })) {
        expect(button).toBeDisabled();
      }
      expect(screen.queryByRole("link", { name: "在庫照会へ戻る" })).not.toBeInTheDocument();
    });

    deferred.resolve({
      status: "ok",
      data: {
        record_id: 12,
        created: true,
        idempotent_replay: false,
        stock_warnings: [],
        cost_diffs: [],
      },
    });
    expect(await screen.findByText("入庫を保存しました")).toBeInTheDocument();
  });

  it("keeps the same idempotency key for same-content retry", async () => {
    const user = userEvent.setup();
    mockCreateReceiving
      .mockResolvedValueOnce({
        status: "error",
        error: {
          kind: "internal",
          message: "一時的なエラー",
          field: null,
          error_id: null,
          stocktake_recovery: null,
        },
      })
      .mockResolvedValueOnce({
        status: "ok",
        data: {
          record_id: 20,
          created: true,
          idempotent_replay: false,
          stock_warnings: [],
          cost_diffs: [],
        },
      });

    renderWithClient(<ReceivingPage />);
    await addSingleProduct(user);
    await user.click(screen.getByRole("button", { name: "入庫を確定" }));
    expect(
      await screen.findByText("一時的なエラー。詳細は診断ログに記録されています。"),
    ).toBeInTheDocument();
    await waitFor(() => {
      expect(mockScrollTo).toHaveBeenCalledWith({ top: 0, left: 0, behavior: "smooth" });
    });
    const firstKey = mockCreateReceiving.mock.calls[0][0].idempotency_key;

    await user.click(screen.getByRole("button", { name: "入庫を確定" }));

    await waitFor(() => {
      expect(mockCreateReceiving).toHaveBeenCalledTimes(2);
    });
    expect(mockCreateReceiving.mock.calls[1][0].idempotency_key).toBe(firstKey);
  });

  it("generates a new idempotency key when the form is edited after create failure", async () => {
    const user = userEvent.setup();
    mockCreateReceiving
      .mockResolvedValueOnce({
        status: "error",
        error: {
          kind: "internal",
          message: "一時的なエラー",
          field: null,
          error_id: null,
          stocktake_recovery: null,
        },
      })
      .mockResolvedValueOnce({
        status: "ok",
        data: {
          record_id: 21,
          created: true,
          idempotent_replay: false,
          stock_warnings: [],
          cost_diffs: [],
        },
      });

    renderWithClient(<ReceivingPage />);
    await addSingleProduct(user);
    await user.click(screen.getByRole("button", { name: "入庫を確定" }));
    expect(
      await screen.findByText("一時的なエラー。詳細は診断ログに記録されています。"),
    ).toBeInTheDocument();
    const firstKey = mockCreateReceiving.mock.calls[0][0].idempotency_key;

    await user.type(screen.getByLabelText("備考"), "納品書あり");
    await user.click(screen.getByRole("button", { name: "入庫を確定" }));

    await waitFor(() => {
      expect(mockCreateReceiving).toHaveBeenCalledTimes(2);
    });
    expect(mockCreateReceiving.mock.calls[1][0].idempotency_key).not.toBe(firstKey);
  });

  it("REQ-208 / 65 §65.5b（T12）: 直近の一覧は取り消した行だけに「取消済み」を文字で出す", async () => {
    mockListReceivings.mockResolvedValueOnce({
      status: "ok",
      data: {
        items: [
          {
            id: 2,
            supplier_id: null,
            supplier_name: null,
            receiving_date: "2026-11-18",
            slip_date: null,
            wholesaler_name: null,
            note: null,
            created_at: "2026-11-18T10:00:00",
            canceled_at: "2026-11-21T10:00:00",
          },
          {
            id: 1,
            supplier_id: null,
            supplier_name: null,
            receiving_date: "2026-11-17",
            slip_date: null,
            wholesaler_name: null,
            note: null,
            created_at: "2026-11-17T10:00:00",
            canceled_at: null,
          },
        ],
        total_count: 2,
        page: 1,
        per_page: 10,
      },
    });

    renderWithClient(<ReceivingPage />);

    const canceled = (await screen.findByText("2026-11-18")).closest("tr");
    const active = screen.getByText("2026-11-17").closest("tr");
    if (canceled === null || active === null) throw new Error("expected table rows");
    expect(within(canceled).getByText("取消済み")).toBeInTheDocument();
    expect(within(active).queryByText("取消済み")).not.toBeInTheDocument();
  });

  it("renders recent receiving success empty and error states", async () => {
    mockListReceivings.mockResolvedValueOnce({
      status: "ok",
      data: {
        items: [
          {
            id: 1,
            supplier_id: 1,
            supplier_name: "テスト商事",
            receiving_date: "2026-06-25",
            slip_date: null,
            wholesaler_name: null,
            note: "午前便",
            created_at: "2026-06-25T10:00:00",
            canceled_at: null,
          },
        ],
        total_count: 1,
        page: 1,
        per_page: 10,
      },
    });

    renderWithClient(<ReceivingPage />);
    expect(await screen.findByText("午前便")).toBeInTheDocument();
  });

  it("REQ-209 T5 / Matrix T1: 保存済み入庫と更新・見送りの影響を原価差分ダイアログで説明する", async () => {
    const user = userEvent.setup();
    mockCreateReceiving.mockResolvedValue({
      status: "ok",
      data: {
        record_id: 901,
        created: true,
        idempotent_replay: false,
        stock_warnings: [],
        cost_diffs: [
          {
            product_code: "P-901",
            product_name: "テスト毛糸",
            master_cost_price_centi: 50000,
            received_cost_price_centi: 50100,
          },
        ],
      },
    });

    renderWithClient(<ReceivingPage />);
    await addSingleProduct(user);
    await user.click(screen.getByRole("button", { name: "入庫を確定" }));

    const dialog = await screen.findByRole("dialog", { name: "入庫原価を確認してください" });
    expect(within(dialog).getByText(/入庫の記録は保存済みです/)).toBeInTheDocument();
    expect(
      within(dialog).getByText(/商品マスタの原価が今回の実原価に変わります/),
    ).toBeInTheDocument();
    expect(
      within(dialog).getByText(/入庫記録はそのまま残り、商品マスタの原価は変わりません/),
    ).toBeInTheDocument();
    expect(within(dialog).getByRole("heading", { name: "テスト毛糸" })).toBeInTheDocument();
    expect(within(dialog).getByText("商品コード")).toBeInTheDocument();
    expect(within(dialog).getByText("P-901")).toBeInTheDocument();
    expect(within(dialog).getByText("マスタ原価")).toBeInTheDocument();
    expect(within(dialog).getByText("¥500")).toBeInTheDocument();
    expect(within(dialog).getByText("今回の実原価")).toBeInTheDocument();
    expect(within(dialog).getByText("¥501")).toBeInTheDocument();
  });

  it("REQ-209 / DSR-16 Matrix T6: 複数の原価差分商品を一意の見出しで識別できる", async () => {
    const user = userEvent.setup();
    mockCreateReceiving.mockResolvedValue({
      status: "ok",
      data: {
        record_id: 902,
        created: true,
        idempotent_replay: false,
        stock_warnings: [],
        cost_diffs: [
          {
            product_code: "P-901",
            product_name: "テスト毛糸",
            master_cost_price_centi: 50000,
            received_cost_price_centi: 50100,
          },
          {
            product_code: "P-902",
            product_name: "テスト生地",
            master_cost_price_centi: 70000,
            received_cost_price_centi: 72000,
          },
        ],
      },
    });

    renderWithClient(<ReceivingPage />);
    await addSingleProduct(user);
    await user.click(screen.getByRole("button", { name: "入庫を確定" }));

    const dialog = await screen.findByRole("dialog", { name: "入庫原価を確認してください" });
    expect(within(dialog).getByRole("heading", { name: "テスト毛糸" })).toBeInTheDocument();
    expect(within(dialog).getByRole("heading", { name: "テスト生地" })).toBeInTheDocument();
  });

  it("REQ-209 T6: 原価差分が空または冪等再送ならダイアログを表示しない", async () => {
    const user = userEvent.setup();
    mockCreateReceiving.mockResolvedValueOnce({
      status: "ok",
      data: {
        record_id: 902,
        created: true,
        idempotent_replay: false,
        stock_warnings: [],
        cost_diffs: [],
      },
    });
    const first = renderWithClient(<ReceivingPage />);
    await addSingleProduct(user);
    await user.click(screen.getByRole("button", { name: "入庫を確定" }));
    expect(await screen.findByText("入庫を保存しました")).toBeInTheDocument();
    expect(
      screen.queryByRole("dialog", { name: "入庫原価を確認してください" }),
    ).not.toBeInTheDocument();
    first.unmount();

    mockCreateReceiving.mockResolvedValueOnce({
      status: "ok",
      data: {
        record_id: 902,
        created: false,
        idempotent_replay: true,
        stock_warnings: [],
        cost_diffs: [],
      },
    });
    renderWithClient(<ReceivingPage />);
    await addSingleProduct(user);
    await user.click(screen.getByRole("button", { name: "入庫を確定" }));
    expect(await screen.findByText("同じ内容の再送として処理済み")).toBeInTheDocument();
    expect(
      screen.queryByRole("dialog", { name: "入庫原価を確認してください" }),
    ).not.toBeInTheDocument();
  });

  it("Matrix C16 / UI-02-D7・D15: 原価 83.33 円の商品は欄が 83.33 で 8333 を送り、差分の dialog は ¥83.33・¥85 で 8500 に更新する", async () => {
    const user = userEvent.setup();
    mockSearchProducts.mockResolvedValue({
      status: "ok",
      data: {
        items: [
          makeMockProductWithRelations({
            product_code: "C16-A",
            name: "原価の小数",
            cost_price_centi: 8333,
          }),
        ],
        total_count: 1,
        page: 1,
        per_page: 10,
      },
    });
    mockCreateReceiving.mockResolvedValue({
      status: "ok",
      data: {
        record_id: 916,
        created: true,
        idempotent_replay: false,
        stock_warnings: [],
        cost_diffs: [
          {
            product_code: "C16-A",
            product_name: "原価の小数",
            master_cost_price_centi: 8333,
            received_cost_price_centi: 8500,
          },
        ],
      },
    });
    mockGetProduct.mockResolvedValue({
      status: "ok",
      data: makeMockProductWithRelations({ product_code: "C16-A", selling_price: 100 }),
    });
    mockReviseProductPrice.mockResolvedValue({
      status: "ok",
      data: {
        product_code: "C16-A",
        changed: true,
        plu_dirty_set: false,
        supplier_assigned: false,
      },
    });
    renderWithClient(<ReceivingPage />);
    await user.type(await screen.findByLabelText("入庫商品検索"), "C16-A{enter}");
    const cost = await screen.findByLabelText("C16-A の原価（税抜）");
    expect(cost).toHaveValue("83.33");
    expect(cost).toHaveAttribute("inputmode", "decimal");
    expect(cost).toHaveAccessibleDescription("0円以上、小数は2桁まで");
    await user.click(screen.getByRole("button", { name: "入庫を確定" }));
    await waitFor(() => {
      expect(mockCreateReceiving).toHaveBeenCalledTimes(1);
    });
    expect(mockCreateReceiving.mock.calls[0][0].items[0]?.cost_price_centi).toBe(8333);
    const dialog = await screen.findByRole("dialog", { name: "入庫原価を確認してください" });
    expect(within(dialog).getByText("¥83.33")).toBeInTheDocument();
    expect(within(dialog).getByText("¥85")).toBeInTheDocument();
    await user.click(
      within(dialog).getByRole("button", { name: "マスタ原価をこの実原価に更新する" }),
    );
    await waitFor(() => {
      expect(mockReviseProductPrice).toHaveBeenCalledWith({
        product_code: "C16-A",
        new_selling_price: 100,
        new_cost_price_centi: 8500,
        assign_supplier_id: null,
      });
    });
  });

  it("REQ-209 T7: 現売価を据え置いて入庫実原価へ商品単位で更新する", async () => {
    const user = userEvent.setup();
    mockCreateReceiving.mockResolvedValue({
      status: "ok",
      data: {
        record_id: 903,
        created: true,
        idempotent_replay: false,
        stock_warnings: [],
        cost_diffs: [
          {
            product_code: "P-901",
            product_name: "テスト毛糸",
            master_cost_price_centi: 50000,
            received_cost_price_centi: 50100,
          },
        ],
      },
    });
    mockGetProduct.mockResolvedValue({
      status: "ok",
      data: makeMockProductWithRelations({ product_code: "P-901", selling_price: 1200 }),
    });
    mockReviseProductPrice.mockResolvedValue({
      status: "ok",
      data: {
        product_code: "P-901",
        changed: true,
        plu_dirty_set: false,
        supplier_assigned: false,
      },
    });

    renderWithClient(<ReceivingPage />);
    await addSingleProduct(user);
    await user.click(screen.getByRole("button", { name: "入庫を確定" }));
    await user.click(
      await screen.findByRole("button", { name: "マスタ原価をこの実原価に更新する" }),
    );

    await waitFor(() => {
      expect(mockReviseProductPrice).toHaveBeenCalledWith({
        product_code: "P-901",
        new_selling_price: 1200,
        new_cost_price_centi: 50100,
        assign_supplier_id: null,
      });
    });
    expect(mockReviseProductPrice).toHaveBeenCalledTimes(1);
    expect(await screen.findByText("マスタ原価を更新しました")).toBeInTheDocument();
  });

  it("REQ-209 T8: 原価更新失敗を行内表示して再試行でき、入庫成功表示を維持する", async () => {
    const user = userEvent.setup();
    mockCreateReceiving.mockResolvedValue({
      status: "ok",
      data: {
        record_id: 904,
        created: true,
        idempotent_replay: false,
        stock_warnings: [],
        cost_diffs: [
          {
            product_code: "P-901",
            product_name: "テスト毛糸",
            master_cost_price_centi: 50000,
            received_cost_price_centi: 50100,
          },
        ],
      },
    });
    mockGetProduct.mockResolvedValue({
      status: "ok",
      data: makeMockProductWithRelations({ product_code: "P-901", selling_price: 1200 }),
    });
    mockReviseProductPrice
      .mockResolvedValueOnce({
        status: "error",
        error: {
          kind: "internal",
          message: "更新失敗",
          field: null,
          error_id: null,
          stocktake_recovery: null,
        },
      })
      .mockResolvedValueOnce({
        status: "ok",
        data: {
          product_code: "P-901",
          changed: true,
          plu_dirty_set: false,
          supplier_assigned: false,
        },
      });

    renderWithClient(<ReceivingPage />);
    await addSingleProduct(user);
    await user.click(screen.getByRole("button", { name: "入庫を確定" }));
    await user.click(
      await screen.findByRole("button", { name: "マスタ原価をこの実原価に更新する" }),
    );

    expect(await screen.findByText("マスタ原価の更新に失敗しました")).toBeInTheDocument();
    expect(screen.getByText("入庫を保存しました")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "再試行する" }));
    expect(await screen.findByText("マスタ原価を更新しました")).toBeInTheDocument();
    expect(mockReviseProductPrice).toHaveBeenCalledTimes(2);
  });

  it("REQ-209 T9: 見送りで閉じても更新や記録を行わず入庫成功表示を維持する", async () => {
    const user = userEvent.setup();
    mockCreateReceiving.mockResolvedValue({
      status: "ok",
      data: {
        record_id: 905,
        created: true,
        idempotent_replay: false,
        stock_warnings: [],
        cost_diffs: [
          {
            product_code: "P-901",
            product_name: "テスト毛糸",
            master_cost_price_centi: 50000,
            received_cost_price_centi: 50100,
          },
        ],
      },
    });

    renderWithClient(<ReceivingPage />);
    await addSingleProduct(user);
    await user.click(screen.getByRole("button", { name: "入庫を確定" }));
    await user.click(await screen.findByRole("button", { name: "見送って閉じる" }));

    expect(
      screen.queryByRole("dialog", { name: "入庫原価を確認してください" }),
    ).not.toBeInTheDocument();
    expect(screen.getByText("入庫を保存しました")).toBeInTheDocument();
    expect(mockGetProduct).not.toHaveBeenCalled();
    expect(mockReviseProductPrice).not.toHaveBeenCalled();
  });

  it("T4 (UI 表示磨き batch Scope 4): 原価更新の成功/失敗を role とテキストで判別できる success token 表示にする", async () => {
    const user = userEvent.setup();
    mockCreateReceiving.mockResolvedValue({
      status: "ok",
      data: {
        record_id: 906,
        created: true,
        idempotent_replay: false,
        stock_warnings: [],
        cost_diffs: [
          {
            product_code: "P-901",
            product_name: "テスト毛糸",
            master_cost_price_centi: 50000,
            received_cost_price_centi: 50100,
          },
          {
            product_code: "P-902",
            product_name: "テストボタン",
            master_cost_price_centi: 10000,
            received_cost_price_centi: 11000,
          },
        ],
      },
    });
    mockGetProduct.mockImplementation((productCode: string) =>
      Promise.resolve({
        status: "ok",
        data: makeMockProductWithRelations({ product_code: productCode, selling_price: 1200 }),
      }),
    );
    mockReviseProductPrice
      .mockResolvedValueOnce({
        status: "ok",
        data: {
          product_code: "P-901",
          changed: true,
          plu_dirty_set: false,
          supplier_assigned: false,
        },
      })
      .mockResolvedValueOnce({
        status: "error",
        error: {
          kind: "internal",
          message: "更新失敗",
          field: null,
          error_id: null,
          stocktake_recovery: null,
        },
      });

    renderWithClient(<ReceivingPage />);
    await addSingleProduct(user);
    await user.click(screen.getByRole("button", { name: "入庫を確定" }));

    const dialog = await screen.findByRole("dialog", { name: "入庫原価を確認してください" });
    const buttons = within(dialog).getAllByRole("button", {
      name: "マスタ原価をこの実原価に更新する",
    });
    expect(buttons).toHaveLength(2);
    await user.click(buttons[0]);
    await user.click(buttons[1]);

    await waitFor(() => {
      expect(within(dialog).getByRole("status")).toHaveTextContent("マスタ原価を更新しました");
    });
    // 色だけに依存しない判別（UI-02-D15）: role と日本語テキストの両方で成功/失敗を見分けられる。
    await waitFor(() => {
      expect(within(dialog).getByRole("alert")).toHaveTextContent("マスタ原価の更新に失敗しました");
    });
  });

  it("T5 (UI 表示磨き batch Scope 5): 原価更新成功後にマスタ原価表示が新値へ更新され、全行処理済みで閉じるボタン文言が変わる", async () => {
    const user = userEvent.setup();
    mockCreateReceiving.mockResolvedValue({
      status: "ok",
      data: {
        record_id: 907,
        created: true,
        idempotent_replay: false,
        stock_warnings: [],
        cost_diffs: [
          {
            product_code: "P-901",
            product_name: "テスト毛糸",
            master_cost_price_centi: 50000,
            received_cost_price_centi: 50100,
          },
        ],
      },
    });
    mockGetProduct.mockResolvedValue({
      status: "ok",
      data: makeMockProductWithRelations({ product_code: "P-901", selling_price: 1200 }),
    });
    mockReviseProductPrice.mockResolvedValue({
      status: "ok",
      data: {
        product_code: "P-901",
        changed: true,
        plu_dirty_set: false,
        supplier_assigned: false,
      },
    });

    renderWithClient(<ReceivingPage />);
    await addSingleProduct(user);
    await user.click(screen.getByRole("button", { name: "入庫を確定" }));

    const dialog = await screen.findByRole("dialog", { name: "入庫原価を確認してください" });
    function masterCostValue() {
      const label = within(dialog).getByText("マスタ原価");
      return label.parentElement?.querySelector("dd")?.textContent;
    }
    expect(masterCostValue()).toBe("¥500");
    // footer は未処理のうちは既存の「見送って閉じる」のまま。
    expect(within(dialog).getByRole("button", { name: "見送って閉じる" })).toBeInTheDocument();

    await user.click(
      within(dialog).getByRole("button", { name: "マスタ原価をこの実原価に更新する" }),
    );

    await waitFor(() => {
      expect(masterCostValue()).toBe("¥501");
    });
    // 61 §61.5 追記: 全行の更新完了後、footer 文言が状態対応（「閉じる」）に変わる。
    expect(within(dialog).getByRole("button", { name: "閉じる" })).toBeInTheDocument();
    expect(
      within(dialog).queryByRole("button", { name: "見送って閉じる" }),
    ).not.toBeInTheDocument();
  });

  it("T11 (owner L3 P1 — merge blocker): 原価差分ダイアログは外側クリック・Escape・×では閉じず、明示ボタンでのみ閉じる", async () => {
    const user = userEvent.setup();
    mockCreateReceiving.mockResolvedValue({
      status: "ok",
      data: {
        record_id: 908,
        created: true,
        idempotent_replay: false,
        stock_warnings: [],
        cost_diffs: [
          {
            product_code: "P-901",
            product_name: "テスト毛糸",
            master_cost_price_centi: 50000,
            received_cost_price_centi: 50100,
          },
        ],
      },
    });

    renderWithClient(<ReceivingPage />);
    await addSingleProduct(user);
    await user.click(screen.getByRole("button", { name: "入庫を確定" }));

    const dialog = await screen.findByRole("dialog", { name: "入庫原価を確認してください" });

    // 右上×（DialogPrimitive.Close、既定 showCloseButton）が render されないこと。
    expect(document.querySelector('[data-slot="dialog-close"]')).not.toBeInTheDocument();

    // overlay への pointer-down（dialog 外側クリック相当）で dialog が残ること。
    const overlay = document.querySelector('[data-slot="dialog-overlay"]');
    if (overlay === null) throw new Error("dialog-overlay not found");
    fireEvent.pointerDown(overlay);
    expect(screen.getByRole("dialog", { name: "入庫原価を確認してください" })).toBeInTheDocument();

    // Escape keydown で dialog が残ること。
    await user.keyboard("{Escape}");
    expect(screen.getByRole("dialog", { name: "入庫原価を確認してください" })).toBeInTheDocument();

    // 更新中は disabled・成功後は success 表示という既存契約は維持されている
    // （T4/T5 の回帰、ここでは disabled 状態の入口だけ再確認する）。
    expect(
      within(dialog).getByRole("button", { name: "マスタ原価をこの実原価に更新する" }),
    ).toBeEnabled();

    // footer の明示ボタン（「見送って閉じる」）でのみ閉じること。
    await user.click(within(dialog).getByRole("button", { name: "見送って閉じる" }));
    expect(
      screen.queryByRole("dialog", { name: "入庫原価を確認してください" }),
    ).not.toBeInTheDocument();
  });
});

describe("ReceivingPage native input tokens（Lane 5 SC4b）", () => {
  it("SC4b: 取引先triggerがbg-control-surfaceでbg-backgroundを持たない", async () => {
    renderWithClient(<ReceivingPage />);

    const supplier = await screen.findByLabelText("取引先");
    expect(supplier).toHaveClass("bg-control-surface");
    expect(supplier).not.toHaveClass("bg-background");
  });
});

it("⑮ SC3/SC14: 副題と直近件数の説明を表示する", () => {
  renderWithClient(<ReceivingPage />);
  expect(screen.getByText("届いた商品をまとめて入庫し、在庫へ反映します")).toBeInTheDocument();
  expect(screen.getByText("直近 10 件の入庫を新しい順に表示します。")).toBeInTheDocument();
});

it.each([
  [null, "—", undefined],
  ["", "—", undefined],
  ["   ", "—", undefined],
  [
    "長い備考を省略しても全文を確認できます。",
    "長い備考を省略しても全文を確認できます。",
    "長い備考を省略しても全文を確認できます。",
  ],
])("⑮ SC9: 入庫備考=%s の表示とtitle", async (note, expected, title) => {
  mockListReceivings.mockResolvedValue({
    status: "ok",
    data: {
      items: [
        {
          id: 1,
          receiving_date: "2026-09-08",
          slip_date: null,
          wholesaler_name: "合成の問屋",
          supplier_name: "取引先",
          supplier_id: 1,
          note,
          created_at: "2026-09-08T10:00:00",
          canceled_at: null,
        },
      ],
      total_count: 1,
      page: 1,
      per_page: 10,
    },
  });
  renderWithClient(<ReceivingPage />);
  const cell = await screen.findByText(expected);
  expect(cell).toHaveClass("truncate");
  if (title === undefined) expect(cell).not.toHaveAttribute("title");
  else expect(cell).toHaveAttribute("title", title);
});

it("⑰ SC6 / UIDISP-D6: 共有 formatDateTime を import しローカル定義を持たない", () => {
  expect(dateTimeSource).toMatch(
    /import\s*\{[^}]*\bformatDateTime\b[^}]*\}\s*from\s*"@\/lib\/date-time"/,
  );
  expect(dateTimeSource).not.toMatch(/function\s+(?:formatDateTime|formatCheckedAt)\s*\(/);
  expect(dateTimeSource).not.toContain("formatCheckedAt");
});

it("UI-02-D3: refetches suppliers after creating one from the picker", async () => {
  const created = makeMockSupplier({ id: 44, name: "追加取引先" });
  vi.mocked(commands.createSupplier).mockResolvedValue({ status: "ok", data: created });
  mockListSuppliers
    .mockResolvedValueOnce({ status: "ok", data: [] })
    .mockResolvedValue({ status: "ok", data: [created] });
  const user = userEvent.setup();
  renderWithClient(<ReceivingPage />);
  const trigger = screen.getByLabelText("取引先");
  await waitFor(() => {
    expect(trigger).toBeEnabled();
  });
  await user.click(trigger);
  await user.click(screen.getByRole("button", { name: "新しい取引先を追加" }));
  await user.type(screen.getByLabelText("取引先名"), created.name);
  await user.click(screen.getByRole("button", { name: "追加する" }));
  await waitFor(() => {
    expect(trigger).toHaveTextContent(created.name);
  });
  expect(mockListSuppliers).toHaveBeenCalledTimes(2);
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  expect(mockCreateReceiving).not.toHaveBeenCalled();
});

// REQ-201 / TD-1451: number は「1.」を保てない。単位別の入力モードと下限・桁の説明を確認。
it.each([
  ["m", { inputmode: "decimal", description: /0\.01.*小数.*2桁/ }],
  ["pcs", { inputmode: "numeric", description: /1以上の整数/ }],
] as const)("UI-02-D7: %s の商品の数量欄の属性", async (unit, expected) => {
  const user = userEvent.setup();
  mockSearchProducts.mockResolvedValue({
    status: "ok",
    data: {
      items: [
        makeMockProductWithRelations({
          product_code: "ATTR-001",
          name: "属性確認A",
          stock_unit: unit,
        }),
        makeMockProductWithRelations({ product_code: "ATTR-002", name: "属性確認B" }),
      ],
      total_count: 2,
      page: 1,
      per_page: 10,
    },
  });
  renderWithClient(<ReceivingPage />);
  await user.type(await screen.findByLabelText("入庫商品検索"), "属性{enter}");
  const candidate = (await screen.findByText("ATTR-001")).closest("tr");
  if (candidate === null) throw new Error("expected table structure");
  await user.click(within(candidate).getByRole("button", { name: "入庫に追加" }));
  const input = await screen.findByLabelText("ATTR-001 の数量");
  expect(input).toHaveValue("1");
  expect(input).toHaveAttribute("type", "text");
  expect(input.getAttribute("inputmode")).toBe(expected.inputmode);
  expect(input).toHaveAccessibleDescription(expected.description);
});

it("REQ-201 / UI-02-D21: 赤3→4→別の色だった→3、青は確定時だけ新規登録", async () => {
  const user = userEvent.setup();
  const red = makeMockProductWithRelations({
    product_code: "RED",
    jan_code: "01234565",
    name: "赤",
    stock_unit: "ball",
  });
  vi.mocked(commands.lookupProductNumber).mockResolvedValue({ status: "ok", data: [red] });
  vi.mocked(commands.commitReceivingDraft).mockResolvedValueOnce({
    status: "ok",
    data: {
      receipt: {
        record_id: 45,
        created: true,
        idempotent_replay: false,
        cost_diffs: [],
        stock_warnings: [],
      },
      products: {
        rows: [
          { row_id: "B", product_code: "BLUE", product_name: "青", instore_code: "2401000010026" },
        ],
        reassigned: [],
        warnings: [],
      },
    },
  });
  renderWithClient(<ReceivingPage />);
  const search = await screen.findByLabelText("入庫商品検索");
  await user.type(search, "01234565{enter}");
  const redQty = await screen.findByLabelText("RED の数量");
  fireEvent.change(redQty, { target: { value: "3" } });
  await user.type(search, "01234565{enter}");
  await waitFor(() => {
    expect(redQty).toHaveValue("4");
  });
  await user.click(screen.getByRole("button", { name: "別の色だった" }));
  expect(redQty).toHaveValue("3");
  expect(screen.getByLabelText("1行目の元JAN")).toHaveValue("01234565");
  await user.type(screen.getByLabelText("1行目の商品名（必須）"), "青");
  await user.type(screen.getByLabelText("1行目の売価（税込、必須）"), "500");
  await user.type(screen.getByLabelText("1行目の実原価（税抜、必須）"), "300");
  await user.type(screen.getByLabelText("1行目の今回入庫（必須）"), "3");
  expect(screen.queryByText("棚にある分を入力")).toBeNull();
  await user.click(screen.getByRole("button", { name: "明細に追加" }));
  expect(commands.commitReceivingDraft).not.toHaveBeenCalled();
  await user.type(search, "01234565{enter}");
  expect(await screen.findByText(/入力中.*青.*を開く/)).toBeInTheDocument();
  expect(redQty).toHaveValue("3");
  await user.click(screen.getByRole("button", { name: "入庫を確定" }));
  const confirm = await screen.findByRole("button", { name: "別の商品として登録して入庫" });
  act(() => {
    confirm.click();
    confirm.click();
  });
  await waitFor(() => {
    expect(commands.commitReceivingDraft).toHaveBeenCalledTimes(1);
  });
  expect(await screen.findByText("入庫を保存しました")).toBeInTheDocument();
  const saved = vi.mocked(commands.saveReceivingDraft).mock.calls;
  expect(saved[saved.length - 1][0].input.rows).toMatchObject([
    { product_code: "RED", quantity: "3", auto_numbers: ["01234565"] },
    {
      product_code: null,
      product_name: "青",
      auto_numbers: [],
      quantity: "3",
      new_product: { jan_code: "01234565", editing: false },
    },
  ]);
  expect(commands.commitReceivingDraft).toHaveBeenCalledWith(
    expect.objectContaining({ confirmations: [expect.objectContaining({ existing: ["RED"] })] }),
  );
  expect(mockCreateReceiving).not.toHaveBeenCalled();
});

it.each(["通常の確定", "確定直後の照合", "結果を再確認", "確定結果を見る"])(
  "UI-02-D12: 新商品の入庫（%s）で再取得が失敗しても全対象を一度だけ更新する",
  async (route) => {
    const user = userEvent.setup();
    const commit = vi.mocked(commands.commitReceivingDraft);
    const read = vi.mocked(commands.getReceivingDraft);
    const detail = vi.fn().mockResolvedValue({});
    function observeReceipt() {
      const { queryClient, unmount } = renderWithClient(<ReceivingPage />);
      const observer = new QueryObserver(queryClient, {
        queryKey: queryKeys.inventoryRecords.stocktakeDetail(1),
        initialData: {},
        staleTime: Infinity,
        queryFn: detail,
      });
      onTestFinished(observer.subscribe(vi.fn()));
      return { unmount, invalidate: vi.spyOn(queryClient, "invalidateQueries") };
    }
    let page = observeReceipt();
    await user.click(await screen.findByRole("button", { name: "＋ 新商品・別の色を追加" }));
    await user.type(screen.getByLabelText("1行目の商品名（必須）"), "青");
    await user.click(screen.getByRole("combobox", { name: "1行目の部門（必須）" }));
    await user.click(await screen.findByRole("option", { name: "毛糸" }));
    await user.click(screen.getByLabelText("1行目の番号なし"));
    await user.type(screen.getByLabelText("1行目の売価（税込、必須）"), "500");
    await user.type(screen.getByLabelText("1行目の実原価（税抜、必須）"), "300");
    await user.type(screen.getByLabelText("1行目の今回入庫（必須）"), "3");
    await user.click(screen.getByRole("button", { name: "明細に追加" }));
    await user.click(screen.getByRole("button", { name: "下書きを保存" }));
    await screen.findByText("下書き保存済み");
    const saves = vi.mocked(commands.saveReceivingDraft).mock.calls;
    const saved = saves[saves.length - 1][0];
    const result = {
      receipt: {
        record_id: 45,
        created: true,
        idempotent_replay: false,
        cost_diffs: [],
        stock_warnings: [],
      },
      products: {
        rows: [
          {
            row_id: saved.input.rows[0].row_id,
            product_code: "BLUE",
            product_name: "青",
            instore_code: "2401000010026",
          },
        ],
        reassigned: [],
        warnings: [],
      },
    };
    const confirmed = {
      ...saved,
      revision: saved.revision + 3,
      state: "committed",
      updated_at: "2026-12-15T09:00:00",
      pending: null,
      review_row_ids: null,
      result,
    };
    if (route === "通常の確定") commit.mockResolvedValueOnce({ status: "ok", data: result });
    else commit.mockRejectedValueOnce(new Error("確定応答なし"));
    const retry = route === "結果を再確認" || route === "確定結果を見る";
    if (retry) read.mockRejectedValueOnce(new Error("照合応答なし"));
    if (route !== "通常の確定")
      read.mockImplementationOnce(() =>
        Promise.resolve({
          status: "ok",
          data: { ...confirmed, committed_request: commit.mock.calls[0][0] },
        }),
      );
    expect(page.invalidate).not.toHaveBeenCalled();
    if (route !== "確定結果を見る")
      mockListReceivings.mockRejectedValueOnce(new Error("再取得失敗"));
    await user.click(screen.getByRole("button", { name: "入庫を確定" }));
    if (retry) {
      const retryButton = await screen.findByRole("button", { name: "結果を再確認" });
      expect(page.invalidate).not.toHaveBeenCalled();
      if (route === "結果を再確認") await user.click(retryButton);
      else {
        page.unmount();
        page = observeReceipt();
        vi.mocked(commands.listReceivingDrafts).mockResolvedValueOnce({
          status: "ok",
          data: [
            {
              ...confirmed,
              receiving_date: saved.input.receiving_date,
              wholesaler_id: null,
              names: ["青"],
              count: 1,
            },
          ],
        });
        await user.click(screen.getByRole("button", { name: "確定結果を見る" }));
        mockListReceivings.mockRejectedValueOnce(new Error("再取得失敗"));
        await user.click(await screen.findByRole("button", { name: "結果を開く" }));
      }
    }
    expect(await screen.findByText(/青.*販売番号 2401000010026/)).toBeVisible();
    const expected = [
      ...d052InvalidationOracle.receiving(),
      ...d052InvalidationOracle.productCreate(),
      ...d052InvalidationOracle.productCreateSharedJan(),
    ];
    expectExactInvalidations(page.invalidate.mock.calls, [
      ...new Map(expected.map((key) => [JSON.stringify(key), key])).values(),
    ]);
    expect(detail).toHaveBeenCalledTimes(1);
    await waitFor(() => {
      expect(toast.error).toHaveBeenCalledWith(
        route === "確定結果を見る"
          ? "確定時点の履歴です。一覧を開き直してください。"
          : "入庫済みです。一覧を開き直してください。",
      );
    });
    if (route === "確定結果を見る") {
      expect(screen.getByText("確定時点の入庫内容")).toBeVisible();
      expect(screen.getByText(/取消の有無は.*詳細を見る/)).toBeVisible();
      expect(screen.queryByText("入庫を保存しました")).toBeNull();
    } else expect(screen.getByText("入庫を保存しました")).toBeVisible();
    expect(screen.getByRole("button", { name: "入庫を確定" })).toBeDisabled();
    expect(commit).toHaveBeenCalledTimes(1);
  },
);

it("REQ-103 / UI-02-D4: 元JANの11件目も現役なら先頭を自動加算しない", async () => {
  const user = userEvent.setup();
  const matches = Array.from({ length: 11 }, (_, i) =>
    makeMockProductWithRelations({
      product_code: String(100 + i),
      jan_code: "01234565",
      name: "合成" + String(i),
      is_discontinued: i > 0 && i < 10,
    }),
  );
  vi.mocked(commands.lookupProductNumber).mockResolvedValueOnce({ status: "ok", data: matches });
  renderWithClient(<ReceivingPage />);
  await user.type(screen.getByLabelText("入庫商品検索"), "01234565{enter}");
  expect(await screen.findAllByRole("button", { name: "入庫に追加" })).toHaveLength(2);
  expect(screen.queryByLabelText("100 の数量")).toBeNull();
  expect(screen.getByText("合成10")).toBeVisible();
});

it("REQ-103 / D-191: 部分一致や廃番だけでは入庫に加算しない", async () => {
  const user = userEvent.setup();
  const item = makeMockProductWithRelations({
    name: "部分一致",
    product_code: "ABC",
    maker_code: "X01234565Z",
  });
  mockSearchProducts.mockResolvedValue({
    status: "ok",
    data: { items: [item], total_count: 1, page: 1, per_page: 10 },
  });
  renderWithClient(<ReceivingPage />);
  const search = await screen.findByLabelText("入庫商品検索");
  await user.type(search, "01234565{enter}");
  expect(await screen.findByRole("button", { name: "入庫に追加" })).toBeInTheDocument();
  expect(screen.queryByLabelText("ABC の数量")).toBeNull();
  await user.clear(search);
  await user.type(search, "AB{enter}");
  expect(await screen.findByRole("button", { name: "入庫に追加" })).toBeInTheDocument();
  expect(screen.queryByLabelText("ABC の数量")).toBeNull();
  for (const keyword of ["X012", "%", "_"]) {
    await user.clear(search);
    await user.type(search, keyword + "{enter}");
    expect(await screen.findByRole("button", { name: "入庫に追加" })).toBeInTheDocument();
    expect(screen.queryByLabelText("ABC の数量")).toBeNull();
  }
  vi.mocked(commands.lookupProductNumber).mockResolvedValue({
    status: "ok",
    data: [{ ...item, is_discontinued: true, jan_code: "01234565" }],
  });
  await user.clear(search);
  await user.type(search, "01234565{enter}");
  expect(await screen.findByText(/廃番のため/)).toBeInTheDocument();
  expect(screen.queryByLabelText("ABC の数量")).toBeNull();
});

it("REQ-201 / UI-02-D21: 確定応答を失ったら同じ伝票を照合し、確定済みなら送り直さない", async () => {
  const user = userEvent.setup();
  vi.mocked(commands.commitReceivingDraft).mockRejectedValueOnce(new Error("応答がありません"));
  vi.mocked(commands.getReceivingDraft).mockImplementationOnce((id) => {
    const calls = vi.mocked(commands.saveReceivingDraft).mock.calls;
    const original = calls[calls.length - 1][0];
    expect(id).toBe(original.draft_id);
    return Promise.resolve({
      status: "ok",
      data: {
        ...original,
        revision: 3,
        state: "committed",
        review_row_ids: null,
        updated_at: "2026-12-13T17:30:30",
        committed_request: vi.mocked(commands.commitReceivingDraft).mock.calls.slice(-1)[0]?.[0],
        pending: null,
        result: {
          receipt: {
            record_id: 30,
            created: true,
            idempotent_replay: false,
            stock_warnings: [],
            cost_diffs: [],
          },
          products: { rows: [], reassigned: [], warnings: [] },
        },
      },
    });
  });
  renderWithClient(<ReceivingPage />);
  await addSingleProduct(user);
  await user.click(screen.getByRole("button", { name: "入庫を確定" }));
  expect(await screen.findByText("入庫を保存しました")).toBeInTheDocument();
  expect(screen.getByText("再送結果")).toBeInTheDocument();
  expect(commands.commitReceivingDraft).toHaveBeenCalledTimes(1);
  expect(screen.getByRole("button", { name: "入庫を確定" })).toBeDisabled();
});

describe("REQ-201 / UI-02-D21: 数量と自動選択の再確認", () => {
  const jan = "01234565";
  const red = makeMockProductWithRelations({
    product_code: "RED",
    name: "布 赤",
    jan_code: jan,
    stock_unit: "m",
  });
  const blue = { ...red, product_code: "BLUE", name: "布 青" };
  const lookup = vi.mocked(commands.lookupProductNumber);
  const getDraft = vi.mocked(commands.getReceivingDraft);
  const save = vi.mocked(commands.saveReceivingDraft);
  const lastSaved = () => save.mock.calls[save.mock.calls.length - 1][0];
  const commit = vi.mocked(commands.commitReceivingDraft);
  const confirm = () => screen.getByRole("button", { name: "入庫を確定" });
  const search = () => screen.getByLabelText("入庫商品検索");
  const quantity = () => screen.getByLabelText("RED の数量");
  const chooseRed = "布 赤（RED）を選び直す";
  const line = {
    row_id: "original-red",
    product_code: "RED",
    product_name: "布 赤",
    stock_unit: "m" as const,
    quantity: "1.30",
    cost_price: "100",
    new_product: null,
    auto_numbers: [jan],
  };
  function draft(review_row_ids: string[] | null): ReceivingDraft {
    return {
      draft_id: "draft-A",
      revision: 5,
      state: "editing",
      updated_at: "2026-12-14T14:00:00",
      review_row_ids,
      pending: null,
      result: null,
      input: {
        receiving_date: "2026-12-14",
        slip_date: null,
        supplier_id: null,
        wholesaler_id: null,
        note: "",
        rows: [line],
      },
    };
  }
  async function resume(d: ReceivingDraft) {
    const user = userEvent.setup();
    vi.mocked(commands.listReceivingDrafts).mockResolvedValueOnce({
      status: "ok",
      data: [
        {
          draft_id: d.draft_id,
          revision: d.revision,
          state: d.state,
          updated_at: d.updated_at,
          receiving_date: d.input.receiving_date,
          wholesaler_id: null,
          names: ["布 赤"],
          count: d.input.rows.length,
        },
      ],
    });
    getDraft.mockResolvedValueOnce({ status: "ok", data: d });
    renderWithClient(<ReceivingPage />);
    await user.click(
      await screen.findByRole("button", { name: d.pending ? "確定待ちを確認" : "続きを開く" }),
    );
    return user;
  }
  beforeEach(() => {
    vi.clearAllMocks();
    lookup.mockResolvedValue({ status: "ok", data: [red] });
  });
  it("UI-02-D3 / UI-01b-D30: 再開した新商品の取引先が一覧にない場合は再選択まで確定しない", async () => {
    const d = draft([]);
    const entry = newEntry(undefined, jan, blue);
    d.input.rows = [
      {
        ...entry,
        product_name: blue.name,
        quantity: "1.25",
        cost_price: "300",
        new_product: {
          ...entry.new_product,
          supplier_id: 99,
          selling_price: "500",
          normal_cost: "300",
          editing: false,
        },
      },
    ];
    const user = await resume(d);
    await user.click(confirm());
    expect(await screen.findByText(/1行目.*取引先.*選び直し/)).toBeVisible();
    expect(commit).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "新商品を見直す" }));
    expect(screen.getByText("実原価（税抜、必須、1 m あたり）")).toBeVisible();
    expect(screen.getByText("通常原価（税抜、必須、1 m あたり）")).toBeVisible();
    await user.click(
      screen.getByLabelText("1行目のメーカー品番・取引先（取引先を確認できません）"),
    );
    await user.click(screen.getByRole("button", { name: "1行目の取引先 取引先を確認できません" }));
    const dialog = within(screen.getByRole("dialog"));
    expect(dialog.getByText("取引先を確認できません")).toBeVisible();
    expect(dialog.queryByText("選択中")).toBeNull();
    await user.click(dialog.getByRole("button", { name: "テスト商事" }));
    await user.click(screen.getByRole("button", { name: "明細に追加" }));
    await user.click(screen.getByRole("button", { name: "下書きを保存" }));
    await screen.findByText("下書き保存済み");
    expect(lastSaved().input.rows[0].new_product).toMatchObject({ supplier_id: 1, editing: false });
    expect(lastSaved().input.supplier_id).toBeNull();
  });

  it("UI-02-D3 / UI-01b-D8: 読込中・失敗を候補の消失と区別し、再試行で選択を復帰する", async () => {
    const d = draft([]);
    const entry = newEntry(undefined, jan, blue);
    entry.new_product.supplier_id = 1;
    d.input.rows = [entry];
    const wait = createDeferred<Awaited<ReturnType<typeof commands.listSuppliers>>>();
    mockListSuppliers.mockReturnValueOnce(wait.promise);
    const user = await resume(d);
    await user.click(screen.getByRole("button", { name: "明細に追加" }));
    expect(screen.getByText(/1行目の取引先を読み込んでいます/)).toBeVisible();
    wait.resolve({
      status: "error",
      error: {
        kind: "internal",
        message: "一覧取得失敗",
        error_id: null,
        field: null,
        stocktake_recovery: null,
      },
    });
    await screen.findByText("取引先を読み込めません。");
    await user.click(screen.getByRole("button", { name: "明細に追加" }));
    expect(
      screen.getByText(/1行目の取引先を確認できません。取引先の読み込みを再試行/),
    ).toBeVisible();
    await user.click(screen.getByRole("button", { name: "再試行" }));
    expect(await screen.findByText("メーカー品番・取引先（テスト商事）")).toBeVisible();
    expect(commit).not.toHaveBeenCalled();
  });

  it("REQ-201 / D-191: 入力途中の実原価を再開しても丸めず、直すまで確定しない", async () => {
    const d = draft([]);
    d.input.rows[0] = { ...line, cost_price: "83." };
    const user = await resume(d);
    const cost = screen.getByLabelText("RED の原価（税抜）");
    expect(cost).toHaveValue("83.");
    await user.click(confirm());
    expect(await screen.findByText(/原価は0以上で、小数は2桁まで/)).toBeVisible();
    expect(commit).not.toHaveBeenCalled();
    await user.type(cost, "33");
    expect(cost).toHaveValue("83.33");
  });

  it.each(["", "1.", "abc", "99999.99"])(
    "TD-1451: 数量「%s」を再開し再読取りしても変えず、直した後は加算する",
    async (text) => {
      const d = draft([]);
      d.input.rows[0] = { ...line, quantity: text };
      const user = await resume(d);
      expect(quantity()).toHaveValue(text);
      await user.type(search(), jan + "{enter}");
      expect(await screen.findByText(/RED.*数量.*直し/)).toBeInTheDocument();
      expect(quantity()).toHaveValue(text);
      expect(screen.queryByText("別の色だった")).toBeNull();
      expect(save).not.toHaveBeenCalled();
      fireEvent.change(quantity(), { target: { value: "1.25" } });
      await user.clear(search());
      await user.type(search(), jan + "{enter}");
      await waitFor(() => {
        expect(quantity()).toHaveValue("2.25");
      });
      expect(screen.getByText("別の色だった")).toBeEnabled();
    },
  );
  it.each(["", "1.", "abc", "99999.99"])(
    "TD-1451: 入力中の新商品の数量「%s」を残し、訂正を案内する",
    async (text) => {
      const d = draft([]);
      d.input.rows = [
        { ...newEntry(undefined, jan, blue), product_name: blue.name, quantity: text },
      ];
      lookup.mockResolvedValue({ status: "ok", data: [] });
      const user = await resume(d);
      await user.type(search(), jan + "{enter}");
      expect(await screen.findByText(/1行目.*数量.*直し/)).toBeInTheDocument();
      await user.click(screen.getByRole("button", { name: /入力中.*布 青.*を開く/ }));
      expect(screen.getByLabelText("1行目の今回入庫（必須）")).toHaveValue(text);
      expect(screen.queryByText("別の色だった")).toBeNull();
      expect(confirm()).toBeDisabled();
    },
  );

  it("TD-1451: 入力途中で番号の遅い応答や手動の選択が来ても、入力を保って下書きに保存する", async () => {
    const user = await resume(draft([]));
    const late = createDeferred<Awaited<ReturnType<typeof commands.lookupProductNumber>>>();
    lookup.mockReturnValueOnce(late.promise);
    await user.type(search(), jan + "{enter}");
    await waitFor(() => {
      expect(lookup).toHaveBeenCalledWith(jan);
    });
    fireEvent.change(quantity(), { target: { value: "1." } });
    late.resolve({ status: "ok", data: [red] });
    expect(await screen.findByText(/RED.*数量.*直し/)).toBeInTheDocument();
    expect(quantity()).toHaveValue("1.");
    lookup.mockResolvedValueOnce({ status: "ok", data: [red, blue] });
    await user.clear(search());
    await user.type(search(), jan + "{enter}");
    await user.click((await screen.findAllByRole("button", { name: "入庫に追加" }))[0]);
    expect(quantity()).toHaveValue("1.");
    expect(screen.getByText(/RED.*数量.*直し/)).toBeInTheDocument();
    expect(screen.queryByText("別の色だった")).toBeNull();
    await user.click(screen.getByRole("button", { name: "下書きを保存" }));
    await screen.findByText("下書き保存済み");
    expect(lastSaved().input.rows).toEqual([{ ...line, quantity: "1." }]);
  });

  it("TD-1452: 手で選んだ行の次の自動加算を戻し、根拠は元の手動選択、別色は空のまま", async () => {
    const user = userEvent.setup();
    lookup.mockResolvedValueOnce({ status: "ok", data: [red, blue] });
    renderWithClient(<ReceivingPage />);
    await user.type(search(), jan + "{enter}");
    await user.click((await screen.findAllByRole("button", { name: "入庫に追加" }))[0]);
    await user.type(search(), "０１２３４５６５{enter}");
    await user.click(screen.getByRole("button", { name: "下書きを保存" }));
    await screen.findByText("下書き保存済み");
    expect(lastSaved().input.rows[0]).toMatchObject({
      quantity: "2",
      auto_numbers: [jan],
    });
    await user.click(screen.getByRole("button", { name: "別の色だった" }));
    await user.click(screen.getByRole("button", { name: "下書きを保存" }));
    await screen.findByText("下書き保存済み");
    expect(lastSaved().input.rows).toMatchObject([
      { product_code: "RED", quantity: "1", auto_numbers: [] },
      { product_code: null, auto_numbers: [] },
    ]);
  });

  it("TD-1452: 同じ元JANを連続で読んで戻すと最初の根拠と数量が残る", async () => {
    const user = userEvent.setup();
    renderWithClient(<ReceivingPage />);
    await user.type(search(), jan + "{enter}");
    await screen.findByLabelText("RED の数量");
    await user.type(search(), jan + "{enter}");
    await waitFor(() => {
      expect(quantity()).toHaveValue("2");
    });
    await user.click(screen.getByRole("button", { name: "別の色だった" }));
    await user.click(screen.getByRole("button", { name: "下書きを保存" }));
    await screen.findByText("下書き保存済み");
    expect(lastSaved().input.rows[0]).toMatchObject({ quantity: "1", auto_numbers: [jan] });
  });
  it("TD-1452: 短い数字の商品コードでの最初の自動選択だけを、元JANの加算を戻した後も保つ", async () => {
    const user = userEvent.setup();
    lookup.mockResolvedValue({ status: "ok", data: [{ ...red, product_code: "0012" }] });
    renderWithClient(<ReceivingPage />);
    await user.type(search(), "００１２{enter}");
    await screen.findByLabelText("0012 の数量");
    await user.type(search(), jan + "{enter}");
    await user.click(screen.getByRole("button", { name: "下書きを保存" }));
    await screen.findByText("下書き保存済み");
    expect(lastSaved().input.rows[0].auto_numbers).toEqual(["0012", jan]);
    await user.click(screen.getByRole("button", { name: "別の色だった" }));
    await user.click(screen.getByRole("button", { name: "下書きを保存" }));
    await screen.findByText("下書き保存済み");
    expect(lastSaved().input.rows[0]).toMatchObject({ quantity: "1", auto_numbers: ["0012"] });
  });

  it("TD-1452: 再開で候補が増えた行だけ元の商品と現在の候補を示し、選び直しても加算しない", async () => {
    const d = draft([line.row_id]);
    const other = {
      ...line,
      row_id: "original-P",
      product_code: "P",
      product_name: "はさみ",
      auto_numbers: ["09999999"],
    };
    d.input.rows.push(other);
    lookup.mockResolvedValue({
      status: "ok",
      data: [red, blue, { ...blue, product_code: "OLD", name: "旧商品", is_discontinued: true }],
    });
    const user = await resume(d);
    expect(confirm()).toBeDisabled();
    expect(await screen.findByText(/01234565.*布 青.*BLUE/)).toBeInTheDocument();
    expect(screen.queryByText(/旧商品/)).toBeNull();
    expect(lookup).toHaveBeenCalledExactlyOnceWith(jan);
    await user.click(screen.getByRole("button", { name: chooseRed }));
    expect(quantity()).toHaveValue("1.30");
    expect(confirm()).toBeEnabled();
    await user.click(screen.getByRole("button", { name: "下書きを保存" }));
    await screen.findByText("下書き保存済み");
    expect(lastSaved()).toMatchObject({
      revision: 5,
      input: { rows: [{ ...line, auto_numbers: [] }, other] },
    });
    expect(commit).not.toHaveBeenCalled();
  });

  it("TD-1460 / TD-1452: 変更を戻したら元の番号を再確認する", async () => {
    const original = draft([line.row_id]);
    lookup.mockResolvedValue({ status: "ok", data: [red, blue] });
    const user = await resume(original);
    await user.click(await screen.findByRole("button", { name: chooseRed }));
    expect(confirm()).toBeEnabled();
    getDraft.mockResolvedValueOnce({ status: "ok", data: original });
    await user.click(screen.getByRole("button", { name: "未保存の変更を戻す" }));
    await user.click(screen.getByRole("button", { name: "変更を戻す" }));
    expect(await screen.findByRole("button", { name: chooseRed })).toBeEnabled();
    expect(confirm()).toBeDisabled();
    expect(save).not.toHaveBeenCalled();
  });
  it.each([0, 1])(
    "TD-1460: %i日前の下書きを再開した青の名前だけを消した空行で上書きしない",
    async (daysAgo) => {
      const d = draft([]);
      const day = new Date();
      day.setDate(day.getDate() - daysAgo);
      d.input.receiving_date = getLocalDateString(day);
      d.input.rows = [{ ...newEntry(), product_name: "青" }];
      const user = await resume(d);
      await user.clear(screen.getByLabelText("1行目の商品名（必須）"));
      expect(screen.queryByRole("button", { name: "下書きを保存" })).toBeNull();
      const arrival = screen.getByLabelText("届いた日");
      fireEvent.change(arrival, { target: { value: "" } });
      expect(screen.queryByRole("button", { name: "下書きを保存" })).toBeNull();
      fireEvent.change(screen.getByLabelText("備考"), { target: { value: "　 " } });
      expect(screen.queryByRole("button", { name: "下書きを保存" })).toBeNull();
      fireEvent.change(arrival, { target: { value: "2020-01-01" } });
      expect(screen.getByRole("button", { name: "下書きを保存" })).toBeEnabled();
      fireEvent.change(arrival, { target: { value: "" } });

      await user.click(screen.getByRole("button", { name: "入庫一覧に戻る" }));
      expect(screen.queryByRole("button", { name: "保存して移動" })).toBeNull();
      expect(save).not.toHaveBeenCalled();
    },
  );

  it("TD-1452: 照合失敗でも下書きを表示し、再取得後も候補を読めるまで選び直しや確定を止める", async () => {
    const user = await resume(draft(null));
    expect(quantity()).toHaveValue("1.30");
    expect(confirm()).toBeDisabled();
    getDraft.mockResolvedValueOnce({ status: "ok", data: draft([line.row_id]) });
    lookup
      .mockRejectedValueOnce(new Error("候補取得失敗"))
      .mockResolvedValueOnce({ status: "ok", data: [] });
    await user.click(screen.getByRole("button", { name: "番号の照合を再試行" }));
    const retry = await screen.findByRole("button", { name: "候補の取得を再試行" });
    expect(confirm()).toBeDisabled();
    expect(screen.queryByRole("button", { name: chooseRed })).toBeNull();
    await user.click(retry);
    expect(await screen.findByText(/01234565.*候補なし/)).toBeInTheDocument();
    expect(confirm()).toBeDisabled();
    await user.click(screen.getByRole("button", { name: chooseRed }));
    expect(quantity()).toHaveValue("1.30");
    expect(confirm()).toBeEnabled();
  });

  it("TD-1452: 確定直前の候補変化で新しい版を読み、選び直した行を再保存してから新しいキーで確定", async () => {
    const user = userEvent.setup();
    commit.mockRejectedValueOnce(new Error("候補が変わりました"));
    getDraft.mockImplementationOnce((id) => {
      const original = lastSaved();
      lookup.mockResolvedValue({ status: "ok", data: [red, blue] });
      return Promise.resolve({
        status: "ok",
        data: {
          ...draft([original.input.rows[0].row_id]),
          draft_id: id,
          input: original.input,
          revision: 3,
        },
      });
    });
    renderWithClient(<ReceivingPage />);
    await user.type(search(), jan + "{enter}");
    await screen.findByLabelText("RED の数量");
    await user.click(confirm());
    const select = await screen.findByRole("button", { name: chooseRed });
    expect(confirm()).toBeDisabled();
    expect(commit).toHaveBeenCalledTimes(1);
    expect(save.mock.calls[0][0].input.rows[0].auto_numbers).toEqual([jan]);
    await user.click(select);
    mockCreateReceiving.mockResolvedValueOnce({
      status: "ok",
      data: {
        record_id: 6,
        created: true,
        idempotent_replay: false,
        stock_warnings: [],
        cost_diffs: [],
      },
    });
    await user.click(confirm());
    await screen.findByText("入庫を保存しました");
    expect(lastSaved()).toMatchObject({
      revision: 3,
      input: { rows: [{ quantity: "1", auto_numbers: [] }] },
    });
    expect(commit.mock.calls[1][0].revision).toBe(4);
    expect(commit.mock.calls[1][0].idempotency_key).not.toBe(
      commit.mock.calls[0][0].idempotency_key,
    );
  });

  it("REQ-201 / UI-02-D21: 確定待ちのまま再送も削除もせず一覧へ戻れる", async () => {
    const d = draft(null);
    d.state = "pending";
    d.pending = { draft_id: d.draft_id, revision: 4, idempotency_key: "same", confirmations: [] };
    const user = await resume(d);
    await user.click(screen.getByRole("button", { name: "確定待ちのまま一覧へ戻る" }));
    expect(screen.queryByLabelText("RED の数量")).toBeNull();
    expect(commit).not.toHaveBeenCalled();
    expect(save).not.toHaveBeenCalled();
    expect(commands.setReceivingDraftDeleted).not.toHaveBeenCalled();
  });

  it("TD-1452: 待ち状態は候補を調べ直さず、元の要求だけを再送する", async () => {
    const d = draft(null);
    d.state = "pending";
    d.pending = { draft_id: d.draft_id, revision: 4, idempotency_key: "same", confirmations: [] };
    await resume(d);
    expect(confirm()).toBeDisabled();
    expect(quantity()).toBeDisabled();
    expect(screen.queryByText("番号の照合を再試行")).toBeNull();
    expect(lookup).not.toHaveBeenCalled();
    commit.mockResolvedValueOnce({
      status: "ok",
      data: {
        receipt: {
          record_id: 6,
          created: false,
          idempotent_replay: true,
          stock_warnings: [],
          cost_diffs: [],
        },
        products: { rows: [], reassigned: [], warnings: [] },
      },
    });
    const retry = screen.getByRole("button", { name: "同じ入庫の確定を再試行" });
    act(() => {
      retry.click();
      retry.click();
    });
    expect(await screen.findByText("入庫を保存しました")).toBeInTheDocument();
    expect(commit).toHaveBeenCalledExactlyOnceWith(d.pending);
    expect(save).not.toHaveBeenCalled();
  });

  it("TD-1452: 候補の遅れた応答を別の入庫に表示しない", async () => {
    const late = createDeferred<Awaited<ReturnType<typeof commands.lookupProductNumber>>>();
    lookup.mockReturnValueOnce(late.promise);
    const user = await resume(draft([line.row_id]));
    await waitFor(() => {
      expect(lookup).toHaveBeenCalledWith(jan);
    });
    expect(confirm()).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "入庫一覧に戻る" }));
    await addSingleProduct(user);
    await act(async () => {
      late.resolve({ status: "ok", data: [blue] });
      await late.promise;
    });
    expect(screen.queryByText(/布 青/)).toBeNull();
    expect(screen.queryByLabelText("RED の数量")).toBeNull();
    expect(confirm()).toBeEnabled();
  });

  it("TD-1452: 番号照合の再試行で古い版を読み込んでも最新の数量を失わず、確定を止める", async () => {
    const user = await resume(draft(null));
    fireEvent.change(quantity(), { target: { value: "2.5" } });
    await user.click(screen.getByRole("button", { name: "下書きを保存" }));
    await screen.findByText("下書き保存済み");
    getDraft.mockResolvedValueOnce({ status: "ok", data: draft([]) });
    await user.click(screen.getByRole("button", { name: "番号の照合を再試行" }));
    expect(quantity()).toHaveValue("2.5");
    expect(confirm()).toBeDisabled();
    expect(commit).not.toHaveBeenCalled();
  });
  it("TD-1452: 確定応答を失って古い版が返っても、送信した数量のまま照合を待つ", async () => {
    const user = await resume(draft([]));
    fireEvent.change(quantity(), { target: { value: "2.5" } });
    commit.mockRejectedValueOnce(new Error("応答なし"));
    getDraft.mockResolvedValueOnce({ status: "ok", data: draft([]) });
    await user.click(confirm());
    expect(await screen.findByRole("button", { name: "結果を再確認" })).toBeEnabled();
    expect(quantity()).toHaveValue("2.5");
    expect(quantity()).toBeDisabled();
    expect(confirm()).toBeDisabled();
    expect(commit).toHaveBeenCalledTimes(1);
  });
  it("TD-1452: 再読取り、別の行の削除、同じJANの新規行のどれも選び直しを省けない", async () => {
    const d = draft([line.row_id, "other"]);
    d.input.rows.push({
      ...line,
      row_id: "other",
      product_code: "OTHER",
      product_name: "別商品",
      auto_numbers: ["09999999"],
    });
    d.input.rows.push({
      ...newEntry(undefined, jan, blue),
      product_name: blue.name,
      quantity: "3",
      cost_price: "300",
    });
    const user = await resume(d);
    await user.click(await screen.findByRole("button", { name: "OTHER を削除" }));
    await user.type(search(), jan + "{enter}");
    await user.click(await screen.findByRole("button", { name: "入庫に追加" }));
    await user.type(screen.getByLabelText("1行目の売価（税込、必須、1 m あたり）"), "500");
    await user.type(screen.getByLabelText("1行目の通常原価（税抜、必須、1 m あたり）"), "300");
    await user.click(screen.getByRole("button", { name: "明細に追加" }));
    expect(screen.queryByLabelText("1行目の売価（税込、必須、1 m あたり）")).toBeNull();
    expect(confirm()).toBeDisabled();
    await user.click(confirm());
    expect(screen.queryByRole("button", { name: "別の商品として登録して入庫" })).toBeNull();
    expect(commit).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: chooseRed }));
    expect(confirm()).toBeEnabled();
    await user.click(confirm());
    expect(await screen.findByRole("button", { name: "別の商品として登録して入庫" })).toBeEnabled();
  });
});

describe("REQ-201 / TD-1460: 入庫の手動保存と変更の差し戻し", () => {
  const button = (name: string) => screen.getByRole("button", { name });
  const save = vi.mocked(commands.saveReceivingDraft);
  beforeEach(() => {
    save.mockClear();
  });

  it("入力では書き込まず、保存版を残したまま未保存分だけを戻す", async () => {
    const user = userEvent.setup();
    renderWithClient(<ReceivingPage />);
    const note = screen.getByLabelText("備考");
    await user.type(note, "赤9");
    await new Promise((resolve) => setTimeout(resolve, 280));
    expect(save).not.toHaveBeenCalled();
    expect(screen.queryByRole("button", { name: "下書きを削除" })).toBeNull();
    await user.click(button("下書きを保存"));
    expect(await screen.findByText("下書き保存済み")).toBeVisible();
    expect(save).toHaveBeenCalledTimes(1);
    fireEvent.change(note, { target: { value: "赤8" } });
    expect(screen.queryByRole("button", { name: "下書きを削除" })).toBeNull();
    await user.click(button("未保存の変更を戻す"));
    await user.click(button("編集を続ける"));
    expect(note).toHaveValue("赤8");
    await user.click(button("未保存の変更を戻す"));
    await user.click(button("変更を戻す"));
    await waitFor(() => {
      expect(note).toHaveValue("赤9");
    });
    expect(save).toHaveBeenCalledTimes(1);
    expect(button("下書きを削除")).toBeEnabled();
  });

  it("入庫一覧に戻るときも保存、破棄、入力続行を区別する", async () => {
    const user = userEvent.setup();
    renderWithClient(<ReceivingPage />);
    const note = screen.getByLabelText("備考");
    await user.type(note, "赤9");
    await user.click(button("入庫一覧に戻る"));
    await user.keyboard("{Escape}");
    expect(note).toHaveValue("赤9");
    await user.click(button("入庫一覧に戻る"));
    await user.click(button("破棄して移動"));
    expect(note).toHaveValue("");
    expect(save).not.toHaveBeenCalled();
    await user.type(note, "青");
    await user.click(button("入庫一覧に戻る"));
    await user.click(button("保存して移動"));
    await waitFor(() => {
      expect(note).toHaveValue("");
    });
    expect(save).toHaveBeenCalledTimes(1);
    expect(save.mock.calls[0][0]).toMatchObject({ revision: 0, input: { note: "青" } });
  });

  it("TD-1460: 空行で初期値を選び直しても下書きを作らない", async () => {
    const user = userEvent.setup();
    renderWithClient(<ReceivingPage />);
    await user.click(button("＋ 新商品・別の色を追加"));
    const sync = screen.getByLabelText("1行目のPOS販売で在庫を減らす");
    await user.click(sync);
    await user.click(sync);
    expect(sync).toBeChecked();
    expect(screen.queryByRole("button", { name: "下書きを保存" })).toBeNull();
    expect(save).not.toHaveBeenCalled();
  });

  it("TD-1462: 取引先の更新通知が遅れても破棄確認の背後で下書きを差し替えない", async () => {
    const user = userEvent.setup();
    const client = createAppQueryClient();
    render(
      <QueryClientProvider client={client}>
        <ReceivingPage />
      </QueryClientProvider>,
    );
    const note = screen.getByLabelText("備考");
    await user.type(note, "手元");
    save.mockResolvedValueOnce({
      status: "error",
      error: {
        kind: "idempotency_conflict",
        field: null,
        error_id: null,
        stocktake_recovery: null,
        message: "版が違います",
      },
    });
    let revision = 2;
    const read = vi.mocked(commands.getReceivingDraft);
    read.mockClear().mockImplementation((id) =>
      Promise.resolve({
        status: "ok",
        data: {
          draft_id: id,
          revision,
          state: "editing",
          updated_at: "2026-12-15T10:20:00",
          input: { ...save.mock.calls[0][0].input, note: "保存分" + String(revision) },
          pending: null,
          result: null,
          review_row_ids: [],
        },
      }),
    );
    await user.click(button("下書きを保存"));
    expect(await screen.findByText(/保存分2/)).toBeVisible();
    await user.click(button("入力を破棄して一覧へ"));
    revision = 3;
    await act(async () => {
      await Promise.all(
        d052InvalidationOracle
          .supplierRename()
          .map((queryKey) => client.invalidateQueries({ queryKey })),
      );
    });
    expect(read).toHaveBeenCalledTimes(1);
    await user.click(button("入力を破棄"));
    expect(await screen.findByText(/保存分3/)).toBeVisible();
    expect(read).toHaveBeenCalledTimes(2);
    expect(note).toHaveValue("手元");
    expect(screen.queryByRole("dialog")).toBeNull();
  });
  it("TD-1462: 書きかけの新商品の売価も手元と別に比較できる", async () => {
    const user = userEvent.setup();
    renderWithClient(<ReceivingPage />);
    await user.click(button("＋ 新商品・別の色を追加"));
    const price = screen.getByLabelText("1行目の売価（税込、必須）");
    await user.type(price, "500");
    await user.click(button("下書きを保存"));
    await screen.findByText("下書き保存済み");
    await user.clear(price);
    await user.type(price, "600");
    const original = save.mock.calls[0][0];
    save.mockResolvedValueOnce({
      status: "error",
      error: {
        kind: "idempotency_conflict",
        field: null,
        error_id: null,
        stocktake_recovery: null,
        message: "版が違います",
      },
    });
    const input = structuredClone(original.input);
    const product = input.rows[0].new_product;
    if (!product) throw new Error("新商品がありません");
    Object.assign(product, {
      selling_price: "700",
      normal_cost: "350",
      maker_code: "AB-01",
      department_id: 1,
    });
    vi.mocked(commands.getReceivingDraft).mockResolvedValueOnce({
      status: "ok",
      data: {
        ...original,
        input,
        revision: 2,
        state: "editing",
        updated_at: "2026-12-15T10:20:00",
        pending: null,
        result: null,
        review_row_ids: [],
      },
    });
    await user.click(button("下書きを保存"));
    await user.click(await screen.findByText("保存済みの明細をすべて見る"));
    const saved = screen.getByRole("region", { name: "保存済みの内容" });
    expect(saved).toHaveTextContent(/売価.*700円/);
    expect(saved).toHaveTextContent(/通常原価.*350円/);
    expect(saved).toHaveTextContent(/AB-01/);
    expect(saved).toHaveTextContent(/毛糸/);
    expect(price).toHaveValue("600");
  });

  it("REQ-201: TD-1462 保存の競合時は自動表示し、破棄直前の照合・再更新・読取失敗・取消で入力を守る", async () => {
    const user = userEvent.setup();
    render(
      <QueryClientProvider client={createAppQueryClient()}>
        <ReceivingPage />
      </QueryClientProvider>,
    );
    await addSingleProduct(user);
    await user.click(button("下書きを保存"));
    await screen.findByText("下書き保存済み");
    const original = save.mock.calls[0][0];
    const qty = screen.getByLabelText("P-001 の数量");
    fireEvent.change(qty, { target: { value: "5" } });
    save.mockResolvedValueOnce({
      status: "error",
      error: {
        kind: "idempotency_conflict",
        message: "入庫の状態が変わりました",
        field: null,
        error_id: null,
        stocktake_recovery: null,
      },
    });
    const latest: ReceivingDraft = {
      ...original,
      revision: 2,
      state: "editing",
      pending: null,
      result: null,
      review_row_ids: [],
      updated_at: "2026-12-15T07:01:01",
      input: {
        ...original.input,
        rows: original.input.rows.map((r) => ({ ...r, quantity: "9" })),
      },
    };
    const read = vi.mocked(commands.getReceivingDraft);
    const first = createDeferred<Awaited<ReturnType<typeof commands.getReceivingDraft>>>();
    read.mockClear().mockReturnValueOnce(first.promise);
    await user.click(button("下書きを保存"));
    expect(await screen.findByText(/この下書きは更新されました/)).toBeVisible();
    expect(qty).toHaveValue("5");
    expect(button("入庫を確定")).toBeDisabled();
    expect(screen.queryByRole("button", { name: "下書きの保存を再試行" })).toBeNull();
    expect(screen.queryByText("保存先を確認")).toBeNull();
    expect(read).toHaveBeenCalledWith(original.draft_id);
    const leave = button("入力を破棄して一覧へ");
    expect(leave).toBeDisabled();
    first.resolve({ status: "ok", data: latest });
    expect(await screen.findByText(/はさみ 9/)).toBeVisible();
    await user.click(leave);
    await user.click(button("入力に戻る"));
    expect(qty).toHaveValue("5");
    const newer = {
      ...latest,
      revision: 3,
      input: {
        ...latest.input,
        rows: latest.input.rows.map((row) => ({ ...row, quantity: "8" })),
      },
    };
    const unchanged = createDeferred<Awaited<ReturnType<typeof commands.getReceivingDraft>>>();
    read.mockReturnValueOnce(unchanged.promise);
    await user.click(leave);
    await user.click(button("入力を破棄"));
    await user.keyboard("{Escape}");
    unchanged.resolve({ status: "ok", data: latest });
    await waitFor(() => {
      expect(leave).toBeEnabled();
    });
    expect(screen.getByLabelText("P-001 の数量")).toHaveValue("5");
    expect(screen.queryByText(/もう一度確認/)).toBeNull();
    const delayed = createDeferred<Awaited<ReturnType<typeof commands.getReceivingDraft>>>();
    read.mockReturnValueOnce(delayed.promise);
    await user.click(leave);
    await user.click(button("入力を破棄"));
    expect(read).toHaveBeenCalledTimes(3);
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(leave).toBeDisabled();
    delayed.resolve({ status: "ok", data: newer });
    expect(await screen.findByText(/はさみ 8/)).toBeVisible();
    expect(screen.getByText(/もう一度確認/)).toBeVisible();
    expect(qty).toHaveValue("5");
    read.mockResolvedValueOnce({ status: "ok", data: { ...newer, revision: 4 } });
    await user.click(leave);
    await user.click(button("入力を破棄"));
    await screen.findByText(/もう一度確認/);
    expect(qty).toHaveValue("5");
    read.mockRejectedValueOnce(new Error("読取失敗"));
    await user.click(leave);
    await user.click(button("入力を破棄"));
    expect(await screen.findByText(/読取失敗/)).toBeVisible();
    expect(leave).toBeDisabled();
    expect(qty).toHaveValue("5");
    read.mockResolvedValueOnce({ status: "ok", data: { ...newer, draft_id: "different" } });
    await user.click(button("再読込"));
    expect(await screen.findByText(/同じ下書きの最新/)).toBeVisible();
    expect(leave).toBeDisabled();
    expect(qty).toHaveValue("5");
    read.mockResolvedValueOnce({ status: "ok", data: { ...newer, revision: 0 } });
    await user.click(button("再読込"));
    await waitFor(() => {
      expect(read).toHaveBeenCalledTimes(7);
    });
    expect(await screen.findByText(/同じ下書きの最新/)).toBeVisible();
    expect(leave).toBeDisabled();
    read.mockResolvedValue({ status: "ok", data: { ...newer, revision: 4 } });
    await user.click(button("再読込"));
    await screen.findByText(/はさみ 8/);
    await user.click(leave);
    await user.click(button("入力を破棄"));
    await waitFor(() => {
      expect(screen.queryByLabelText("P-001 の数量")).toBeNull();
    });
    expect(read).toHaveBeenCalledTimes(9);
    expect(read.mock.calls.every(([id]) => id === original.draft_id)).toBe(true);
    expect(save).toHaveBeenCalledTimes(2);
  });

  it.each(["別の版", "別の内容", "別のキー", "別の確定待ち", "再照合時の別のキー"])(
    "REQ-201: %s を今回の確定成功や再送として扱わない",
    async (reason) => {
      const user = userEvent.setup();
      renderWithClient(<ReceivingPage />);
      await addSingleProduct(user);
      const commit = vi.mocked(commands.commitReceivingDraft);
      commit.mockClear().mockRejectedValueOnce(new Error("応答不明"));
      const read = vi.mocked(commands.getReceivingDraft);
      const delayed = reason.startsWith("再照合");
      if (delayed) read.mockRejectedValueOnce(new Error("照合中断"));
      read.mockImplementationOnce(() => {
        const original = save.mock.calls[0][0];
        const pending = reason === "別の確定待ち";
        const request = { ...commit.mock.calls[0][0] };
        if (reason.includes("キー") || pending) request.idempotency_key = "other";
        return Promise.resolve({
          status: "ok",
          data: {
            ...original,
            revision: pending ? 2 : reason === "別の版" ? 4 : 3,
            state: pending ? "pending" : "committed",
            updated_at: "2026-12-15T07:01:01",
            pending: pending ? request : null,
            committed_request: pending ? undefined : request,
            review_row_ids: [],
            input:
              reason === "別の内容"
                ? {
                    ...original.input,
                    rows: original.input.rows.map((r) => ({ ...r, quantity: "9" })),
                  }
                : original.input,
            result: pending
              ? null
              : {
                  receipt: {
                    record_id: 314,
                    created: true,
                    idempotent_replay: false,
                    stock_warnings: [],
                    cost_diffs: [],
                  },
                  products: { rows: [], reassigned: [], warnings: [] },
                },
          },
        });
      });
      await user.click(button("入庫を確定"));
      if (delayed) await user.click(await screen.findByRole("button", { name: "結果を再確認" }));
      expect(await screen.findByText(/この下書きは更新されました/)).toBeVisible();
      expect(screen.queryByText("入庫を保存しました")).toBeNull();
      expect(screen.queryByRole("button", { name: "同じ入庫の確定を再試行" })).toBeNull();
      expect(screen.getByLabelText("P-001 の数量")).toHaveValue("1");
      expect(commit).toHaveBeenCalledTimes(1);
    },
  );

  it("確定直前の記録が失敗したら入力を保ち、入庫の要求を送らない", async () => {
    const user = userEvent.setup();
    vi.mocked(commands.commitReceivingDraft).mockClear();
    save.mockRejectedValueOnce(new Error("保存結果不明"));
    renderWithClient(<ReceivingPage />);
    await addSingleProduct(user);
    await user.click(button("入庫を確定"));
    expect(await screen.findByText("保存できませんでした")).toBeVisible();
    expect(commands.commitReceivingDraft).not.toHaveBeenCalled();
    expect(screen.getByLabelText("P-001 の数量")).toHaveValue("1");
    expect(button("入庫を確定")).toBeDisabled();
  });

  it("移動時の保存中は二重操作を防ぎ、失敗したら変更を残す", async () => {
    const user = userEvent.setup();
    const pending = createDeferred<Awaited<ReturnType<typeof commands.saveReceivingDraft>>>();
    save.mockReturnValueOnce(pending.promise);
    renderWithClient(<ReceivingPage />);
    const note = screen.getByLabelText("備考");
    await user.type(note, "9");
    await user.click(button("入庫一覧に戻る"));
    await user.click(button("保存して移動"));
    expect(note).toBeDisabled();
    expect(button("保存して移動")).toBeDisabled();
    pending.resolve({
      status: "error",
      error: {
        kind: "validation",
        field: null,
        message: "日付を確認",
        error_id: null,
        stocktake_recovery: null,
      },
    });
    await screen.findByText("保存できませんでした");
    expect(note).toHaveValue("9");
    expect(note).toBeEnabled();
    expect(save).toHaveBeenCalledTimes(1);
  });

  it("最後の新商品行を外すと既存の明細を保って追加ボタンに戻る", async () => {
    const user = userEvent.setup();
    renderWithClient(<ReceivingPage />);
    await addSingleProduct(user);
    const add = button("＋ 新商品・別の色を追加");
    await user.click(add);
    await user.type(screen.getByLabelText("1行目の商品名（必須）"), "青");
    await user.click(button("1行目の削除"));
    await waitFor(() => {
      expect(add).toHaveFocus();
    });
    expect(screen.getByLabelText("P-001 の数量")).toHaveValue("1");
    expect(save).not.toHaveBeenCalled();
  });
});

it("DSR-21: 入庫の一覧は選んだボタンだけが黒の地になる", async () => {
  const user = userEvent.setup();
  renderWithClient(<ReceivingPage />);
  const names = ["入力中の入庫", "確定結果を見る", "削除した下書き"];
  await screen.findByRole("button", { name: names[0] });

  const expectOnlySelected = (selected: string) => {
    for (const name of names) {
      const button = screen.getByRole("button", { name });
      if (name === selected) {
        expect(button).toHaveAttribute("aria-pressed", "true");
        expect(button).toHaveClass(
          "bg-foreground",
          "text-background",
          "font-semibold",
          "hover:bg-foreground",
          "hover:text-background",
        );
        // Button の outline の触れたときの色が残ると、触れたときに選んでいない見た目へ戻る
        expect(button).not.toHaveClass("hover:bg-accent");
        expect(button).not.toHaveClass("hover:text-accent-foreground");
        expect(button).not.toHaveClass("bg-background");
      } else {
        expect(button).toHaveAttribute("aria-pressed", "false");
        expect(button).toHaveClass("bg-background", "hover:bg-accent");
        expect(button).not.toHaveClass("bg-foreground");
      }
    }
  };

  expectOnlySelected("入力中の入庫");
  await user.click(screen.getByRole("button", { name: "確定結果を見る" }));
  expectOnlySelected("確定結果を見る");
  await user.click(screen.getByRole("button", { name: "削除した下書き" }));
  expectOnlySelected("削除した下書き");
});

describe("REQ-201 / UI-02-D21: 空にした伝票の保存応答が不明な間の保護", () => {
  const save = vi.mocked(commands.saveReceivingDraft);
  const remove = vi.mocked(commands.setReceivingDraftDeleted);
  const button = (name: string) => screen.getByRole("button", { name });

  beforeEach(() => {
    save.mockClear();
    remove.mockReset().mockResolvedValue({ status: "ok", data: 2 });
  });

  it("直前の変更だけ再照合し、削除をやめたらその版を開く", async () => {
    const user = userEvent.setup();
    renderWithClient(<ReceivingPage />);
    const note = screen.getByLabelText("備考");
    fireEvent.change(note, { target: { value: "A" } });
    await user.click(screen.getByRole("button", { name: "下書きを保存" }));
    await screen.findByText("下書き保存済み");
    save.mockRejectedValueOnce(new Error("応答不明"));
    fireEvent.change(note, { target: { value: "B" } });
    await user.click(button("下書きを保存"));
    await screen.findByText("保存できませんでした");
    await user.clear(note);
    await user.click(button("下書きの保存を再試行"));
    await screen.findByText("入力をすべて消しました");
    expect(save.mock.calls.map(([r]) => r.input.note)).toEqual(["A", "B", "B"]);
    await user.click(button("未保存の変更を戻す"));
    await user.click(button("変更を戻す"));
    await waitFor(() => {
      expect(note).toHaveValue("B");
    });
    expect(remove).not.toHaveBeenCalled();
  });

  it("初回の応答を失ったら未保存と決めず、照合した版だけ削除できる", async () => {
    const user = userEvent.setup();
    save.mockRejectedValueOnce(new Error("応答不明"));
    renderWithClient(<ReceivingPage />);
    const note = screen.getByLabelText("備考");
    fireEvent.change(note, { target: { value: "B" } });
    await user.click(button("下書きを保存"));
    await screen.findByText("保存できませんでした");
    expect(screen.queryByRole("button", { name: "下書きを削除" })).toBeNull();
    await user.clear(note);
    expect(button("未保存の変更を戻す")).toBeDisabled();
    expect(remove).not.toHaveBeenCalled();
    await user.click(button("下書きの保存を再試行"));
    await screen.findByText("入力をすべて消しました");
    expect(screen.queryByRole("button", { name: "下書きを削除" })).toBeNull();
    await user.click(button("未保存の変更を戻す"));
    await user.click(button("変更を戻す"));
    await user.click(await screen.findByRole("button", { name: "下書きを削除" }));
    await user.click(await screen.findByRole("button", { name: "この下書きを削除" }));
    await waitFor(() => {
      expect(remove).toHaveBeenCalledWith(save.mock.calls[0][0].draft_id, 1, true);
    });
    expect(save.mock.calls.map(([r]) => r.input.note)).toEqual(["B", "B"]);
  });
});

describe("REQ-201 / UI-02-D21: 下書きの削除確認と取り消し", () => {
  const summary = {
    draft_id: "draft-edit",
    state: "editing",
    revision: 5,
    updated_at: "2026-12-14T14:15:16.789",
    wholesaler_id: 5,
    receiving_date: "2026-12-13",
    names: ["はさみ 7"],
    count: 1,
  };
  const saved: ReceivingDraft = {
    ...summary,
    pending: null,
    result: null,
    review_row_ids: [],
    input: {
      supplier_id: null,
      wholesaler_id: 5,
      receiving_date: "2026-12-13",
      slip_date: null,
      note: "",
      rows: [
        {
          row_id: "row-A",
          product_code: "P-001",
          product_name: "はさみ",
          quantity: "7",
          stock_unit: "pcs",
          cost_price: "125",
          new_product: null,
          auto_numbers: [],
        },
      ],
    },
  };
  const list = vi.mocked(commands.listReceivingDrafts);
  const read = vi.mocked(commands.getReceivingDraft);
  const remove = vi.mocked(commands.setReceivingDraftDeleted);
  const button = (name: string) => screen.findByRole("button", { name });

  beforeEach(() => {
    vi.clearAllMocks();
    list.mockResolvedValueOnce({ status: "ok", data: [summary] });
    read.mockResolvedValue({ status: "ok", data: saved });
    remove
      .mockReset()
      .mockResolvedValueOnce({ status: "ok", data: 6 })
      .mockResolvedValueOnce({ status: "ok", data: 7 });
  });

  it("編集中の削除は保存した問屋・日時・品名を示し、削除後の版で取り消して再開できる", async () => {
    const user = userEvent.setup();
    renderWithClient(<ReceivingPage />);
    await user.click(await button("続きを開く"));
    const quantity = screen.getByLabelText("P-001 の数量");
    fireEvent.change(quantity, { target: { value: "8" } });
    expect(screen.queryByRole("button", { name: "下書きを削除" })).toBeNull();
    await user.click(await button("未保存の変更を戻す"));
    await user.click(await button("編集を続ける"));
    expect(quantity).toHaveValue("8");
    await user.click(await button("未保存の変更を戻す"));
    await user.click(await button("変更を戻す"));
    await waitFor(() => {
      expect(quantity).toHaveValue("7");
    });
    await user.click(await button("下書きを削除"));
    const stamp = await screen.findByText("最終保存 2026-12-14 14:15:16.789");
    const confirmation = stamp.closest('[role="status"]');
    expect(confirmation).toHaveTextContent("問屋 A");
    expect(confirmation).toHaveTextContent("2026-12-13着");
    expect(confirmation).toHaveTextContent("はさみ");
    await user.click(await button("この下書きを削除"));
    const undo = await button("削除を取り消す");
    expect(remove).toHaveBeenCalledWith("draft-edit", 5, true);
    list.mockResolvedValueOnce({ status: "ok", data: [{ ...summary, revision: 7 }] });
    read.mockResolvedValueOnce({ status: "ok", data: { ...saved, revision: 7 } });
    await user.click(undo);
    expect(remove.mock.calls).toEqual([
      ["draft-edit", 5, true],
      ["draft-edit", 6, false],
    ]);
    expect(screen.queryByRole("button", { name: "削除を取り消す" })).toBeNull();
    await user.click(await button("続きを開く"));
    expect(await screen.findByLabelText("P-001 の数量")).toHaveValue("7");
    expect(screen.getByText(/伝票と入庫履歴を確かめてください/)).toBeVisible();
    expect(commands.saveReceivingDraft).not.toHaveBeenCalled();
    expect(commands.commitReceivingDraft).not.toHaveBeenCalled();
  });

  it("一覧で問屋名が分からない場合は未指定と区別し、一覧からも削除を取り消せる", async () => {
    const user = userEvent.setup();
    mockListWholesalers.mockResolvedValue({ status: "ok", data: [] });
    renderWithClient(<ReceivingPage />);
    await user.click(await button("下書きを削除"));
    expect(screen.queryByText(/問屋未指定/)).toBeNull();
    expect(screen.getByText(/問屋名未確認.*5/)).toBeVisible();
    await user.click(await button("この下書きを削除"));
    await user.click(await button("削除を取り消す"));
    expect(remove.mock.calls).toEqual([
      ["draft-edit", 5, true],
      ["draft-edit", 6, false],
    ]);
  });

  it("削除対象を読めない間や別の版が返った場合は、入力を変えずに削除を止める", async () => {
    const user = userEvent.setup();
    renderWithClient(<ReceivingPage />);
    await user.click(await button("続きを開く"));
    read.mockRejectedValueOnce(new Error("応答なし")).mockResolvedValueOnce({
      status: "ok",
      data: { ...saved, revision: 6, input: { ...saved.input, rows: [] } },
    });
    await user.click(await button("下書きを削除"));
    const retry = await button("削除対象を再確認");
    expect(screen.queryByRole("button", { name: "この下書きを削除" })).toBeNull();
    await user.click(retry);
    expect(await screen.findByText(/下書きが更新されています/)).toBeVisible();
    expect(screen.queryByRole("button", { name: "この下書きを削除" })).toBeNull();
    await user.click(await button("やめる"));
    expect(screen.getByLabelText("P-001 の数量")).toHaveValue("7");
    expect(remove).not.toHaveBeenCalled();
  });
});
