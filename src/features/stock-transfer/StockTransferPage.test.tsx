// UI-16（79 §79.10 の UI-16-D2〜D11）の component test。期待値は 79 から写す。
// U10 の oracle は src/test/invalidation-oracle.ts の C24（79 UI-16-D10 から独立に写した列）。

import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactNode } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import pageSource from "./StockTransferPage.tsx?raw";

import { makeMockProductWithRelations } from "@/features/products/lib/test-fixtures";
import { useUnsavedChangesWarning } from "@/hooks/useUnsavedChangesWarning";
import { commands } from "@/lib/bindings";
import type { ProductWithRelations } from "@/lib/bindings";
import { d052InvalidationOracle, expectExactInvalidations } from "@/test/invalidation-oracle";
import { StockTransferPage } from "./StockTransferPage";

vi.mock("@/hooks/useUnsavedChangesWarning", () => ({
  useUnsavedChangesWarning: vi.fn(() => ({
    isBlocked: false,
    continueEditing: vi.fn(),
    discardAndProceed: vi.fn(),
  })),
}));

vi.mock("@tanstack/react-router", () => ({
  Link: ({
    to,
    params,
    search,
    className,
    children,
  }: {
    to: string;
    params?: Record<string, string>;
    search?: Record<string, string>;
    className?: string;
    children: ReactNode;
  }) => {
    const path = params?.recordId ? to.replace("$recordId", params.recordId) : to;
    const query = search ? `?${new URLSearchParams(search).toString()}` : "";
    return (
      <a className={className} href={`${path}${query}`}>
        {children}
      </a>
    );
  },
  useRouterState: ({ select }: { select: (state: { location: { href: string } }) => unknown }) =>
    select({ location: { href: "/inventory/transfer" } }),
}));

vi.mock("sonner", () => ({
  toast: { success: vi.fn(), error: vi.fn(), dismiss: vi.fn() },
}));

vi.mock("@/lib/bindings", () => ({
  commands: {
    listInventoryRecords: vi.fn(),
    searchProducts: vi.fn(),
    createTransfer: vi.fn(),
  },
}));

const mockListInventoryRecords = vi.mocked(commands.listInventoryRecords);
const mockSearchProducts = vi.mocked(commands.searchProducts);
const mockCreateTransfer = vi.mocked(commands.createTransfer);
const mockScrollTo = vi.fn();

const OUT_SEARCH = "減らす商品の検索";
const IN_SEARCH = "増やす商品の検索";
const SAVE = "詰め替え・切り分けを保存";

const fabric = makeMockProductWithRelations({
  product_code: "TR-M1",
  name: "合成の反物",
  stock_unit: "m",
  stock_quantity: 1000,
});
const scrap = makeMockProductWithRelations({
  product_code: "TR-01",
  name: "合成の端切れ",
  stock_unit: "pcs",
  stock_quantity: 0,
});

function renderWithClient(ui: ReactNode) {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false, gcTime: Number.POSITIVE_INFINITY } },
  });
  return {
    queryClient,
    ...render(<QueryClientProvider client={queryClient}>{ui}</QueryClientProvider>),
  };
}

function createDeferred<T>() {
  let resolve: (value: T) => void = () => {
    throw new Error("deferred promise is not initialized");
  };
  const promise = new Promise<T>((promiseResolve) => {
    resolve = promiseResolve;
  });
  return { promise, resolve };
}

function searchResult(items: ProductWithRelations[]) {
  return {
    status: "ok" as const,
    data: { items, total_count: items.length, page: 1, per_page: 10 },
  };
}

function okResult(recordId: number, extra: { replay?: boolean; warnings?: string[] } = {}) {
  return {
    status: "ok" as const,
    data: {
      record_id: recordId,
      created: !extra.replay,
      idempotent_replay: extra.replay ?? false,
      stock_warnings: extra.warnings ?? [],
    },
  };
}

const internalError = {
  status: "error" as const,
  error: {
    kind: "internal" as const,
    message: "一時的なエラー",
    field: null,
    error_id: null,
    stocktake_recovery: null,
  },
};

const sameTextFailure = {
  status: "error",
  error: { ...internalError.error, kind: "validation", message: "該当する商品がありません" },
} as const;

async function addTo(
  user: ReturnType<typeof userEvent.setup>,
  label: string,
  product: ProductWithRelations,
) {
  mockSearchProducts.mockResolvedValueOnce(searchResult([product]));
  await user.type(screen.getByLabelText(label), `${product.product_code}{enter}`);
}

async function fillBothSides(user: ReturnType<typeof userEvent.setup>) {
  await addTo(user, OUT_SEARCH, fabric);
  expect(await screen.findByLabelText("TR-M1 の数量")).toBeInTheDocument();
  await addTo(user, IN_SEARCH, scrap);
  expect(await screen.findByLabelText("TR-01 の数量")).toBeInTheDocument();
}

function expectNoRegistrationGuidance() {
  expect(screen.queryByRole("link", { name: "商品登録へ進む" })).not.toBeInTheDocument();
  expect(screen.queryByText(/未登録商品の場合は/)).not.toBeInTheDocument();
  expect(screen.queryByText(/この画面の入力は残りません/)).not.toBeInTheDocument();
}

beforeEach(() => {
  vi.mocked(useUnsavedChangesWarning).mockClear();
  mockScrollTo.mockReset();
  vi.stubGlobal("scrollTo", mockScrollTo);
  mockListInventoryRecords.mockReset();
  mockSearchProducts.mockReset();
  mockCreateTransfer.mockReset();
  mockListInventoryRecords.mockResolvedValue({
    status: "ok",
    data: { items: [], total_count: 0, page: 1, per_page: 10 },
  });
});

describe("StockTransferPage（REQ-210 / UI-16）", () => {
  it("UI-16-D1・§79.5: 題・副題・日付の欄（既定は今日）と 2 つの表の見出し", () => {
    renderWithClient(<StockTransferPage />);
    expect(
      screen.getByRole("heading", { name: "詰め替え・切り分け", level: 1 }),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "仕入れた品を別の商品にしたとき、減らす商品と増やす商品の数を記録します。原価は変わりません",
      ),
    ).toBeInTheDocument();
    expect(screen.getByLabelText("詰め替え・切り分けた日")).toHaveValue(
      new Date().toLocaleDateString("sv-SE"),
    );
    expect(screen.getByRole("heading", { name: "減らす商品（元）" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "増やす商品（先）" })).toBeInTheDocument();
  });

  it("U2 / UI-16-D2: generated binding の commands だけを使い、ad hoc invoke を呼ばない", () => {
    expect(pageSource).toContain("commands.createTransfer(");
    expect(pageSource).toContain("commands.listInventoryRecords(");
    expect(pageSource).not.toMatch(/\binvoke\s*\(/);
    expect(pageSource).not.toContain("@tauri-apps/api/core");
  });

  it("U3: 2 つの表に Enter で足し、同じ表の再追加は +1、もう片方の表の商品は足さず案内を出し、payload の direction が表に対応する", async () => {
    const user = userEvent.setup();
    mockCreateTransfer.mockResolvedValue(okResult(41));
    renderWithClient(<StockTransferPage />);

    await fillBothSides(user);
    await addTo(user, IN_SEARCH, scrap);
    await waitFor(() => {
      expect(screen.getByLabelText("TR-01 の数量")).toHaveValue(2);
    });

    await addTo(user, IN_SEARCH, fabric);
    expect(await screen.findByText("この商品は「減らす商品」に入っています")).toBeInTheDocument();
    expect(screen.getAllByLabelText("TR-M1 の数量")).toHaveLength(1);
    await addTo(user, OUT_SEARCH, scrap);
    expect(await screen.findByText("この商品は「増やす商品」に入っています")).toBeInTheDocument();
    expectNoRegistrationGuidance();
    expect(screen.getAllByLabelText("TR-01 の数量")).toHaveLength(1);

    fireEvent.change(screen.getByLabelText("TR-M1 の数量"), { target: { value: "1.5" } });
    await user.click(screen.getByRole("button", { name: SAVE }));
    await waitFor(() => {
      expect(mockCreateTransfer).toHaveBeenCalledTimes(1);
    });
    const [request] = mockCreateTransfer.mock.calls[0];
    expect(request.transfer_date).toMatch(/^\d{4}-\d{2}-\d{2}$/);
    expect(request.items).toEqual([
      { product_code: "TR-M1", direction: "out", quantity: 150 },
      { product_code: "TR-01", direction: "in", quantity: 2 },
    ]);
  });

  it("U3: 候補が複数なら選んだ表にだけ足す", async () => {
    const user = userEvent.setup();
    renderWithClient(<StockTransferPage />);
    mockSearchProducts.mockResolvedValueOnce(searchResult([fabric, scrap]));
    await user.type(screen.getByLabelText(IN_SEARCH), "合成{enter}");
    expect(await screen.findByText("候補から増やす商品を選んでください")).toBeInTheDocument();
    expectNoRegistrationGuidance();
    await user.click(screen.getAllByRole("button", { name: "増やす商品に追加" })[1]);
    const inTable = await screen.findByRole("table", { name: "増やす商品（先）" });
    expect(within(inTable).getByText("TR-01")).toBeInTheDocument();
    expect(screen.queryByRole("table", { name: "減らす商品（元）" })).not.toBeInTheDocument();
  });

  it("U4: どちらかの表が 0 行の間は保存が disabled で、理由の文が出る", async () => {
    const user = userEvent.setup();
    renderWithClient(<StockTransferPage />);
    const reason = "減らす商品と増やす商品を 1 つ以上ずつ入れてください";
    expect(screen.getByRole("button", { name: SAVE })).toBeDisabled();
    expect(screen.getByText(reason)).toBeInTheDocument();

    await addTo(user, OUT_SEARCH, fabric);
    expect(await screen.findByLabelText("TR-M1 の数量")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: SAVE })).toBeDisabled();
    expect(screen.getByText(reason)).toBeInTheDocument();

    await addTo(user, IN_SEARCH, scrap);
    await waitFor(() => {
      expect(screen.getByRole("button", { name: SAVE })).toBeEnabled();
    });
    expect(screen.queryByText(reason)).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "TR-M1 を削除" }));
    expect(screen.getByRole("button", { name: SAVE })).toBeDisabled();
    expect(screen.getByText(reason)).toBeInTheDocument();
  });

  it("U5: 数量の誤りは command の前に行の field error で止め、先頭へスクロールしない", async () => {
    const user = userEvent.setup();
    renderWithClient(<StockTransferPage />);
    await fillBothSides(user);
    fireEvent.change(screen.getByLabelText("TR-01 の数量"), { target: { value: "0" } });
    await user.click(screen.getByRole("button", { name: SAVE }));
    expect(
      await screen.findByText("TR-01: 数量は1以上の整数で入力してください"),
    ).toBeInTheDocument();
    expect(mockCreateTransfer).not.toHaveBeenCalled();
    expect(mockScrollTo).not.toHaveBeenCalled();
  });

  it("U6: 失敗の後の同内容の再試行は同じ key、編集の後・成功の後の新しい記録は新しい key", async () => {
    const user = userEvent.setup();
    mockCreateTransfer
      .mockResolvedValueOnce(internalError)
      .mockResolvedValueOnce(internalError)
      .mockResolvedValueOnce(okResult(51))
      .mockResolvedValueOnce(okResult(52));
    renderWithClient(<StockTransferPage />);
    await fillBothSides(user);

    await user.click(screen.getByRole("button", { name: SAVE }));
    expect(
      await screen.findByText("一時的なエラー。詳細は診断ログに記録されています。"),
    ).toBeInTheDocument();
    const firstKey = mockCreateTransfer.mock.calls[0][0].idempotency_key;
    expect(firstKey).toMatch(/^transfer-/);

    await user.click(screen.getByRole("button", { name: SAVE }));
    await waitFor(() => {
      expect(mockCreateTransfer).toHaveBeenCalledTimes(2);
    });
    expect(mockCreateTransfer.mock.calls[1][0].idempotency_key).toBe(firstKey);

    fireEvent.change(screen.getByLabelText("TR-01 の数量"), { target: { value: "4" } });
    await user.click(screen.getByRole("button", { name: SAVE }));
    expect(await screen.findByText(/詰め替え・切り分けを記録しました/)).toBeInTheDocument();
    const editedKey = mockCreateTransfer.mock.calls[2][0].idempotency_key;
    expect(editedKey).not.toBe(firstKey);

    await user.click(screen.getByRole("button", { name: "続けて詰め替え・切り分け" }));
    await fillBothSides(user);
    await user.click(screen.getByRole("button", { name: SAVE }));
    await waitFor(() => {
      expect(mockCreateTransfer).toHaveBeenCalledTimes(4);
    });
    expect(mockCreateTransfer.mock.calls[3][0].idempotency_key).not.toBe(editedKey);
  });

  it("U7: 保存中は日付・2 つの追加欄・表・リセットが disabled", async () => {
    const user = userEvent.setup();
    const deferred = createDeferred<Awaited<ReturnType<typeof commands.createTransfer>>>();
    mockCreateTransfer.mockReturnValue(deferred.promise);
    renderWithClient(<StockTransferPage />);
    await fillBothSides(user);
    mockSearchProducts.mockResolvedValueOnce(searchResult([]));
    await user.type(screen.getByLabelText(IN_SEARCH), "X{enter}");
    expect(await screen.findByRole("link", { name: "商品登録へ進む" })).toBeInTheDocument();

    expect(useUnsavedChangesWarning).toHaveBeenLastCalledWith(true);
    await user.click(screen.getByRole("button", { name: SAVE }));
    expect(
      await screen.findByRole("button", { name: "詰め替え・切り分けを記録しています" }),
    ).toBeDisabled();
    expect(screen.getByLabelText(OUT_SEARCH)).toBeDisabled();
    expect(screen.getByLabelText(IN_SEARCH)).toBeDisabled();
    expect(screen.getByLabelText("詰め替え・切り分けた日")).toBeDisabled();
    expect(screen.getByLabelText("TR-M1 の数量")).toBeDisabled();
    expect(screen.getByLabelText("TR-01 の数量")).toBeDisabled();
    expect(screen.getByRole("button", { name: "リセット" })).toBeDisabled();

    expect(useUnsavedChangesWarning).toHaveBeenLastCalledWith(false);
    expect(screen.queryByRole("link", { name: "商品登録へ進む" })).not.toBeInTheDocument();
    deferred.resolve(okResult(42));
    expect(await screen.findByText(/詰め替え・切り分けを記録しました/)).toBeInTheDocument();
    expect(useUnsavedChangesWarning).toHaveBeenLastCalledWith(false);
    expect(screen.queryByRole("link", { name: "商品登録へ進む" })).not.toBeInTheDocument();
  });

  it.each([
    ["減らす商品", OUT_SEARCH],
    ["増やす商品", IN_SEARCH],
  ])("U7: %sの欄で保存 event と競合して完了した検索の結果を反映しない", async (_side, label) => {
    const user = userEvent.setup();
    const deferredSearch = createDeferred<Awaited<ReturnType<typeof commands.searchProducts>>>();
    const deferredSave = createDeferred<Awaited<ReturnType<typeof commands.createTransfer>>>();
    const late = makeMockProductWithRelations({ product_code: "TR-LATE", name: "競合の商品" });
    mockCreateTransfer.mockImplementation(() => {
      deferredSearch.resolve(searchResult([late]));
      return deferredSave.promise;
    });
    renderWithClient(<StockTransferPage />);
    await fillBothSides(user);
    mockSearchProducts.mockReturnValueOnce(deferredSearch.promise);
    await user.type(screen.getByLabelText(label), "TR-LATE{enter}");

    await user.click(screen.getByRole("button", { name: SAVE }));
    expect(
      await screen.findByRole("button", { name: "詰め替え・切り分けを記録しています" }),
    ).toBeDisabled();
    expect(screen.queryByText("TR-LATE")).not.toBeInTheDocument();

    deferredSave.resolve(okResult(44));
    expect(await screen.findByText(/詰め替え・切り分けを記録しました/)).toBeInTheDocument();
    expect(screen.queryByText("TR-LATE")).not.toBeInTheDocument();
  });

  // 保存 event の先頭の lock ref の見張り。保存の前に始めた検索は世代も捨てるので、lock だけが守るのは
  // 保存の click から pending の render までに始まる検索。1 つの act の中では click の後の render が
  // 挟まらず、Enter の handler は保存の前の render（isFormLocked が false）の closure で走る。
  it.each([
    ["減らす商品", OUT_SEARCH],
    ["増やす商品", IN_SEARCH],
  ])(
    "U7 / UI-16-D7: %sの欄で保存の click と同じ tick（pending の render の前）の Enter は検索を始めない",
    async (_side, label) => {
      const user = userEvent.setup();
      mockCreateTransfer.mockResolvedValue(internalError);
      renderWithClient(<StockTransferPage />);
      await fillBothSides(user);
      await user.type(screen.getByLabelText(label), "TR-LATE");
      mockSearchProducts.mockClear();

      act(() => {
        fireEvent.click(screen.getByRole("button", { name: SAVE }));
        fireEvent.keyDown(screen.getByLabelText(label), { key: "Enter" });
      });

      expect(await screen.findByText("保存に失敗しました")).toBeInTheDocument();
      expect(mockCreateTransfer).toHaveBeenCalledTimes(1);
      expect(mockSearchProducts).not.toHaveBeenCalled();
      expect(screen.queryByLabelText("TR-LATE の数量")).not.toBeInTheDocument();
      expect(screen.getByLabelText(label)).toHaveValue("TR-LATE");
    },
  );

  // 同じ窓の「候補の選択」。候補の「追加」ボタンも保存の前の render のままで押せるので、止めるのは
  // addProduct の先頭の lock ref だけ。足されると、保存を押した後に選んだ商品が明細と、その保存の
  // payload に入る（1 回目の payload を保存の前の明細と比べて見る）。
  it.each([
    ["減らす商品", OUT_SEARCH],
    ["増やす商品", IN_SEARCH],
  ])(
    "U7 / UI-16-D7: %sの欄で保存の click と同じ tick（pending の render の前）の候補の選択は明細にも保存の payload にも足さず、再保存は同じ明細・同じ key",
    async (side, label) => {
      const user = userEvent.setup();
      const candidates = [
        makeMockProductWithRelations({ product_code: "TR-C1", name: "候補の商品 1" }),
        makeMockProductWithRelations({ product_code: "TR-C2", name: "候補の商品 2" }),
      ];
      const baseItems = [
        { product_code: "TR-M1", direction: "out", quantity: 100 },
        { product_code: "TR-01", direction: "in", quantity: 1 },
      ];
      mockCreateTransfer.mockResolvedValue(internalError);
      renderWithClient(<StockTransferPage />);
      await fillBothSides(user);
      mockSearchProducts.mockResolvedValueOnce(searchResult(candidates));
      await user.type(screen.getByLabelText(label), "候補{enter}");
      expect(await screen.findByText(`候補から${side}を選んでください`)).toBeInTheDocument();

      act(() => {
        fireEvent.click(screen.getByRole("button", { name: SAVE }));
        fireEvent.click(screen.getAllByRole("button", { name: `${side}に追加` })[0]);
      });

      expect(await screen.findByText("保存に失敗しました")).toBeInTheDocument();
      expect(mockCreateTransfer).toHaveBeenCalledTimes(1);
      expect(screen.queryByLabelText("TR-C1 の数量")).not.toBeInTheDocument();
      expect(screen.getByLabelText("TR-M1 の数量")).toHaveValue(1);
      expect(screen.getByLabelText("TR-01 の数量")).toHaveValue(1);

      await user.click(screen.getByRole("button", { name: SAVE }));
      await waitFor(() => {
        expect(mockCreateTransfer).toHaveBeenCalledTimes(2);
      });
      const [first] = mockCreateTransfer.mock.calls[0];
      const [second] = mockCreateTransfer.mock.calls[1];
      expect(first.items).toEqual(baseItems);
      expect(second.items).toEqual(baseItems);
      expect(second.idempotency_key).toBe(first.idempotency_key);
    },
  );

  it.each([
    ["減らす商品", OUT_SEARCH],
    ["増やす商品", IN_SEARCH],
  ])("U7 / UI-16-D7: %sの欄で保存成功後に完了した検索の結果を反映しない", async (_side, label) => {
    const user = userEvent.setup();
    const deferredSearch = createDeferred<Awaited<ReturnType<typeof commands.searchProducts>>>();
    const late = makeMockProductWithRelations({ product_code: "TR-LATE", name: "保留の商品" });
    mockCreateTransfer.mockResolvedValue(okResult(46));
    renderWithClient(<StockTransferPage />);
    await fillBothSides(user);
    mockSearchProducts.mockReturnValueOnce(deferredSearch.promise);
    await user.type(screen.getByLabelText(label), "TR-LATE{enter}");

    await user.click(screen.getByRole("button", { name: SAVE }));
    expect(await screen.findByText(/詰め替え・切り分けを記録しました/)).toBeInTheDocument();
    await act(async () => {
      deferredSearch.resolve(searchResult([late]));
      await deferredSearch.promise;
    });
    expect(screen.queryByLabelText("TR-LATE の数量")).not.toBeInTheDocument();
    expect(screen.queryByText("TR-LATE")).not.toBeInTheDocument();
    expect(screen.getByLabelText(label)).toBeDisabled();
    expect(screen.getByText(/詰め替え・切り分けを記録しました/)).toBeInTheDocument();

    // 保存成功の後も lock ref を保つ。保存の前に始めた検索は世代も捨てるので、lock だけが止める
    // 数字確定（compositionend）が検索を始めないことで見る。
    const searchCalls = mockSearchProducts.mock.calls.length;
    fireEvent.compositionEnd(screen.getByLabelText(label), { target: { value: "４５６７８" } });
    expect(mockSearchProducts).toHaveBeenCalledTimes(searchCalls);
    expect(screen.getByText(/詰め替え・切り分けを記録しました/)).toBeInTheDocument();
  });

  // owner の決定（TD-655、2026-11-12）と 79 UI-16-D7: 保存 event の先頭で検索の世代を進めるので、
  // 保存の前に始めた直接検索の応答は、保存の失敗で unlock した後に届いても採らない（64 UI-05-D15 と同じ）。
  // 採ると、検索を始めた render の failedSignature を見る updateValues が key を新しくせず、
  // 次の保存が同じ key で違う明細を送る（PR #216 の closure 832 の P2）。
  it.each([
    ["減らす商品", "validation", OUT_SEARCH, "減らす商品（元）", "out"],
    ["増やす商品", "validation", IN_SEARCH, "増やす商品（先）", "in"],
    ["減らす商品", "command", OUT_SEARCH, "減らす商品（元）", "out"],
    ["増やす商品", "command", IN_SEARCH, "増やす商品（先）", "in"],
  ] as const)(
    "U19 / UI-16-D6・D7・UI-05-D15: %sの検索を保留 → 保存 → %s失敗で unlock → 検索成功の応答は捨てて次の保存に載せず、その後に始めた検索は採る",
    async (_side, failure, label, tableName, direction) => {
      const user = userEvent.setup();
      const deferredSearch = createDeferred<Awaited<ReturnType<typeof commands.searchProducts>>>();
      const late = makeMockProductWithRelations({ product_code: "TR-LATE", name: "保留の商品" });
      const fresh = makeMockProductWithRelations({
        product_code: "TR-NEW",
        name: "失敗の後に読んだ商品",
      });
      const baseItems = [
        { product_code: "TR-M1", direction: "out", quantity: 100 },
        { product_code: "TR-01", direction: "in", quantity: 1 },
      ];
      mockCreateTransfer.mockResolvedValue(internalError);
      renderWithClient(<StockTransferPage />);
      await fillBothSides(user);
      if (failure === "validation") {
        fireEvent.change(screen.getByLabelText("TR-01 の数量"), { target: { value: "0" } });
      }
      mockSearchProducts.mockReturnValueOnce(deferredSearch.promise);
      await user.type(screen.getByLabelText(label), "TR-LATE{enter}");
      expect(mockSearchProducts).toHaveBeenLastCalledWith(
        expect.objectContaining({ keyword: "TR-LATE" }),
      );

      await user.click(screen.getByRole("button", { name: SAVE }));
      // validation も async mutationFn の失敗を onError が受けて unlock するまで検索を保留する。
      if (failure === "validation") {
        expect(
          await screen.findByText("TR-01: 数量は1以上の整数で入力してください"),
        ).toBeInTheDocument();
        expect(mockCreateTransfer).not.toHaveBeenCalled();
      } else {
        expect(await screen.findByText("保存に失敗しました")).toBeInTheDocument();
        expect(mockCreateTransfer).toHaveBeenCalledTimes(1);
      }
      await waitFor(() => {
        expect(screen.getByLabelText(label)).toBeEnabled();
      });

      await act(async () => {
        deferredSearch.resolve(searchResult([late]));
        await deferredSearch.promise;
      });
      // (a) 遅れた商品は明細に入らない。検索欄の文字は残り、同じ検索をし直せる。
      expect(screen.queryByLabelText("TR-LATE の数量")).not.toBeInTheDocument();
      expect(screen.queryByText("TR-LATE")).not.toBeInTheDocument();
      expect(screen.getByLabelText(label)).toHaveValue("TR-LATE");
      expect(screen.getByLabelText("TR-M1 の数量")).toBeInTheDocument();
      expect(screen.getByLabelText("TR-01 の数量")).toBeInTheDocument();

      if (failure === "command") {
        // (b) 中身を変えていない再保存は 1 回目と同じ明細・同じ key（UI-16-D6）。
        await user.click(screen.getByRole("button", { name: SAVE }));
        await waitFor(() => {
          expect(mockCreateTransfer).toHaveBeenCalledTimes(2);
        });
        const [first] = mockCreateTransfer.mock.calls[0];
        const [second] = mockCreateTransfer.mock.calls[1];
        expect(first.items).toEqual(baseItems);
        expect(second.items).toEqual(baseItems);
        expect(second.idempotency_key).toBe(first.idempotency_key);
        expect(await screen.findByText("保存に失敗しました")).toBeInTheDocument();
        await waitFor(() => {
          expect(screen.getByLabelText(label)).toBeEnabled();
        });
      }

      // 失敗の後に始めた検索は採る。行が増えた後の保存は新しい key（UI-16-D6）。
      mockSearchProducts.mockResolvedValueOnce(searchResult([fresh]));
      await user.clear(screen.getByLabelText(label));
      await user.type(screen.getByLabelText(label), "TR-NEW{enter}");
      expect(
        await within(screen.getByRole("table", { name: tableName })).findByLabelText(
          "TR-NEW の数量",
        ),
      ).toHaveValue(1);
      expect(screen.queryByLabelText("TR-LATE の数量")).not.toBeInTheDocument();

      if (failure === "validation") {
        fireEvent.change(screen.getByLabelText("TR-01 の数量"), { target: { value: "1" } });
      }
      const callsBefore = mockCreateTransfer.mock.calls.length;
      await user.click(screen.getByRole("button", { name: SAVE }));
      await waitFor(() => {
        expect(mockCreateTransfer).toHaveBeenCalledTimes(callsBefore + 1);
      });
      const [last] = mockCreateTransfer.mock.calls[callsBefore];
      const freshItem = { product_code: "TR-NEW", direction, quantity: 1 };
      expect(last.items).toEqual(
        direction === "out" ? [baseItems[0], freshItem, baseItems[1]] : [...baseItems, freshItem],
      );
      if (failure === "command") {
        expect(last.idempotency_key).not.toBe(mockCreateTransfer.mock.calls[0][0].idempotency_key);
      }
    },
  );

  it.each([
    ["減らす商品", "リセット", "成功", OUT_SEARCH],
    ["減らす商品", "リセット", "失敗", OUT_SEARCH],
    ["減らす商品", "続けて詰め替え・切り分け", "成功", OUT_SEARCH],
    ["減らす商品", "続けて詰め替え・切り分け", "失敗", OUT_SEARCH],
    ["増やす商品", "リセット", "成功", IN_SEARCH],
    ["増やす商品", "リセット", "失敗", IN_SEARCH],
    ["増やす商品", "続けて詰め替え・切り分け", "成功", IN_SEARCH],
    ["増やす商品", "続けて詰め替え・切り分け", "失敗", IN_SEARCH],
  ])(
    "U17 / UI-16-D7: %sの欄で「%s」の前に始まった検索が%sで完了しても新しいフォームに反映しない",
    async (_side, resetButton, outcome, label) => {
      const user = userEvent.setup();
      const deferredSearch = createDeferred<Awaited<ReturnType<typeof commands.searchProducts>>>();
      const late = makeMockProductWithRelations({
        product_code: "TR-LATE",
        name: "古い検索の商品",
      });
      mockCreateTransfer.mockResolvedValue(okResult(45));
      renderWithClient(<StockTransferPage />);
      await fillBothSides(user);
      mockSearchProducts.mockReturnValueOnce(deferredSearch.promise);
      await user.type(screen.getByLabelText(label), "TR-LATE{enter}");

      if (resetButton === "続けて詰め替え・切り分け") {
        await user.click(screen.getByRole("button", { name: SAVE }));
        expect(await screen.findByText(/詰め替え・切り分けを記録しました/)).toBeInTheDocument();
      }
      await user.click(screen.getByRole("button", { name: resetButton }));
      await waitFor(() => {
        expect(screen.queryByLabelText("TR-M1 の数量")).not.toBeInTheDocument();
      });

      await act(async () => {
        deferredSearch.resolve(outcome === "成功" ? searchResult([late]) : internalError);
        await deferredSearch.promise;
      });
      expect(screen.queryByLabelText("TR-LATE の数量")).not.toBeInTheDocument();
      expect(
        screen.queryByText("一時的なエラー。詳細は診断ログに記録されています。"),
      ).not.toBeInTheDocument();
      expect(screen.getByLabelText(label)).toHaveValue("");
      expect(screen.getByRole("button", { name: SAVE })).toBeDisabled();
    },
  );

  it("UI-16-D3: 未編集・日付のみの該当なしと、リセット・再マウントでの案内の解除", async () => {
    const user = userEvent.setup();
    const { unmount } = renderWithClient(<StockTransferPage />);
    expectNoRegistrationGuidance();
    const input = screen.getByLabelText(IN_SEARCH);
    mockSearchProducts.mockResolvedValue(searchResult([]));
    await user.type(input, "X{enter}");
    expect(await screen.findByRole("link", { name: "商品登録へ進む" })).toBeInTheDocument();
    expect(screen.queryByText(/この画面の入力は残りません/)).not.toBeInTheDocument();

    expect(useUnsavedChangesWarning).toHaveBeenLastCalledWith(false);

    await user.click(screen.getByRole("button", { name: "リセット" }));
    expectNoRegistrationGuidance();
    expect(screen.queryByText("該当する商品がありません")).not.toBeInTheDocument();

    fireEvent.change(screen.getByLabelText("詰め替え・切り分けた日"), {
      target: { value: "2024-01-01" },
    });
    await user.type(input, "X{enter}");
    expect(await screen.findByRole("link", { name: "商品登録へ進む" })).toBeInTheDocument();
    expect(screen.queryByText(/この画面の入力は残りません/)).toBeInTheDocument();
    expect(useUnsavedChangesWarning).toHaveBeenLastCalledWith(true);

    unmount();
    renderWithClient(<StockTransferPage />);
    expectNoRegistrationGuidance();
    expect(screen.queryByText("該当する商品がありません")).not.toBeInTheDocument();
  });

  it("UI-16-D3: 反対側の検索では該当なしの案内を消さない", async () => {
    const user = userEvent.setup();
    renderWithClient(<StockTransferPage />);
    mockSearchProducts.mockResolvedValueOnce(searchResult([]));
    const out = screen.getByLabelText(OUT_SEARCH);
    await user.type(out, "X{enter}");
    expect(await screen.findByRole("link", { name: "商品登録へ進む" })).toBeInTheDocument();

    mockSearchProducts.mockResolvedValueOnce(sameTextFailure);
    await user.type(screen.getByLabelText(IN_SEARCH), "Y{enter}");
    await waitFor(() => {
      expect(screen.getAllByText("該当する商品がありません")).toHaveLength(2);
    });
    expect(out.closest("section")).toContainElement(
      screen.getByRole("link", { name: "商品登録へ進む" }),
    );
  });

  it("U18 / §79.6: 検索 0 件はその欄の近くに案内・商品登録への導線・未保存の入力が残らない警告を出し、既存の行を保つ（UI-16-D3 同文の検索失敗と再試行）", async () => {
    const user = userEvent.setup();
    renderWithClient(<StockTransferPage />);
    await addTo(user, OUT_SEARCH, fabric);
    expect(await screen.findByLabelText("TR-M1 の数量")).toBeInTheDocument();

    mockSearchProducts.mockResolvedValueOnce(searchResult([]));
    const input = screen.getByLabelText(IN_SEARCH);
    await user.type(input, "missing{enter}");

    expect(await screen.findByText("該当する商品がありません")).toBeInTheDocument();
    expect(
      screen.getByText(
        "未登録商品の場合は、商品マスタに登録してから詰め替え・切り分けへ戻って追加します。",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "未保存の詰め替え・切り分けの内容があります。商品登録へ進むとこの画面の入力は残りません。",
      ),
    ).toHaveClass("text-warning-emphasis");
    expect(screen.getByRole("link", { name: "商品登録へ進む" })).toHaveAttribute(
      "href",
      "/products/new",
    );
    expect(screen.getByLabelText("TR-M1 の数量")).toBeInTheDocument();

    const pending = createDeferred<Awaited<ReturnType<typeof commands.searchProducts>>>();
    mockSearchProducts.mockReturnValueOnce(pending.promise);
    await user.type(input, "{enter}");
    expectNoRegistrationGuidance();
    expect(screen.queryByText("該当する商品がありません")).not.toBeInTheDocument();
    pending.resolve(sameTextFailure);
    expect(await screen.findByText("該当する商品がありません")).toBeInTheDocument();
    expectNoRegistrationGuidance();
    expect(screen.getByLabelText("TR-M1 の数量")).toBeInTheDocument();

    mockSearchProducts.mockResolvedValueOnce(searchResult([scrap]));
    await user.type(input, "{enter}");
    expect(await screen.findByLabelText("TR-01 の数量")).toBeInTheDocument();
    expect(screen.queryByText("該当する商品がありません")).not.toBeInTheDocument();
  });

  it("U18 / §79.6: 検索の失敗は describeError の文をその欄の近くに出し、既存の行を保つ", async () => {
    const user = userEvent.setup();
    renderWithClient(<StockTransferPage />);
    await addTo(user, OUT_SEARCH, fabric);
    expect(await screen.findByLabelText("TR-M1 の数量")).toBeInTheDocument();

    mockSearchProducts.mockResolvedValueOnce(internalError);
    await user.type(screen.getByLabelText(IN_SEARCH), "TR-01{enter}");

    expect(
      await screen.findByText("一時的なエラー。詳細は診断ログに記録されています。"),
    ).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "商品登録へ進む" })).not.toBeInTheDocument();
    expect(screen.getByLabelText("TR-M1 の数量")).toBeInTheDocument();
  });

  it("U8・U10・U11: 保存結果に記録の番号・2 つの一覧（数量と単位）・warning・replay、C24 の無効化、returnTo 付きの詳細", async () => {
    const user = userEvent.setup();
    mockCreateTransfer.mockResolvedValue(
      okResult(41, { replay: true, warnings: ["TR-M1: 在庫がマイナスになりました"] }),
    );
    const { queryClient } = renderWithClient(<StockTransferPage />);
    const invalidateSpy = vi.spyOn(queryClient, "invalidateQueries");
    await fillBothSides(user);
    fireEvent.change(screen.getByLabelText("TR-M1 の数量"), { target: { value: "1.5" } });
    fireEvent.change(screen.getByLabelText("TR-01 の数量"), { target: { value: "3" } });
    await user.click(screen.getByRole("button", { name: SAVE }));

    const heading = await screen.findByRole("heading", {
      name: "詰め替え・切り分けを記録しました（記録 #41）",
    });
    await waitFor(() => {
      expect(mockScrollTo).toHaveBeenCalledWith({ top: 0, left: 0, behavior: "smooth" });
    });
    const section = heading.closest("section");
    if (section === null) throw new Error("保存結果 section が見つかりません");
    const result = within(section);
    expect(result.getByRole("heading", { name: "減らした商品" })).toBeInTheDocument();
    expect(result.getByRole("heading", { name: "増やした商品" })).toBeInTheDocument();
    expect(result.getByText("1.5 m")).toBeInTheDocument();
    expect(result.getByText("3 個")).toBeInTheDocument();
    expect(result.getByRole("link", { name: "TR-M1 の在庫を見る" })).toHaveAttribute(
      "href",
      "/products?q=TR-M1",
    );
    expect(result.getByRole("link", { name: "TR-01 の在庫を見る" })).toHaveAttribute(
      "href",
      "/products?q=TR-01",
    );
    expect(result.getByText("TR-M1: 在庫がマイナスになりました")).toBeInTheDocument();
    expect(result.getByText("同じ内容の再送として処理済み")).toBeInTheDocument();
    expect(result.getByRole("link", { name: "詳細を見る" })).toHaveAttribute(
      "href",
      "/inventory/transfer/records/41?returnTo=%2Finventory%2Ftransfer",
    );

    await waitFor(() => {
      expectExactInvalidations(invalidateSpy.mock.calls, d052InvalidationOracle.stockTransfer());
    });
  });

  it("U9・U11: 最近の記録を transfer_record・page 1・per_page 10 で読み、行の詳細は returnTo 付き", async () => {
    mockListInventoryRecords.mockResolvedValue({
      status: "ok",
      data: {
        items: [
          {
            record_type: "transfer_record",
            record_id: 12,
            business_date: "2026-10-27",
            representative_item: "合成の反物 ほか1件",
            item_count: 2,
            status: "active",
            created_at: "2026-10-27T10:30:00",
            detail_route: "/inventory/transfer/records/12",
          },
        ],
        total_count: 1,
        page: 1,
        per_page: 10,
      },
    });
    renderWithClient(<StockTransferPage />);

    expect(await screen.findByText("合成の反物 ほか1件")).toBeInTheDocument();
    expect(mockListInventoryRecords).toHaveBeenCalledWith(
      expect.objectContaining({ record_type: "transfer_record", page: 1, per_page: 10 }),
    );
    expect(screen.getByText("2026-10-27")).toBeInTheDocument();
    expect(screen.getByText("2026-10-27 10:30:00")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "すべての履歴を見る" })).toHaveAttribute(
      "href",
      "/inventory/records?recordType=transfer_record",
    );
    expect(screen.getByRole("link", { name: "詳細を見る" })).toHaveAttribute(
      "href",
      "/inventory/transfer/records/12?returnTo=%2Finventory%2Ftransfer",
    );
  });

  it("REQ-208 / 79 §79.5（T12）: 最近の記録は一覧の status が canceled の行だけに「取消済み」を文字で出す", async () => {
    mockListInventoryRecords.mockResolvedValue({
      status: "ok",
      data: {
        items: [
          {
            record_type: "transfer_record",
            record_id: 13,
            business_date: "2026-11-18",
            representative_item: "合成の商品",
            item_count: 1,
            status: "canceled",
            created_at: "2026-11-18T10:00:00",
            detail_route: "/inventory/transfer/records/13",
          },
          {
            record_type: "transfer_record",
            record_id: 12,
            business_date: "2026-11-17",
            representative_item: "合成の商品",
            item_count: 1,
            status: "active",
            created_at: "2026-11-17T10:00:00",
            detail_route: "/inventory/transfer/records/12",
          },
        ],
        total_count: 2,
        page: 1,
        per_page: 10,
      },
    });
    renderWithClient(<StockTransferPage />);

    const canceled = (await screen.findByText("2026-11-18")).closest("tr");
    const active = screen.getByText("2026-11-17").closest("tr");
    if (canceled === null || active === null) throw new Error("expected table rows");
    expect(within(canceled).getByText("取消済み")).toBeInTheDocument();
    expect(within(active).queryByText("取消済み")).not.toBeInTheDocument();
  });

  it("U9: 最近の記録の空と失敗", async () => {
    const { unmount } = renderWithClient(<StockTransferPage />);
    expect(await screen.findByText("最近の詰め替え・切り分けはありません")).toBeInTheDocument();
    unmount();

    mockListInventoryRecords.mockResolvedValue(internalError);
    renderWithClient(<StockTransferPage />);
    expect(await screen.findByText("最近の詰め替え・切り分けを取得できません")).toBeInTheDocument();
  });
});
