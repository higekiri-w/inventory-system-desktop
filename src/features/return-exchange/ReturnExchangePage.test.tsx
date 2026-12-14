import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactNode } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import dateTimeSource from "./ReturnExchangePage.tsx?raw";

import { makeMockProductWithRelations } from "@/features/products/lib/test-fixtures";
import { commands, type ReturnLineKey } from "@/lib/bindings";
import { d052InvalidationOracle, expectExactInvalidations } from "@/test/invalidation-oracle";
import { ReturnExchangePage } from "./ReturnExchangePage";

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
    select({ location: { href: "/inventory/return" } }),
}));

vi.mock("sonner", () => ({
  toast: { success: vi.fn(), error: vi.fn(), dismiss: vi.fn() },
}));

vi.mock("@/lib/bindings", () => ({
  commands: {
    listReturns: vi.fn(),
    searchProducts: vi.fn(),
    createReturn: vi.fn(),
    saveReceiptImage: vi.fn(),
  },
}));

const mockListReturns = vi.mocked(commands.listReturns);
const mockSearchProducts = vi.mocked(commands.searchProducts);
const mockCreateReturn = vi.mocked(commands.createReturn);
const mockSaveReceiptImage = vi.mocked(commands.saveReceiptImage);
const mockScrollTo = vi.fn();

// UI-03-D25 の文言（63）
const READ = "読んだ";
const NOT_READ = "読んでいない";
const readDescription =
  "レジでその品のバーコードを読んだ行です。在庫連動の商品は、売上データ（Z004）の取込みで在庫に反映します。レジの資料に載らない商品（POS販売で在庫を減らさない・JAN が無いか 8 桁でも 13 桁でもない・JAN が同じ商品がある）は、この保存で在庫を動かします。";
const notReadDescription =
  "部門キーで打った・差額だけを打った・レジを通していない行です。この保存で在庫を動かします。";
const howToCheckGuide =
  "どの品を読んだか分からないときは、レジを打った人に聞いてください。その日の締めの後なら、レシートの控えの画面でその取引を開くと、行が商品名（バーコードで読んだ）か部門名（部門キーで打った）かを見られます。選び違えたときは、記録の詳細で記録を取り消して入れ直してください。";
const ANSWER_REQUIRED = "レジで読んだかを選んでください";

function createDeferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((promiseResolve) => {
    resolve = promiseResolve;
  });
  return { promise, resolve };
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

function mockDefaultQueries() {
  mockListReturns.mockResolvedValue({
    status: "ok",
    data: { items: [], total_count: 0, page: 1, per_page: 10 },
  });
}

async function addSingleProduct(user: ReturnType<typeof userEvent.setup>) {
  mockSearchProducts.mockResolvedValue({
    status: "ok",
    data: {
      items: [makeMockProductWithRelations({ product_code: "RT-001", name: "返品商品" })],
      total_count: 1,
      page: 1,
      per_page: 10,
    },
  });

  await user.type(await screen.findByLabelText("返品・交換商品検索"), "RT-001{enter}");
  expect(await screen.findByText("RT-001")).toBeInTheDocument();
}

async function addSecondProduct(user: ReturnType<typeof userEvent.setup>) {
  mockSearchProducts.mockResolvedValueOnce({
    status: "ok",
    data: {
      items: [makeMockProductWithRelations({ product_code: "RT-002", name: "返品商品2" })],
      total_count: 1,
      page: 1,
      per_page: 10,
    },
  });
  await user.type(screen.getByLabelText("返品・交換商品検索"), "RT-002{enter}");
  expect(await screen.findByText("RT-002")).toBeInTheDocument();
}

async function switchReturnType(user: ReturnType<typeof userEvent.setup>, name: "返品" | "交換") {
  await user.click(screen.getByLabelText("種別"));
  await user.click(await screen.findByRole("option", { name }));
}

async function switchAddDirection(user: ReturnType<typeof userEvent.setup>, name: "戻り" | "渡し") {
  await user.click(screen.getByLabelText("追加方向"));
  await user.click(await screen.findByRole("option", { name }));
}

// UI-03-D25: 行の選択肢の group は商品名と方向で名指す
function answerGroup(productName: string, direction: "戻り" | "渡し" = "戻り") {
  return screen.getByRole("radiogroup", {
    name: `${productName}（${direction}）をレジで読んだか`,
  });
}

function answerRadio(group: HTMLElement, answer: string) {
  return within(group).getByRole("radio", { name: answer });
}

function rowOfGroup(group: HTMLElement) {
  const row = group.closest("tr");
  if (row === null) throw new Error("expected table row");
  return row;
}

// UI-03-D25: 既定の選択が無いので、保存する test は保存の前に全部の行で答える
async function answerEveryRow(user: ReturnType<typeof userEvent.setup>, answer: string = NOT_READ) {
  for (const group of screen.getAllByRole("radiogroup")) {
    await user.click(answerRadio(group, answer));
  }
}

function saveOk(recordId: number, lines: ReturnLineKey[] = [], idempotentReplay = false) {
  return {
    status: "ok" as const,
    data: {
      record_id: recordId,
      created: !idempotentReplay,
      idempotent_replay: idempotentReplay,
      stock_warnings: [],
      stock_applied_lines: lines,
    },
  };
}

function dropReceipt(file: File) {
  fireEvent.drop(screen.getByTestId("file-picker-dropzone"), {
    dataTransfer: { files: [file] },
  });
}

function expectNoRegistrationGuidance() {
  expect(screen.queryByRole("link", { name: "商品登録へ進む" })).not.toBeInTheDocument();
  expect(screen.queryByText(/未登録商品の場合は/)).not.toBeInTheDocument();
  expect(screen.queryByText(/この画面の入力は残りません/)).not.toBeInTheDocument();
}

beforeEach(() => {
  mockScrollTo.mockReset();
  vi.stubGlobal("scrollTo", mockScrollTo);
  vi.spyOn(URL, "createObjectURL").mockReturnValue("blob:receipt-preview");
  mockListReturns.mockReset();
  mockSearchProducts.mockReset();
  mockCreateReturn.mockReset();
  mockSaveReceiptImage.mockReset();
  mockDefaultQueries();
});

const noMatches = {
  status: "ok" as const,
  data: { items: [], total_count: 0, page: 1, per_page: 10 },
};

describe("ReturnExchangePage (UI-03 / REQ-202)", () => {
  it("UI-03-D25 (U8): 明細表の上に 2 つの答えの説明と確かめ方の案内を文で出し、案内に link・ボタンは無い。新しい行は未選択", async () => {
    const user = userEvent.setup();
    renderWithClient(<ReturnExchangePage />);
    // header の欄は置かない
    expect(screen.queryByText("レジでの戻し方")).not.toBeInTheDocument();
    await addSingleProduct(user);

    const guide = screen.getByRole("region", { name: "レジで読んだかの答え方" });
    expect(within(guide).getByText("取込みで反映")).toBeInTheDocument();
    expect(within(guide).getByText("この保存で反映")).toBeInTheDocument();
    expect(within(guide).getByText(readDescription)).toBeInTheDocument();
    expect(within(guide).getByText(notReadDescription)).toBeInTheDocument();
    expect(within(guide).getByText(howToCheckGuide)).toBeInTheDocument();
    // TD-1021: 案内は文だけで、画面を離れる link・画面を移るボタンを置かない
    expect(within(guide).queryByRole("link")).not.toBeInTheDocument();
    expect(within(guide).queryByRole("button")).not.toBeInTheDocument();
    // 説明は明細表（問い）より前にある
    const table = rowOfGroup(answerGroup("返品商品")).closest("table");
    if (table === null) throw new Error("expected table");
    expect(guide.compareDocumentPosition(table) & Node.DOCUMENT_POSITION_FOLLOWING).not.toBe(0);

    const group = answerGroup("返品商品");
    expect(within(group).getAllByRole("radio")).toHaveLength(2);
    expect(answerRadio(group, READ)).not.toBeChecked();
    expect(answerRadio(group, NOT_READ)).not.toBeChecked();

    await user.click(answerRadio(group, NOT_READ));
    expect(answerRadio(group, NOT_READ)).toBeChecked();
    expect(answerRadio(group, READ)).not.toBeChecked();
    await user.click(answerRadio(group, READ));
    expect(answerRadio(group, READ)).toBeChecked();
    expect(answerRadio(group, NOT_READ)).not.toBeChecked();
  });

  it("UI-03-D25 (U3): 答えていない行があると、その行の近くに error を出して createReturn を呼ばず、選ぶと消える", async () => {
    const user = userEvent.setup();
    renderWithClient(<ReturnExchangePage />);
    await addSingleProduct(user);
    await addSecondProduct(user);
    await user.click(answerRadio(answerGroup("返品商品"), READ));

    await user.click(screen.getByRole("button", { name: "返品・交換を保存" }));

    const error = await screen.findByText(ANSWER_REQUIRED);
    const unanswered = answerGroup("返品商品2");
    expect(rowOfGroup(unanswered)).toContainElement(error);
    expect(unanswered).toHaveAttribute("aria-describedby", error.id);
    expect(unanswered).toHaveAttribute("aria-invalid", "true");
    expect(
      within(rowOfGroup(answerGroup("返品商品"))).queryByText(ANSWER_REQUIRED),
    ).not.toBeInTheDocument();
    expect(mockCreateReturn).not.toHaveBeenCalled();
    expect(mockScrollTo).not.toHaveBeenCalled();

    await user.click(answerRadio(answerGroup("返品商品2"), NOT_READ));
    expect(screen.queryByText(ANSWER_REQUIRED)).not.toBeInTheDocument();
  });

  it.each([
    [READ, NOT_READ, true, false],
    [NOT_READ, READ, false, true],
  ] as const)(
    "UI-03-D25 (U4): 交換の戻りを「%s」、渡しを「%s」にして保存すると、行ごとの register_processed を送る",
    async (inAnswer, outAnswer, inExpected, outExpected) => {
      const user = userEvent.setup();
      mockCreateReturn.mockResolvedValue(saveOk(40));
      renderWithClient(<ReturnExchangePage />);
      await switchReturnType(user, "交換");
      await addSingleProduct(user);
      await switchAddDirection(user, "渡し");
      await addSecondProduct(user);
      await user.click(answerRadio(answerGroup("返品商品", "戻り"), inAnswer));
      await user.click(answerRadio(answerGroup("返品商品2", "渡し"), outAnswer));
      await user.click(screen.getByRole("button", { name: "返品・交換を保存" }));

      await waitFor(() => {
        expect(mockCreateReturn).toHaveBeenCalledTimes(1);
      });
      const request = mockCreateReturn.mock.calls[0][0];
      expect(request).not.toHaveProperty("register_processed");
      expect(request.items).toEqual([
        { product_code: "RT-001", direction: "in", quantity: 1, register_processed: inExpected },
        { product_code: "RT-002", direction: "out", quantity: 1, register_processed: outExpected },
      ]);
    },
  );

  it("UI-03-D25・D11 (U4): 同じ商品 + 方向の再追加は数量を足し、行の答えを保つ", async () => {
    const user = userEvent.setup();
    renderWithClient(<ReturnExchangePage />);
    await addSingleProduct(user);
    await user.click(answerRadio(answerGroup("返品商品"), READ));

    await user.type(screen.getByLabelText("返品・交換商品検索"), "RT-001{enter}");

    await waitFor(() => {
      expect(screen.getByLabelText("RT-001 の数量")).toHaveValue(2);
    });
    expect(answerRadio(answerGroup("返品商品"), READ)).toBeChecked();
  });

  it.each([false, true])(
    "UI-03-D25・D15 (U5): 同じ商品の戻りと渡しを、stock_applied_lines の行の鍵どおりに別々に出す（idempotent_replay=%s）",
    async (idempotentReplay) => {
      const user = userEvent.setup();
      mockCreateReturn.mockResolvedValue(
        saveOk(41, [{ product_code: "RT-001", direction: "out" }], idempotentReplay),
      );
      renderWithClient(<ReturnExchangePage />);
      await switchReturnType(user, "交換");
      await addSingleProduct(user);
      await switchAddDirection(user, "渡し");
      await user.type(screen.getByLabelText("返品・交換商品検索"), "RT-001{enter}");
      await user.click(
        answerRadio(
          await screen.findByRole("radiogroup", { name: "返品商品（渡し）をレジで読んだか" }),
          NOT_READ,
        ),
      );
      await user.click(answerRadio(answerGroup("返品商品", "戻り"), READ));
      await user.click(screen.getByRole("button", { name: "返品・交換を保存" }));

      const resultRegion = await screen.findByRole("region", { name: "保存結果" });
      const savedTable = within(resultRegion).getByRole("table", { name: "保存した商品" });
      expect(
        within(savedTable)
          .getAllByRole("columnheader")
          .map((cell) => cell.textContent),
      ).toEqual(["商品コード", "商品名", "方向", "レジで読んだか", "在庫の反映"]);
      const cellsOf = (direction: string) => {
        const row = within(savedTable).getByText(direction).closest("tr");
        if (row === null) throw new Error("expected table row");
        return within(row)
          .getAllByRole("cell")
          .map((cell) => cell.textContent);
      };
      expect(cellsOf("戻り（在庫+）")).toEqual([
        "RT-001",
        "返品商品",
        "戻り（在庫+）",
        "読んだ",
        "取込みで反映",
      ]);
      expect(cellsOf("渡し（在庫-）")).toEqual([
        "RT-001",
        "返品商品",
        "渡し（在庫-）",
        "読んでいない",
        "この保存で反映",
      ]);
    },
  );

  it.each([false, true])(
    "UI-03-D25・D15 (U5): 別の商品の同じ方向で、両方「読んだ」でも stock_applied_lines の商品だけを「この保存で反映」と出す（idempotent_replay=%s）",
    async (idempotentReplay) => {
      const user = userEvent.setup();
      mockCreateReturn.mockResolvedValue(
        saveOk(42, [{ product_code: "RT-002", direction: "in" }], idempotentReplay),
      );
      renderWithClient(<ReturnExchangePage />);
      await addSingleProduct(user);
      await addSecondProduct(user);
      await answerEveryRow(user, READ);
      await user.click(screen.getByRole("button", { name: "返品・交換を保存" }));

      const resultRegion = await screen.findByRole("region", { name: "保存結果" });
      const savedTable = within(resultRegion).getByRole("table", { name: "保存した商品" });
      const cellsOf = (code: string) => {
        const row = within(savedTable).getByText(code).closest("tr");
        if (row === null) throw new Error("expected table row");
        return within(row)
          .getAllByRole("cell")
          .map((cell) => cell.textContent);
      };
      expect(cellsOf("RT-001")).toEqual([
        "RT-001",
        "返品商品",
        "戻り（在庫+）",
        "読んだ",
        "取込みで反映",
      ]);
      expect(cellsOf("RT-002")).toEqual([
        "RT-002",
        "返品商品2",
        "戻り（在庫+）",
        "読んだ",
        "この保存で反映",
      ]);
    },
  );

  it.each([
    [READ, [{ product_code: "RT-001", direction: "in" }], true],
    [READ, [], false],
    [NOT_READ, [{ product_code: "RT-001", direction: "in" }], true],
    // 条件は行の答えでなく BIZ の結果の列（答えから作ると、この組で在庫系を invalidate する）
    [NOT_READ, [], false],
  ] as const)(
    "UI-03-D17・D25 (U7): 「%s」で列 %j なら在庫系 consumer の invalidation は returnExchange(%s) と一致する",
    async (answer, lines, stockApplied) => {
      const user = userEvent.setup();
      mockCreateReturn.mockResolvedValue(saveOk(30, [...lines]));

      const { queryClient } = renderWithClient(<ReturnExchangePage />);
      const invalidateSpy = vi.spyOn(queryClient, "invalidateQueries");
      await addSingleProduct(user);
      await answerEveryRow(user, answer);
      await user.click(screen.getByRole("button", { name: "返品・交換を保存" }));

      await waitFor(() => {
        expect(mockScrollTo).toHaveBeenCalledWith({ top: 0, left: 0, behavior: "smooth" });
      });
      expect(await screen.findByText("返品・交換を保存しました")).toBeInTheDocument();
      expect(screen.getByRole("link", { name: "詳細を見る" })).toHaveAttribute(
        "href",
        "/inventory/return/records/30?returnTo=%2Finventory%2Freturn",
      );
      await waitFor(() => {
        expectExactInvalidations(
          invalidateSpy.mock.calls,
          d052InvalidationOracle.returnExchange(stockApplied),
        );
      });
    },
  );

  it("UI-03-D25 (U9a): 行の方向を変えて合算した行は未選択に戻り、答えるまで保存で止まる。他の行の答えは残る", async () => {
    const user = userEvent.setup();
    mockCreateReturn.mockResolvedValue(saveOk(43));
    renderWithClient(<ReturnExchangePage />);
    // A の戻り〈読んだ〉・A の渡し〈読んでいない〉・B の渡し〈読んだ〉
    await switchReturnType(user, "交換");
    await addSingleProduct(user);
    await switchAddDirection(user, "渡し");
    await user.type(screen.getByLabelText("返品・交換商品検索"), "RT-001{enter}");
    await screen.findByRole("radiogroup", { name: "返品商品（渡し）をレジで読んだか" });
    await addSecondProduct(user);
    await user.click(answerRadio(answerGroup("返品商品", "戻り"), READ));
    await user.click(answerRadio(answerGroup("返品商品", "渡し"), NOT_READ));
    await user.click(answerRadio(answerGroup("返品商品2", "渡し"), READ));

    // A の渡しの行を戻りへ変える（A の戻りと合算する）
    await user.click(screen.getAllByLabelText("RT-001 の方向")[1]);
    await user.click(await screen.findByRole("option", { name: "戻り（在庫+）" }));

    await waitFor(() => {
      expect(screen.getAllByLabelText("RT-001 の数量")).toHaveLength(1);
    });
    expect(screen.getByLabelText("RT-001 の数量")).toHaveValue(2);
    const merged = answerGroup("返品商品", "戻り");
    expect(answerRadio(merged, READ)).not.toBeChecked();
    expect(answerRadio(merged, NOT_READ)).not.toBeChecked();
    expect(answerRadio(answerGroup("返品商品2", "渡し"), READ)).toBeChecked();

    await user.click(screen.getByRole("button", { name: "返品・交換を保存" }));
    const error = await screen.findByText(ANSWER_REQUIRED);
    expect(rowOfGroup(answerGroup("返品商品", "戻り"))).toContainElement(error);
    expect(mockCreateReturn).not.toHaveBeenCalled();

    await user.click(answerRadio(answerGroup("返品商品", "戻り"), NOT_READ));
    await user.click(screen.getByRole("button", { name: "返品・交換を保存" }));
    await waitFor(() => {
      expect(mockCreateReturn).toHaveBeenCalledTimes(1);
    });
    expect(mockCreateReturn.mock.calls[0][0].items).toEqual([
      { product_code: "RT-001", direction: "in", quantity: 2, register_processed: false },
      { product_code: "RT-002", direction: "out", quantity: 1, register_processed: true },
    ]);
  });

  it("UI-03-D25 (U9b): 種別を交換から返品へ変えて戻りへ移った行は全部未選択に戻り、答えるまで保存で止まる", async () => {
    const user = userEvent.setup();
    mockCreateReturn.mockResolvedValue(saveOk(44));
    renderWithClient(<ReturnExchangePage />);
    await switchReturnType(user, "交換");
    await switchAddDirection(user, "渡し");
    await addSingleProduct(user);
    await addSecondProduct(user);
    await user.click(answerRadio(answerGroup("返品商品", "渡し"), READ));
    await user.click(answerRadio(answerGroup("返品商品2", "渡し"), NOT_READ));

    await switchReturnType(user, "返品");

    for (const name of ["返品商品", "返品商品2"]) {
      const group = await screen.findByRole("radiogroup", {
        name: `${name}（戻り）をレジで読んだか`,
      });
      expect(answerRadio(group, READ)).not.toBeChecked();
      expect(answerRadio(group, NOT_READ)).not.toBeChecked();
    }
    await user.click(screen.getByRole("button", { name: "返品・交換を保存" }));
    expect(await screen.findAllByText(ANSWER_REQUIRED)).toHaveLength(2);
    expect(mockCreateReturn).not.toHaveBeenCalled();

    await user.click(answerRadio(answerGroup("返品商品"), NOT_READ));
    await user.click(answerRadio(answerGroup("返品商品2"), READ));
    await user.click(screen.getByRole("button", { name: "返品・交換を保存" }));
    await waitFor(() => {
      expect(mockCreateReturn).toHaveBeenCalledTimes(1);
    });
    expect(mockCreateReturn.mock.calls[0][0].items).toEqual([
      { product_code: "RT-001", direction: "in", quantity: 1, register_processed: false },
      { product_code: "RT-002", direction: "in", quantity: 1, register_processed: true },
    ]);
  });

  it("UI-03-D25: 続けて返品・交換では明細が空に戻り、足し直した行は未選択", async () => {
    const user = userEvent.setup();
    mockCreateReturn.mockResolvedValue(saveOk(42, [{ product_code: "RT-001", direction: "in" }]));
    renderWithClient(<ReturnExchangePage />);
    await addSingleProduct(user);
    await answerEveryRow(user);
    await user.click(screen.getByRole("button", { name: "返品・交換を保存" }));
    await user.click(await screen.findByRole("button", { name: "続けて返品・交換" }));

    expect(screen.getByText("返品・交換する商品がありません")).toBeInTheDocument();
    expect(screen.queryByRole("radiogroup")).not.toBeInTheDocument();
    await addSingleProduct(user);
    const group = answerGroup("返品商品");
    expect(answerRadio(group, READ)).not.toBeChecked();
    expect(answerRadio(group, NOT_READ)).not.toBeChecked();
  });

  // T4 (UI-03-D22): recent list returnTo contract.
  it("REQ-202/REQ-206: recent list exposes all-history and detail links", async () => {
    mockListReturns.mockResolvedValue({
      status: "ok",
      data: {
        items: [
          {
            id: 30,
            return_date: "2026-06-27",
            return_type: "return",
            note: "袋破れ",
            created_at: "2026-06-27T10:00:00",
            canceled_at: null,
          },
        ],
        total_count: 1,
        page: 1,
        per_page: 5,
      },
    });

    renderWithClient(<ReturnExchangePage />);

    expect(await screen.findByText("袋破れ")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "すべての履歴を見る" })).toHaveAttribute(
      "href",
      "/inventory/records?recordType=return_record",
    );
    expect(screen.getByRole("link", { name: "詳細を見る" })).toHaveAttribute(
      "href",
      "/inventory/return/records/30?returnTo=%2Finventory%2Freturn",
    );
  });

  it("REQ-202/UI-03-D19: note is multiline and visible in the saved result", async () => {
    const user = userEvent.setup();
    mockCreateReturn.mockResolvedValue(saveOk(36));

    renderWithClient(<ReturnExchangePage />);
    const noteField = await screen.findByLabelText("備考");
    expect(noteField.tagName).toBe("TEXTAREA");
    await user.type(noteField, "サイズ交換のため確認済み");
    await addSingleProduct(user);
    await answerEveryRow(user);
    await user.click(screen.getByRole("button", { name: "返品・交換を保存" }));

    await waitFor(() => {
      expect(mockCreateReturn).toHaveBeenCalled();
    });
    expect(mockCreateReturn.mock.calls[0][0].note).toBe("サイズ交換のため確認済み");
    const resultRegion = await screen.findByRole("region", { name: "保存結果" });
    expect(within(resultRegion).getByText("備考")).toBeInTheDocument();
    expect(within(resultRegion).getByText("サイズ交換のため確認済み")).toBeInTheDocument();
  });

  it("REQ-208 / 65 §65.5b（T12）: 直近の一覧は取り消した行だけに「取消済み」を文字で出す", async () => {
    mockListReturns.mockResolvedValue({
      status: "ok",
      data: {
        items: [
          {
            id: 31,
            return_date: "2026-11-18",
            return_type: "return",
            note: null,
            created_at: "2026-11-18T10:00:00",
            canceled_at: "2026-11-21T10:00:00",
          },
          {
            id: 30,
            return_date: "2026-11-17",
            return_type: "return",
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

    renderWithClient(<ReturnExchangePage />);

    const recentRegion = await screen.findByRole("region", { name: "直近の返品・交換" });
    const canceled = (await within(recentRegion).findByText("2026-11-18")).closest("tr");
    const active = within(recentRegion).getByText("2026-11-17").closest("tr");
    if (canceled === null || active === null) throw new Error("expected table rows");
    expect(within(canceled).getByText("取消済み")).toBeInTheDocument();
    expect(within(active).queryByText("取消済み")).not.toBeInTheDocument();
  });

  it("REQ-202/REQ-206/UI-03-D19: recent list shows note text and fallback", async () => {
    mockListReturns.mockResolvedValue({
      status: "ok",
      data: {
        items: [
          {
            id: 30,
            return_date: "2026-06-27",
            return_type: "return",
            note: "袋破れ",
            created_at: "2026-06-27T10:00:00",
            canceled_at: null,
          },
          {
            id: 31,
            return_date: "2026-06-28",
            return_type: "exchange",
            note: null,
            created_at: "2026-06-28T11:00:00",
            canceled_at: null,
          },
        ],
        total_count: 2,
        page: 1,
        per_page: 10,
      },
    });

    renderWithClient(<ReturnExchangePage />);

    const recentRegion = await screen.findByRole("region", { name: "直近の返品・交換" });
    expect(await within(recentRegion).findByText("袋破れ")).toBeInTheDocument();
    // ⑰ SC6 / UIDISP-D6: 記録日時セルの書体契約。
    expect(within(recentRegion).getByRole("cell", { name: "2026-06-27 10:00:00" })).toHaveClass(
      "font-mono",
      "tabular-nums",
    );
    expect(within(recentRegion).getByText("—")).toBeInTheDocument();
    expect(within(recentRegion).queryByText("備考なし")).not.toBeInTheDocument();
    // UI-03-D25 (U6): 最近の一覧は記録ごとの答えの列を持たない（行の答えは詳細で読む）
    expect(
      within(recentRegion)
        .getAllByRole("columnheader")
        .map((cell) => cell.textContent),
    ).toEqual(["返品日", "種別", "備考", "記録日時", "操作"]);
  });

  it("UI-03-D19: 保存結果の空備考は「—」で出す", async () => {
    const user = userEvent.setup();
    mockCreateReturn.mockResolvedValue(saveOk(32));

    renderWithClient(<ReturnExchangePage />);
    await addSingleProduct(user);
    await answerEveryRow(user, READ);
    await user.click(screen.getByRole("button", { name: "返品・交換を保存" }));

    expect(await screen.findByText("返品・交換を保存しました")).toBeInTheDocument();
    const resultRegion = screen.getByRole("region", { name: "保存結果" });
    expect(within(resultRegion).getByText("—")).toBeInTheDocument();
    expect(within(resultRegion).queryByText("備考なし")).not.toBeInTheDocument();
  });

  it("can add the same product as both return-in and exchange-out rows", async () => {
    const user = userEvent.setup();
    renderWithClient(<ReturnExchangePage />);
    mockSearchProducts.mockResolvedValue({
      status: "ok",
      data: {
        items: [makeMockProductWithRelations({ product_code: "RT-001", name: "返品商品" })],
        total_count: 1,
        page: 1,
        per_page: 10,
      },
    });

    await user.click(screen.getByLabelText("種別"));
    await user.click(await screen.findByRole("option", { name: "交換" }));
    await user.type(await screen.findByLabelText("返品・交換商品検索"), "RT-001{enter}");
    await user.click(screen.getByLabelText("追加方向"));
    await user.click(await screen.findByRole("option", { name: "渡し" }));
    await user.type(screen.getByLabelText("返品・交換商品検索"), "RT-001{enter}");

    expect(screen.getAllByText("RT-001")).toHaveLength(2);
    expect(screen.getAllByLabelText("RT-001 の数量")).toHaveLength(2);
  });

  it("shows receipt preview and rotates idempotency key after removing an image following failure", async () => {
    const user = userEvent.setup();
    mockSaveReceiptImage.mockResolvedValue({
      status: "ok",
      data: { relative_path: "images/receipts/receipt.png" },
    });
    mockCreateReturn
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
      .mockResolvedValueOnce(saveOk(33));

    renderWithClient(<ReturnExchangePage />);
    await addSingleProduct(user);
    const file = new File(["receipt"], "receipt.png", { type: "image/png" });
    dropReceipt(file);

    expect(await screen.findByAltText("選択したレシート画像")).toHaveAttribute(
      "src",
      "blob:receipt-preview",
    );
    await answerEveryRow(user);
    await user.click(screen.getByRole("button", { name: "返品・交換を保存" }));
    expect(
      await screen.findByText("一時的なエラー。詳細は診断ログに記録されています。"),
    ).toBeInTheDocument();
    await waitFor(() => {
      expect(mockScrollTo).toHaveBeenCalledWith({ top: 0, left: 0, behavior: "smooth" });
    });
    const firstKey = mockCreateReturn.mock.calls[0][0].idempotency_key;

    await user.click(screen.getByRole("button", { name: "レシート画像を削除" }));
    expect(screen.queryByText("receipt.png")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "返品・交換を保存" }));

    await waitFor(() => {
      expect(mockCreateReturn).toHaveBeenCalledTimes(2);
    });
    expect(mockCreateReturn.mock.calls[1][0].idempotency_key).not.toBe(firstKey);
    expect(mockCreateReturn.mock.calls[1][0].receipt_image_path).toBeNull();
  });

  it("validates rows before saving a receipt image", async () => {
    const user = userEvent.setup();
    mockSaveReceiptImage.mockResolvedValue({
      status: "ok",
      data: { relative_path: "images/receipts/invalid.png" },
    });

    renderWithClient(<ReturnExchangePage />);
    await addSingleProduct(user);
    await user.click(screen.getByLabelText("種別"));
    await user.click(await screen.findByRole("option", { name: "交換" }));
    const file = new File(["receipt"], "invalid.png", { type: "image/png" });
    dropReceipt(file);
    expect(await screen.findByText("invalid.png")).toBeInTheDocument();
    await answerEveryRow(user);
    await user.click(screen.getByRole("button", { name: "返品・交換を保存" }));

    expect(
      await screen.findByText("交換では戻り明細と渡し明細がそれぞれ必要です"),
    ).toBeInTheDocument();
    expect(mockSaveReceiptImage).not.toHaveBeenCalled();
    expect(mockCreateReturn).not.toHaveBeenCalled();
  });

  it("rotates idempotency key when adding an image after a create failure", async () => {
    const user = userEvent.setup();
    mockSaveReceiptImage.mockResolvedValue({
      status: "ok",
      data: { relative_path: "images/receipts/added-after-failure.png" },
    });
    mockCreateReturn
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
      .mockResolvedValueOnce(saveOk(34));

    renderWithClient(<ReturnExchangePage />);
    await addSingleProduct(user);
    await answerEveryRow(user);
    await user.click(screen.getByRole("button", { name: "返品・交換を保存" }));
    expect(
      await screen.findByText("一時的なエラー。詳細は診断ログに記録されています。"),
    ).toBeInTheDocument();
    const firstKey = mockCreateReturn.mock.calls[0][0].idempotency_key;

    const file = new File(["receipt"], "added-after-failure.png", { type: "image/png" });
    dropReceipt(file);
    expect(await screen.findByText("added-after-failure.png")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "返品・交換を保存" }));

    await waitFor(() => {
      expect(mockCreateReturn).toHaveBeenCalledTimes(2);
    });
    expect(mockCreateReturn.mock.calls[1][0].idempotency_key).not.toBe(firstKey);
    expect(mockCreateReturn.mock.calls[1][0].receipt_image_path).toBe(
      "images/receipts/added-after-failure.png",
    );
  });

  it("UI-03-D9: 該当なしと同文の検索失敗では商品登録を案内せず再試行できる", async () => {
    const user = userEvent.setup();
    renderWithClient(<ReturnExchangePage />);
    await addSingleProduct(user);
    const input = screen.getByLabelText("返品・交換商品検索");
    mockSearchProducts.mockResolvedValueOnce(noMatches);
    await user.type(input, "X{enter}");
    expect(await screen.findByText(/この画面の入力は残りません/)).toBeInTheDocument();
    expect(screen.getByText(/未登録商品の場合は/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "商品登録へ進む" })).toHaveAttribute(
      "href",
      "/products/new",
    );

    const pending = createDeferred<Awaited<ReturnType<typeof commands.searchProducts>>>();
    mockSearchProducts.mockReturnValueOnce(pending.promise);
    await user.type(input, "{enter}");
    expectNoRegistrationGuidance();
    expect(screen.queryByText("該当する商品がありません")).not.toBeInTheDocument();
    pending.resolve({
      status: "error",
      error: {
        kind: "validation",
        message: "該当する商品がありません",
        field: null,
        error_id: null,
        stocktake_recovery: null,
      },
    });
    expect(await screen.findByText("該当する商品がありません")).toBeInTheDocument();
    expectNoRegistrationGuidance();
    expect(screen.getByLabelText("RT-001 の数量")).toBeInTheDocument();

    await user.type(input, "{enter}");
    await waitFor(() => {
      expect(screen.getByLabelText("RT-001 の数量")).toHaveValue(2);
    });
    expect(screen.queryByText("該当する商品がありません")).not.toBeInTheDocument();
  });

  it("UI-03-D9: 未編集・日付のみの該当なしと、リセット・再マウントでの案内の解除", async () => {
    const user = userEvent.setup();
    const { unmount } = renderWithClient(<ReturnExchangePage />);
    expectNoRegistrationGuidance();
    const input = screen.getByLabelText("返品・交換商品検索");
    mockSearchProducts.mockResolvedValue(noMatches);
    await user.type(input, "X{enter}");
    expect(await screen.findByRole("link", { name: "商品登録へ進む" })).toBeInTheDocument();
    expect(screen.queryByText(/この画面の入力は残りません/)).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "リセット" }));
    expectNoRegistrationGuidance();
    expect(screen.queryByText("該当する商品がありません")).not.toBeInTheDocument();

    fireEvent.change(screen.getByLabelText("返品日"), { target: { value: "2024-01-01" } });
    await user.type(input, "X{enter}");
    expect(await screen.findByRole("link", { name: "商品登録へ進む" })).toBeInTheDocument();
    expect(screen.queryByText(/この画面の入力は残りません/)).not.toBeInTheDocument();

    unmount();
    renderWithClient(<ReturnExchangePage />);
    expectNoRegistrationGuidance();
    expect(screen.queryByText("該当する商品がありません")).not.toBeInTheDocument();
  });

  it("hides product registration recovery link while a save is pending", async () => {
    const user = userEvent.setup();
    const deferred = createDeferred<Awaited<ReturnType<typeof commands.createReturn>>>();
    mockCreateReturn.mockReturnValue(deferred.promise);

    renderWithClient(<ReturnExchangePage />);
    await addSingleProduct(user);
    mockSearchProducts.mockResolvedValueOnce(noMatches);
    await user.type(screen.getByLabelText("返品・交換商品検索"), "NO-HIT{enter}");

    expect(await screen.findByText("該当する商品がありません")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "商品登録へ進む" })).toBeInTheDocument();
    await answerEveryRow(user);
    await user.click(screen.getByRole("button", { name: "返品・交換を保存" }));

    expect(await screen.findByRole("button", { name: "保存中..." })).toBeDisabled();
    expect(screen.queryByRole("link", { name: "商品登録へ進む" })).not.toBeInTheDocument();

    deferred.resolve({
      status: "error",
      error: {
        kind: "internal",
        message: "一時的なエラー",
        field: null,
        error_id: null,
        stocktake_recovery: null,
      },
    });
    expect(
      await screen.findByText("一時的なエラー。詳細は診断ログに記録されています。"),
    ).toBeInTheDocument();
  });

  it("retry after create failure reuses saved receipt path without saving the same image again", async () => {
    const user = userEvent.setup();
    mockSaveReceiptImage.mockResolvedValue({
      status: "ok",
      data: { relative_path: "images/receipts/receipt.png" },
    });
    mockCreateReturn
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
      .mockResolvedValueOnce(saveOk(31));

    renderWithClient(<ReturnExchangePage />);
    await addSingleProduct(user);
    const file = new File(["receipt"], "receipt.png", { type: "image/png" });
    dropReceipt(file);
    expect(await screen.findByText("receipt.png")).toBeInTheDocument();

    await answerEveryRow(user);
    await user.click(screen.getByRole("button", { name: "返品・交換を保存" }));
    expect(
      await screen.findByText("一時的なエラー。詳細は診断ログに記録されています。"),
    ).toBeInTheDocument();
    const firstKey = mockCreateReturn.mock.calls[0][0].idempotency_key;
    await user.click(screen.getByRole("button", { name: "返品・交換を保存" }));

    await waitFor(() => {
      expect(mockCreateReturn).toHaveBeenCalledTimes(2);
    });
    expect(mockSaveReceiptImage).toHaveBeenCalledTimes(1);
    expect(mockCreateReturn.mock.calls[1][0].idempotency_key).toBe(firstKey);
    expect(mockCreateReturn.mock.calls[1][0]).toMatchObject({
      receipt_image_path: "images/receipts/receipt.png",
    });
  });

  it("rotates idempotency key when editing note after a create failure", async () => {
    const user = userEvent.setup();
    mockCreateReturn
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
      .mockResolvedValueOnce(saveOk(35));

    renderWithClient(<ReturnExchangePage />);
    await addSingleProduct(user);
    await answerEveryRow(user);
    await user.click(screen.getByRole("button", { name: "返品・交換を保存" }));
    expect(
      await screen.findByText("一時的なエラー。詳細は診断ログに記録されています。"),
    ).toBeInTheDocument();
    const firstKey = mockCreateReturn.mock.calls[0][0].idempotency_key;

    await user.type(screen.getByLabelText("備考"), "備考を追記");
    await user.click(screen.getByRole("button", { name: "返品・交換を保存" }));

    await waitFor(() => {
      expect(mockCreateReturn).toHaveBeenCalledTimes(2);
    });
    expect(mockCreateReturn.mock.calls[1][0].idempotency_key).not.toBe(firstKey);
    expect(mockCreateReturn.mock.calls[1][0].note).toBe("備考を追記");
  });

  it("keeps return rows fixed to return-in direction", async () => {
    const user = userEvent.setup();
    renderWithClient(<ReturnExchangePage />);
    await addSingleProduct(user);

    // L8-D6: disabled な trigger は開けないため選択肢構成を happy-dom で検証できない
    // （選択肢は「戻り」「渡し」を常時2件描画、到達不能性は disabled に一本化、L3-only）。
    // ここでは disabled 状態そのものだけを assert する。
    expect(screen.getByLabelText("追加方向")).toBeDisabled();
    expect(screen.getByLabelText("RT-001 の方向")).toBeDisabled();
  });

  it("SC10a/SC10b: 種別・追加方向selectはSelect combobox（data-slot=select-trigger）である", async () => {
    const user = userEvent.setup();
    renderWithClient(<ReturnExchangePage />);

    const typeTrigger = screen.getByLabelText("種別");
    expect(typeTrigger).toHaveAttribute("data-slot", "select-trigger");
    expect(typeTrigger.tagName).toBe("BUTTON");

    await user.click(typeTrigger);
    await user.click(await screen.findByRole("option", { name: "交換" }));

    const directionTrigger = screen.getByLabelText("追加方向");
    expect(directionTrigger).toHaveAttribute("data-slot", "select-trigger");
    expect(directionTrigger.tagName).toBe("BUTTON");
    expect(directionTrigger).not.toBeDisabled();

    await user.click(directionTrigger);
    expect(await screen.findByRole("option", { name: "戻り" })).toBeInTheDocument();
    expect(screen.getByRole("option", { name: "渡し" })).toBeInTheDocument();
  });

  it("SC10c: per-row の方向selectは他行の表示値へ波及しない（L8-D3）", async () => {
    const user = userEvent.setup();
    renderWithClient(<ReturnExchangePage />);

    await user.click(screen.getByLabelText("種別"));
    await user.click(await screen.findByRole("option", { name: "交換" }));
    await addSingleProduct(user);
    mockSearchProducts.mockResolvedValueOnce({
      status: "ok",
      data: {
        items: [makeMockProductWithRelations({ product_code: "RT-002", name: "返品商品2" })],
        total_count: 1,
        page: 1,
        per_page: 10,
      },
    });
    await user.type(screen.getByLabelText("返品・交換商品検索"), "RT-002{enter}");
    expect(await screen.findByLabelText("RT-002 の方向")).toBeInTheDocument();

    expect(screen.getByLabelText("RT-001 の方向")).toHaveTextContent("戻り（在庫+）");
    expect(screen.getByLabelText("RT-002 の方向")).toHaveTextContent("戻り（在庫+）");

    // rowKey に direction が含まれるため選択後は行が再マウントされる
    // （key 変化）— DOM 参照を使い回さず選択後に再取得する。
    await user.click(screen.getByLabelText("RT-001 の方向"));
    await user.click(await screen.findByRole("option", { name: "渡し（在庫-）" }));

    expect(screen.getByLabelText("RT-001 の方向")).toHaveTextContent("渡し（在庫-）");
    expect(screen.getByLabelText("RT-002 の方向")).toHaveTextContent("戻り（在庫+）");

    // row 2 自身の select を直接操作しても row 2 だけが変わること
    // （"常に rows[0] を書き換える" mutant を kill する）。
    await user.click(screen.getByLabelText("RT-002 の方向"));
    await user.click(await screen.findByRole("option", { name: "渡し（在庫-）" }));

    expect(screen.getByLabelText("RT-002 の方向")).toHaveTextContent("渡し（在庫-）");
    expect(screen.getByLabelText("RT-001 の方向")).toHaveTextContent("渡し（在庫-）");
  });

  it("Codex round3 P2-class: 種別selectの初期値（返品）はreturn_typeとしてそのまま送信される", async () => {
    const user = userEvent.setup();
    mockCreateReturn.mockResolvedValue(saveOk(60));

    renderWithClient(<ReturnExchangePage />);
    await addSingleProduct(user);
    await answerEveryRow(user);
    await user.click(screen.getByRole("button", { name: "返品・交換を保存" }));
    await waitFor(() => {
      expect(mockCreateReturn).toHaveBeenCalledTimes(1);
    });
    expect(mockCreateReturn.mock.calls[0][0].return_type).toBe("return");
    expect(mockCreateReturn.mock.calls[0][0].items[0]?.direction).toBe("in");
  });

  it("Codex round3 P2-class: 種別selectで交換→返品へ明示的に戻すとreturn_typeがreturnとして送信される（初期値頼みではない検査）", async () => {
    const user = userEvent.setup();
    mockCreateReturn.mockResolvedValue(saveOk(63));

    renderWithClient(<ReturnExchangePage />);
    await user.click(screen.getByLabelText("種別"));
    await user.click(await screen.findByRole("option", { name: "交換" }));
    await addSingleProduct(user);

    // 交換 → 返品へ明示的に戻す（渡し行が無いため hasOut ガードに抵触しない）。
    await user.click(screen.getByLabelText("種別"));
    await user.click(await screen.findByRole("option", { name: "返品" }));
    await answerEveryRow(user);
    await user.click(screen.getByRole("button", { name: "返品・交換を保存" }));

    await waitFor(() => {
      expect(mockCreateReturn).toHaveBeenCalledTimes(1);
    });
    expect(mockCreateReturn.mock.calls[0][0].return_type).toBe("return");
  });

  it("Codex round3 P2-class: 種別selectで交換へ切り替えるとreturn_typeがexchangeとして、追加方向の戻り・渡しがどちらもitems.directionとして送信される", async () => {
    const user = userEvent.setup();
    mockCreateReturn.mockResolvedValue(saveOk(61));

    renderWithClient(<ReturnExchangePage />);
    await user.click(screen.getByLabelText("種別"));
    await user.click(await screen.findByRole("option", { name: "交換" }));

    await user.click(screen.getByLabelText("追加方向"));
    await user.click(await screen.findByRole("option", { name: "戻り" }));
    await addSingleProduct(user);

    mockSearchProducts.mockResolvedValueOnce({
      status: "ok",
      data: {
        items: [makeMockProductWithRelations({ product_code: "RT-002", name: "返品商品2" })],
        total_count: 1,
        page: 1,
        per_page: 10,
      },
    });
    await user.click(screen.getByLabelText("追加方向"));
    await user.click(await screen.findByRole("option", { name: "渡し" }));
    await user.type(screen.getByLabelText("返品・交換商品検索"), "RT-002{enter}");
    expect(await screen.findByText("RT-002")).toBeInTheDocument();

    await answerEveryRow(user);
    await user.click(screen.getByRole("button", { name: "返品・交換を保存" }));
    await waitFor(() => {
      expect(mockCreateReturn).toHaveBeenCalledTimes(1);
    });
    const request = mockCreateReturn.mock.calls[0][0];
    expect(request.return_type).toBe("exchange");
    expect(request.items.find((item) => item.product_code === "RT-001")?.direction).toBe("in");
    expect(request.items.find((item) => item.product_code === "RT-002")?.direction).toBe("out");
  });

  it("Codex round4 P2-class: 追加方向selectで渡しへ切り替えてから戻りへ戻すとRT-001のdirectionがinとして送信される（初期値頼みではない検査）", async () => {
    const user = userEvent.setup();
    mockCreateReturn.mockResolvedValue(saveOk(64));

    renderWithClient(<ReturnExchangePage />);
    await user.click(screen.getByLabelText("種別"));
    await user.click(await screen.findByRole("option", { name: "交換" }));

    // 初期値(戻り)のままでは Radix が onValueChange を発火しないため、
    // 一度「渡し」へ切り替えてから「戻り」へ戻す実操作を経由させてから RT-001 を追加する。
    await user.click(screen.getByLabelText("追加方向"));
    await user.click(await screen.findByRole("option", { name: "渡し" }));
    await user.click(screen.getByLabelText("追加方向"));
    await user.click(await screen.findByRole("option", { name: "戻り" }));
    await addSingleProduct(user);

    // 交換は戻り明細と渡し明細の両方が必要なため RT-002 を渡しで追加する。
    mockSearchProducts.mockResolvedValueOnce({
      status: "ok",
      data: {
        items: [makeMockProductWithRelations({ product_code: "RT-002", name: "返品商品2" })],
        total_count: 1,
        page: 1,
        per_page: 10,
      },
    });
    await user.click(screen.getByLabelText("追加方向"));
    await user.click(await screen.findByRole("option", { name: "渡し" }));
    await user.type(screen.getByLabelText("返品・交換商品検索"), "RT-002{enter}");
    expect(await screen.findByText("RT-002")).toBeInTheDocument();

    await answerEveryRow(user);
    await user.click(screen.getByRole("button", { name: "返品・交換を保存" }));
    await waitFor(() => {
      expect(mockCreateReturn).toHaveBeenCalledTimes(1);
    });
    const request = mockCreateReturn.mock.calls[0][0];
    expect(request.items.find((item) => item.product_code === "RT-001")?.direction).toBe("in");
  });

  it("Codex round3 P2-class: per-row の方向selectの戻り・渡しがどちらもitems.directionとしてそのまま送信される", async () => {
    const user = userEvent.setup();
    mockCreateReturn.mockResolvedValue(saveOk(62));

    renderWithClient(<ReturnExchangePage />);
    await user.click(screen.getByLabelText("種別"));
    await user.click(await screen.findByRole("option", { name: "交換" }));
    await addSingleProduct(user);

    mockSearchProducts.mockResolvedValueOnce({
      status: "ok",
      data: {
        items: [makeMockProductWithRelations({ product_code: "RT-002", name: "返品商品2" })],
        total_count: 1,
        page: 1,
        per_page: 10,
      },
    });
    await user.type(screen.getByLabelText("返品・交換商品検索"), "RT-002{enter}");
    expect(await screen.findByLabelText("RT-002 の方向")).toBeInTheDocument();

    // RT-001: 「渡し（在庫-）」を明示選択（最終状態 out）。
    await user.click(screen.getByLabelText("RT-001 の方向"));
    await user.click(await screen.findByRole("option", { name: "渡し（在庫-）" }));

    // RT-002: 「渡し（在庫-）」→「戻り（在庫+）」の順に明示選択（最終状態 in、両 option を経由）。
    await user.click(screen.getByLabelText("RT-002 の方向"));
    await user.click(await screen.findByRole("option", { name: "渡し（在庫-）" }));
    await user.click(screen.getByLabelText("RT-002 の方向"));
    await user.click(await screen.findByRole("option", { name: "戻り（在庫+）" }));

    await answerEveryRow(user);
    await user.click(screen.getByRole("button", { name: "返品・交換を保存" }));
    await waitFor(() => {
      expect(mockCreateReturn).toHaveBeenCalledTimes(1);
    });
    const items = mockCreateReturn.mock.calls[0][0].items;
    expect(items.find((item) => item.product_code === "RT-001")?.direction).toBe("out");
    expect(items.find((item) => item.product_code === "RT-002")?.direction).toBe("in");
  });
});

describe("ReturnExchangePage native input tokens（Lane 5 SC4d）", () => {
  it("SC4d: 種別/備考/追加方向/方向の4箇所すべてがbg-control-surfaceでbg-backgroundを持たない", async () => {
    const user = userEvent.setup();
    renderWithClient(<ReturnExchangePage />);
    await addSingleProduct(user);

    const fields = [
      screen.getByLabelText("種別"),
      screen.getByLabelText("備考"),
      screen.getByLabelText("追加方向"),
      screen.getByLabelText("RT-001 の方向"),
    ];
    for (const field of fields) {
      expect(field).toHaveClass("bg-control-surface");
      expect(field).not.toHaveClass("bg-background");
    }
  });
});

// SPEC-COLOR-EMPHASIS-RT-1 / S21: radio の点は操作の色（accent-primary）。header の選択カードは D-182 で除いた
// （行の選択肢は枠を持たない native の radio で、browser の focus の表示を消さない）。
it("S21 / UI-03-D25: 行の選択肢は操作の色の radio で、既定の選択が無い", async () => {
  const user = userEvent.setup();
  renderWithClient(<ReturnExchangePage />);
  await addSingleProduct(user);
  const radios = within(answerGroup("返品商品")).getAllByRole("radio");
  expect(radios).toHaveLength(2);
  for (const radio of radios) {
    expect(radio).not.toBeChecked();
    expect(radio).toHaveClass("accent-primary");
    expect(radio.className).not.toMatch(/outline-none|appearance-none/);
  }
});

it("⑮ SC3/SC14: 副題と直近件数の説明を表示する", () => {
  renderWithClient(<ReturnExchangePage />);
  expect(
    screen.getByText(
      "明細ごとにレジで読んだかを選んで保存します。売上データの取込みで在庫に反映しない明細は、この保存で反映します",
    ),
  ).toBeInTheDocument();
  expect(screen.getByText("直近 10 件の返品・交換を新しい順に表示します。")).toBeInTheDocument();
});

it.each([
  ["pcs", "1,234 個", "個"],
  ["m", "12.34 m", "m"],
] as const)(
  "⑮ SC19: %s は現在庫を単位付きで表示し、数量と単位を同じ cell に添える",
  async (unit, display, unitLabel) => {
    const user = userEvent.setup();
    mockSearchProducts.mockResolvedValue({
      status: "ok",
      data: {
        items: [
          makeMockProductWithRelations({
            product_code: "UNIT-001",
            name: "単位確認A",
            stock_quantity: 1234,
            stock_unit: unit,
          }),
          makeMockProductWithRelations({ product_code: "UNIT-002", name: "単位確認B" }),
        ],
        total_count: 2,
        page: 1,
        per_page: 10,
      },
    });
    renderWithClient(<ReturnExchangePage />);
    await user.type(await screen.findByLabelText("返品・交換商品検索"), "単位{enter}");
    const candidate = (await screen.findByText("UNIT-001")).closest("tr");
    expectNoRegistrationGuidance();
    if (candidate === null) throw new Error("expected table structure");
    expect(within(candidate).getByText(display)).toBeInTheDocument();
    await user.click(within(candidate).getByRole("button", { name: "戻りに追加" }));
    const inputRow = (await screen.findByLabelText("UNIT-001 の数量")).closest("tr");
    if (inputRow === null) throw new Error("expected table structure");
    // SC19 Amendment 3: 入力表の列順と、数量・単位が同じ cell にある契約を固定する。
    const inputTable = inputRow.closest("table");
    if (inputTable === null) throw new Error("expected table structure");
    expect(
      within(inputTable)
        .getAllByRole("columnheader")
        .map((cell) => cell.textContent),
    ).toEqual(["商品コード", "商品名", "部門", "現在庫", "方向", "数量", "レジで読んだか", "操作"]);
    const cells = within(inputRow).getAllByRole("cell");
    expect(cells[3].textContent).toBe(display);
    expect(
      within(cells[5]).getByRole("spinbutton", { name: "UNIT-001 の数量" }),
    ).toBeInTheDocument();
    expect(within(cells[5]).getByText(unitLabel)).toBeInTheDocument();
  },
);

it("⑰ SC6 / UIDISP-D6: 共有 formatDateTime を import しローカル定義を持たない", () => {
  expect(dateTimeSource).toMatch(
    /import\s*\{[^}]*\bformatDateTime\b[^}]*\}\s*from\s*"@\/lib\/date-time"/,
  );
  expect(dateTimeSource).not.toMatch(/function\s+(?:formatDateTime|formatCheckedAt)\s*\(/);
  expect(dateTimeSource).not.toContain("formatCheckedAt");
});

// REQ-202 / UI-03-D12 / SPEC-UNIT-D3: 数量欄の属性は m の商品の行だけ小数 2 桁の入力にする
it.each([
  ["m", { inputmode: "decimal", min: "0.01", step: "0.01" }],
  ["pcs", { inputmode: "numeric", min: "1", step: null }],
] as const)("UI-03-D12: %s の商品の数量欄の属性", async (unit, expected) => {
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
  renderWithClient(<ReturnExchangePage />);
  await user.type(await screen.findByLabelText("返品・交換商品検索"), "属性{enter}");
  const candidate = (await screen.findByText("ATTR-001")).closest("tr");
  if (candidate === null) throw new Error("expected table structure");
  await user.click(within(candidate).getByRole("button", { name: "戻りに追加" }));
  const input = await screen.findByLabelText("ATTR-001 の数量");
  expect(input).toHaveValue(1);
  expect(input).toHaveAttribute("type", "number");
  expect(input.getAttribute("inputmode")).toBe(expected.inputmode);
  expect(input.getAttribute("min")).toBe(expected.min);
  expect(input.getAttribute("step")).toBe(expected.step);
});
