import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { toast } from "sonner";
import userEvent from "@testing-library/user-event";
import type { ReactNode } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import {
  makeMockProductWithRelations,
  makeMockSupplier,
} from "@/features/products/lib/test-fixtures";
import { commands } from "@/lib/bindings";
import type { ProductWithRelations } from "@/lib/bindings";
import { installDraftFixtures } from "./lib/draft-test-fixtures";
import { ReceivingPage } from "./ReceivingPage";

// 関門 13 の lane（UI-02-D19）: 保存の開始・リセット・「続けて」の前に始めた直接検索の応答は捨て、
// その後に始めた検索は採る。遅れた応答は deferred の promise で順を固定する（Test Plan の S1〜S8）。

vi.mock("@/hooks/useUnsavedChangesWarning", () => ({
  useUnsavedChangesWarning: () => ({
    isBlocked: false,
    continueEditing: vi.fn(),
    discardAndProceed: vi.fn(),
  }),
}));

vi.mock("@tanstack/react-router", () => ({
  Link: ({ to, children }: { to: string; children: ReactNode }) => <a href={to}>{children}</a>,
  useRouterState: ({ select }: { select: (state: { location: { href: string } }) => unknown }) =>
    select({ location: { href: "/inventory/receiving" } }),
}));

vi.mock("sonner", () => ({
  toast: { success: vi.fn(), error: vi.fn(), dismiss: vi.fn() },
}));

vi.mock("@/lib/bindings", () => ({
  commands: {
    listSuppliers: vi.fn(),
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

type SearchResponse = Awaited<ReturnType<typeof commands.searchProducts>>;
type CreateResponse = Awaited<ReturnType<typeof commands.createReceiving>>;

const mockSearchProducts = vi.mocked(commands.searchProducts);
const lookup = vi.mocked(commands.lookupProductNumber);
const mockCreate = vi.mocked(commands.createReceiving);
const mockListSuppliers = vi.mocked(commands.listSuppliers);
const mockListReceivings = vi.mocked(commands.listReceivings);

const SEARCH_LABEL = "入庫商品検索";
const SAVE_LABEL = "入庫を確定";
const RESULT_TITLE = "入庫を保存しました";
const CONTINUE_LABEL = "続けて入庫";
const FIRST_CODE = "P-001";
const LATE_NAME = "遅れて届いた商品";
const NEW_NAME = "新しく読んだ商品";

const saveOk: CreateResponse = {
  status: "ok",
  data: {
    record_id: 90,
    created: true,
    idempotent_replay: false,
    stock_warnings: [],
    cost_diffs: [],
  },
};
const saveFailed: CreateResponse = {
  status: "error",
  error: {
    kind: "internal",
    message: "一時的なエラー",
    field: null,
    error_id: null,
    stocktake_recovery: null,
  },
};

function searchResult(items: ProductWithRelations[]): SearchResponse {
  return { status: "ok", data: { items, total_count: items.length, page: 1, per_page: 10 } };
}

const firstProduct = makeMockProductWithRelations({ product_code: "P-001", name: "はさみ" });
const lateOk = searchResult([
  makeMockProductWithRelations({ product_code: "LATE-001", name: LATE_NAME }),
]);
const lateFailure: SearchResponse = {
  status: "error",
  error: {
    kind: "internal",
    message: "遅れた検索の失敗",
    field: null,
    error_id: null,
    stocktake_recovery: null,
  },
};

function createDeferred<T>() {
  let resolve: (value: T) => void = () => {
    throw new Error("deferred promise is not initialized");
  };
  const promise = new Promise<T>((promiseResolve) => {
    resolve = promiseResolve;
  });
  return { promise, resolve };
}

const heldSearches = new Map<string, ReturnType<typeof createDeferred<SearchResponse>>>();

function holdSearch(keyword: string) {
  const deferred = createDeferred<SearchResponse>();
  heldSearches.set(keyword, deferred);
  return deferred;
}

function renderPage() {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false, gcTime: Number.POSITIVE_INFINITY } },
  });
  return render(
    <QueryClientProvider client={queryClient}>
      <ReceivingPage />
    </QueryClientProvider>,
  );
}

async function searchFor(user: ReturnType<typeof userEvent.setup>, keyword: string) {
  const input = await screen.findByLabelText(SEARCH_LABEL);
  await user.clear(input);
  await user.type(input, `${keyword}{enter}`);
  await waitFor(() => {
    expect(mockSearchProducts).toHaveBeenCalledWith(expect.objectContaining({ keyword }));
  });
}

async function addFirstProduct(user: ReturnType<typeof userEvent.setup>) {
  await searchFor(user, FIRST_CODE);
  expect(await screen.findByText(FIRST_CODE)).toBeInTheDocument();
}

async function settle() {
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 30));
  });
}

function saveButton() {
  return screen.getByRole("button", { name: SAVE_LABEL });
}

beforeEach(() => {
  installDraftFixtures();
  vi.mocked(toast.error).mockClear();
  lookup.mockClear();
  vi.stubGlobal("scrollTo", vi.fn());
  heldSearches.clear();
  mockSearchProducts.mockReset();
  mockSearchProducts.mockImplementation((query) => {
    const held = heldSearches.get(query.keyword ?? "");
    if (held !== undefined) return held.promise;
    return Promise.resolve(searchResult([firstProduct]));
  });
  mockCreate.mockReset();
  mockListSuppliers.mockResolvedValue({
    status: "ok",
    data: [makeMockSupplier({ id: 1, name: "テスト商事" })],
  });
  mockListReceivings.mockResolvedValue({
    status: "ok",
    data: { items: [], total_count: 0, page: 1, per_page: 10 },
  });
});

describe("入庫商品の連続読取り (REQ-201 / UI-02-D5・D14・D21)", () => {
  const jan = "01234565";
  const red = { ...firstProduct, jan_code: jan };
  const blue = { ...red, product_code: "P-002", name: "布", jan_code: "12345678" };

  it.each(["1234", "12345678{enter}"])(
    "先の照会中に %s まで読んでも、二つの番号を順に一度ずつ追加する",
    async (next) => {
      const user = userEvent.setup();
      const first = createDeferred<Awaited<ReturnType<typeof commands.lookupProductNumber>>>();
      lookup.mockReturnValueOnce(first.promise).mockResolvedValue({ status: "ok", data: [blue] });
      renderPage();
      const input = await screen.findByLabelText(SEARCH_LABEL);
      await user.type(input, jan + "{enter}");
      await user.keyboard(next);
      first.resolve({ status: "ok", data: [red] });
      expect(await screen.findByLabelText("P-001 の数量")).toHaveValue("1");
      if (next === "1234") await user.keyboard("5678{enter}");
      expect(await screen.findByLabelText("P-002 の数量")).toHaveValue("1");
      expect(lookup.mock.calls).toEqual([[jan], ["12345678"]]);
      expect(input).toHaveValue("");
    },
  );

  it("TD-1460: 読取り中は途中保存も保存して移動もせず、読取り完了後に両行を保存する", async () => {
    const user = userEvent.setup();
    const save = vi.mocked(commands.saveReceivingDraft);
    save.mockClear();
    renderPage();
    await addFirstProduct(user);
    const late = holdSearch("LATE-001");
    await searchFor(user, "LATE-001");
    await user.click(screen.getByRole("button", { name: "下書きを保存" }));
    expect(screen.getByText(/読み取りが終わってから/)).toBeVisible();
    await user.click(screen.getByRole("button", { name: "入庫一覧に戻る" }));
    await user.click(screen.getByRole("button", { name: "保存して移動" }));
    expect(save).not.toHaveBeenCalled();
    late.resolve(lateOk);
    await screen.findByText(LATE_NAME);
    await user.click(screen.getByRole("button", { name: "下書きを保存" }));
    await screen.findByText("下書き保存済み");
    expect(save.mock.calls[0][0].input.rows.map((row) => row.product_code)).toEqual([
      FIRST_CODE,
      "LATE-001",
    ]);
  });

  it("IME の数字確定直後の Enter を重ねず、同じ番号の次の読取りだけ加算する", async () => {
    const user = userEvent.setup();
    const first = createDeferred<Awaited<ReturnType<typeof commands.lookupProductNumber>>>();
    lookup.mockReturnValueOnce(first.promise).mockResolvedValue({ status: "ok", data: [red] });
    renderPage();
    const input = await screen.findByLabelText(SEARCH_LABEL);
    await user.click(input);
    fireEvent.compositionEnd(input, { target: { value: "０１２３４５６５" } });
    await user.keyboard("{enter}" + jan + "{enter}");
    first.resolve({ status: "ok", data: [red] });
    await settle();
    await waitFor(() => {
      expect(screen.getByLabelText("P-001 の数量")).toHaveValue("2");
    });
    expect(lookup.mock.calls).toEqual([[jan], [jan]]);
  });

  it("番号の照会中に選んだ候補を読取り順に一度だけ追加する", async () => {
    const user = userEvent.setup();
    const first = createDeferred<Awaited<ReturnType<typeof commands.lookupProductNumber>>>();
    lookup.mockReturnValueOnce(first.promise);
    mockSearchProducts.mockResolvedValue(searchResult([blue]));
    renderPage();
    await user.type(await screen.findByLabelText(SEARCH_LABEL), jan + "{enter}布");
    await screen.findByRole("listbox");
    await user.keyboard("{ArrowDown}{enter}");
    first.resolve({ status: "ok", data: [red] });
    await screen.findByLabelText("P-001 の数量");
    await screen.findByLabelText("P-002 の数量");
    expect(screen.getAllByLabelText(/P-00[12] の数量/)).toEqual([
      screen.getByLabelText("P-001 の数量"),
      screen.getByLabelText("P-002 の数量"),
    ]);
    expect(lookup.mock.calls).toEqual([[jan]]);
    expect(mockSearchProducts).toHaveBeenCalledOnce();
  });

  it.each([
    ["候補", searchResult([red, blue])],
    ["0件", searchResult([])],
    ["失敗", lateFailure],
  ] as const)("次の入力中に先の%sは通知し、欄と候補は書き換えない", async (_, response) => {
    const user = userEvent.setup();
    const first = holdSearch("先");
    renderPage();
    await searchFor(user, "先");
    await user.clear(screen.getByLabelText(SEARCH_LABEL));
    await user.keyboard("1234");
    first.resolve(response);
    await settle();
    expect(toast.error).toHaveBeenCalledWith(expect.stringContaining("先"));
    expect(screen.queryByText(/候補から|該当する商品|遅れた検索の失敗/)).toBeNull();
    expect(screen.queryByRole("button", { name: "入庫に追加" })).toBeNull();
    expect(screen.getByLabelText(SEARCH_LABEL)).toHaveValue("1234");
  });

  it.each([
    ["候補", [red, blue]],
    ["廃番", [{ ...red, is_discontinued: true }]],
    ["見つかりません", []],
  ] as const)("連続読取りで先の番号が%sなら番号を通知し次の入力を残す", async (reason, items) => {
    const user = userEvent.setup();
    const first = createDeferred<Awaited<ReturnType<typeof commands.lookupProductNumber>>>();
    lookup.mockReturnValueOnce(first.promise);
    renderPage();
    const input = await screen.findByLabelText(SEARCH_LABEL);
    await user.type(input, jan + "{enter}12");
    first.resolve({ status: "ok", data: [...items] });
    await settle();
    expect(toast.error).toHaveBeenCalledWith(expect.stringContaining(jan));
    expect(toast.error).toHaveBeenCalledWith(expect.stringContaining(reason));
    expect(input).toHaveValue("12");
    expect(screen.queryByLabelText("P-001 の数量")).toBeNull();
  });

  it("照会失敗後は同じ番号を Enter で再検索できる", async () => {
    const user = userEvent.setup();
    lookup
      .mockRejectedValueOnce(new Error("番号取得失敗"))
      .mockResolvedValue({ status: "ok", data: [red] });
    renderPage();
    const input = await screen.findByLabelText(SEARCH_LABEL);
    await user.type(input, jan + "{enter}");
    expect(await screen.findByText(/番号取得失敗/)).toBeVisible();
    expect(input).toHaveValue(jan);
    await user.keyboard("{enter}");
    expect(await screen.findByLabelText("P-001 の数量")).toHaveValue("1");
    expect(lookup.mock.calls).toEqual([[jan], [jan]]);
  });

  it("照会失敗直後に次の番号を読んでも前の番号とつなげない", async () => {
    const user = userEvent.setup();
    lookup
      .mockRejectedValueOnce(new Error("番号取得失敗"))
      .mockResolvedValue({ status: "ok", data: [blue] });
    renderPage();
    await user.type(await screen.findByLabelText(SEARCH_LABEL), jan + "{enter}");
    await screen.findByText(/番号取得失敗/);
    await user.keyboard("12345678{enter}");
    await screen.findByLabelText("P-002 の数量");
    expect(lookup.mock.calls).toEqual([[jan], ["12345678"]]);
  });

  it("0件から新商品を追加するときも有効な検索番号を元JANにしない", async () => {
    const user = userEvent.setup();
    mockSearchProducts.mockResolvedValue(searchResult([]));
    renderPage();
    const input = await screen.findByLabelText(SEARCH_LABEL);
    await user.type(input, jan + "{enter}");
    await screen.findByText("該当する商品がありません");
    expect(input).toHaveValue(jan);
    await user.click(screen.getByRole("button", { name: "＋ 新商品・別の色を追加" }));
    expect(screen.getByLabelText("1行目の元JAN")).toHaveValue("");
  });
});

describe("ReceivingPage stale direct search (UI-02-D19 / REQ-201)", () => {
  it("REQ-201 UI-02-D19 S1 late search success after save success keeps the result panel and allows no second create", async () => {
    const user = userEvent.setup();
    mockCreate.mockResolvedValue(saveOk);
    renderPage();
    await addFirstProduct(user);
    const late = holdSearch("LATE-001");
    await searchFor(user, "LATE-001");

    await user.click(saveButton());
    expect(await screen.findByText(RESULT_TITLE)).toBeInTheDocument();
    late.resolve(lateOk);
    await settle();

    expect(screen.queryByText(LATE_NAME)).toBeNull();
    expect(screen.getByText(RESULT_TITLE)).toBeInTheDocument();
    expect(saveButton()).toBeDisabled();
    expect(mockCreate).toHaveBeenCalledTimes(1);
  });

  it("REQ-201 UI-02-D19 S2 late search success while saving is not added", async () => {
    const user = userEvent.setup();
    const save = createDeferred<CreateResponse>();
    mockCreate.mockReturnValue(save.promise);
    renderPage();
    await addFirstProduct(user);
    const late = holdSearch("LATE-001");
    await searchFor(user, "LATE-001");

    await user.click(saveButton());
    await waitFor(() => {
      expect(mockCreate).toHaveBeenCalledTimes(1);
    });
    late.resolve(lateOk);
    await settle();
    expect(screen.queryByText(LATE_NAME)).toBeNull();

    save.resolve(saveOk);
    expect(await screen.findByText(RESULT_TITLE)).toBeInTheDocument();
    await settle();
    expect(screen.queryByText(LATE_NAME)).toBeNull();
    expect(mockCreate).toHaveBeenCalledTimes(1);
  });

  it("REQ-201 UI-02-D19 S3 late search success after continue is not added and not in the next payload", async () => {
    const user = userEvent.setup();
    mockCreate.mockResolvedValue(saveOk);
    renderPage();
    await addFirstProduct(user);
    const late = holdSearch("LATE-001");
    await searchFor(user, "LATE-001");

    await user.click(saveButton());
    expect(await screen.findByText(RESULT_TITLE)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: CONTINUE_LABEL }));
    late.resolve(lateOk);
    await settle();
    expect(screen.queryByText(LATE_NAME)).toBeNull();

    await addFirstProduct(user);
    await user.click(saveButton());
    await waitFor(() => {
      expect(mockCreate).toHaveBeenCalledTimes(2);
    });
    const secondPayload = JSON.stringify(mockCreate.mock.calls[1][0]);
    expect(secondPayload).toContain(FIRST_CODE);
    expect(secondPayload).not.toContain("LATE-001");
  });

  it("REQ-201 UI-02-D19 S4 late search success after reset is not added", async () => {
    const user = userEvent.setup();
    renderPage();
    await addFirstProduct(user);
    const late = holdSearch("LATE-001");
    await searchFor(user, "LATE-001");

    await user.click(screen.getByRole("button", { name: "未保存の変更を戻す" }));
    await user.click(screen.getByRole("button", { name: "変更を戻す" }));
    expect(screen.queryByText(FIRST_CODE)).toBeNull();
    late.resolve(lateOk);
    await settle();

    expect(screen.queryByText(LATE_NAME)).toBeNull();
  });

  it("REQ-201 UI-02-D19 S5 late search failure after reset shows no message", async () => {
    const user = userEvent.setup();
    renderPage();
    await addFirstProduct(user);
    const late = holdSearch("LATE-001");
    await searchFor(user, "LATE-001");

    await user.click(screen.getByRole("button", { name: "未保存の変更を戻す" }));
    await user.click(screen.getByRole("button", { name: "変更を戻す" }));
    late.resolve(lateFailure);
    await settle();

    expect(screen.queryByText(/遅れた検索の失敗/)).toBeNull();
  });

  it("REQ-201 UI-02-D19 S6 search started before a failed save is discarded and a new search is added", async () => {
    const user = userEvent.setup();
    mockCreate.mockResolvedValue(saveFailed);
    renderPage();
    await addFirstProduct(user);
    const late = holdSearch("LATE-001");
    await searchFor(user, "LATE-001");

    await user.click(saveButton());
    expect(await screen.findByText("保存に失敗しました")).toBeInTheDocument();
    expect(screen.getByLabelText(SEARCH_LABEL)).toHaveValue("LATE-001");
    late.resolve(lateOk);
    await settle();
    expect(screen.queryByText(LATE_NAME)).toBeNull();

    const fresh = holdSearch("NEW-001");
    await searchFor(user, "NEW-001");
    fresh.resolve(
      searchResult([makeMockProductWithRelations({ product_code: "NEW-001", name: NEW_NAME })]),
    );
    expect(await screen.findByText(NEW_NAME)).toBeInTheDocument();
    expect(screen.queryByText(LATE_NAME)).toBeNull();
  });

  it("REQ-201 UI-02-D19 S7 late multi-candidate response after reset shows nothing", async () => {
    const user = userEvent.setup();
    renderPage();
    await addFirstProduct(user);
    const late = holdSearch("LATE-001");
    await searchFor(user, "LATE-001");

    await user.click(screen.getByRole("button", { name: "未保存の変更を戻す" }));
    await user.click(screen.getByRole("button", { name: "変更を戻す" }));
    late.resolve(
      searchResult([
        makeMockProductWithRelations({ product_code: "LATE-001", name: LATE_NAME }),
        makeMockProductWithRelations({ product_code: "LATE-002", name: "遅れて届いた候補" }),
      ]),
    );
    await settle();

    expect(screen.queryByText(LATE_NAME)).toBeNull();
    expect(screen.queryByText("遅れて届いた候補")).toBeNull();
    expect(screen.queryByText(/候補から/)).toBeNull();
  });

  it("REQ-201 UI-02-D19 S7 late no-match response after reset shows nothing", async () => {
    const user = userEvent.setup();
    renderPage();
    await addFirstProduct(user);
    const late = holdSearch("LATE-001");
    await searchFor(user, "LATE-001");

    await user.click(screen.getByRole("button", { name: "未保存の変更を戻す" }));
    await user.click(screen.getByRole("button", { name: "変更を戻す" }));
    late.resolve(searchResult([]));
    await settle();

    expect(screen.queryByText("該当する商品がありません")).toBeNull();
  });

  it("REQ-201 UI-02-D19 S8 a search started after reset is added even if the older one resolves later", async () => {
    const user = userEvent.setup();
    renderPage();
    await addFirstProduct(user);
    const late = holdSearch("LATE-001");
    await searchFor(user, "LATE-001");

    await user.click(screen.getByRole("button", { name: "未保存の変更を戻す" }));
    await user.click(screen.getByRole("button", { name: "変更を戻す" }));
    const fresh = holdSearch("NEW-001");
    await searchFor(user, "NEW-001");
    fresh.resolve(
      searchResult([makeMockProductWithRelations({ product_code: "NEW-001", name: NEW_NAME })]),
    );
    expect(await screen.findByText(NEW_NAME)).toBeInTheDocument();
    late.resolve(lateOk);
    await settle();

    expect(screen.queryByText(LATE_NAME)).toBeNull();
    expect(screen.getByText(NEW_NAME)).toBeInTheDocument();
  });
});
