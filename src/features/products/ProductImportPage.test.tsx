import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
  act,
  fireEvent,
  render,
  renderHook,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactNode } from "react";
import { flushSync } from "react-dom";
import { toast } from "sonner";
import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  commands,
  CSV_IMPORT_FILE_SIZE_LIMIT,
  type ImportPreview,
  type ImportRow,
} from "@/lib/bindings";
import { d052InvalidationOracle, expectExactInvalidations } from "@/test/invalidation-oracle";
import { ProductImportPage } from "./ProductImportPage";
import { useProductImportFlow } from "./import/useProductImportFlow";

vi.mock("@tanstack/react-router", () => ({
  Link: ({ to, children, onClick }: { to: string; children: ReactNode; onClick?: () => void }) => (
    <a
      href={to}
      onClick={(event) => {
        event.preventDefault();
        onClick?.();
      }}
    >
      {children}
    </a>
  ),
}));

const mockMarkReturned = vi.hoisted(() => vi.fn());
vi.mock("@/features/backup-restore/RestoreMissingProducts", () => ({
  markReturnedFromFix: mockMarkReturned,
  RESTORE_SALES_REIMPORT_SINCE_KEY: "restore_sales_reimport_since",
}));

vi.mock("sonner", () => ({
  toast: {
    success: vi.fn(),
    error: vi.fn(),
  },
}));

vi.mock("@/lib/bindings", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/lib/bindings")>();
  return {
    ...actual,
    commands: {
      previewImport: vi.fn(),
      commitImport: vi.fn(),
      prepareInstoreCodeCsv: vi.fn(),
      listPreparedInstoreCsvs: vi.fn(),
      previewPreparedInstoreCsv: vi.fn(),
      exportPreparedInstoreCsv: vi.fn(),
      getSettings: vi.fn(),
    },
  };
});

const mockSave = vi.hoisted(() => vi.fn());
const mockOpen = vi.hoisted(() => vi.fn());
const mockReadFile = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/plugin-dialog", () => ({ save: mockSave, open: mockOpen }));
vi.mock("@tauri-apps/plugin-fs", () => ({ readFile: mockReadFile }));

const mockPreviewImport = vi.mocked(commands.previewImport);
const mockCommitImport = vi.mocked(commands.commitImport);
const mockPrepare = vi.mocked(commands.prepareInstoreCodeCsv);
const mockListPrepared = vi.mocked(commands.listPreparedInstoreCsvs);
const mockPreviewPrepared = vi.mocked(commands.previewPreparedInstoreCsv);
const mockExportPrepared = vi.mocked(commands.exportPreparedInstoreCsv);
const mockGetSettings = vi.mocked(commands.getSettings);

function renderWithClient(ui: ReactNode) {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false, gcTime: Number.POSITIVE_INFINITY } },
  });
  return {
    queryClient,
    ...render(<QueryClientProvider client={queryClient}>{ui}</QueryClientProvider>),
  };
}

function makeImportRow(overrides: Partial<ImportRow> = {}): ImportRow {
  return {
    line_no: 2,
    product_code: "P-001",
    name: "はさみ",
    department_id: 1,
    selling_price: 500,
    cost_price_centi: 300,
    tax_rate: "10",
    stock_unit: null,
    initial_stock: null,
    jan_code: null,
    maker_code: null,
    supplier_id: null,
    pos_stock_sync: null,
    ...overrides,
  };
}

function duplicate(row: ImportRow) {
  return {
    line_no: row.line_no,
    import_row: row,
    existing_product_code: row.product_code,
    after_sales_number: row.instore_code ?? row.jan_code,
    after_plu_target: false,
    after_pos_stock_sync: true,
  };
}

function makePreview(overrides: Partial<ImportPreview> = {}): ImportPreview {
  return {
    valid_rows: [makeImportRow()],
    duplicate_rows: [],
    error_rows: [],
    needs_number_lines: [],
    has_number_conflict: false,
    ...overrides,
  };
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

const ORIGINAL = "商品コード,商品名\nP-001,はさみ";

function uploadCsv(file = new File([ORIGINAL], "products.csv", { type: "text/csv" })) {
  fireEvent.drop(screen.getByTestId("file-picker-dropzone"), {
    dataTransfer: { files: [file] },
  });
}

function reselect(contents: string, filename = "products.csv") {
  mockOpen.mockResolvedValueOnce(filename);
  mockReadFile.mockResolvedValueOnce(new TextEncoder().encode(contents));
  fireEvent.click(screen.getByRole("button", { name: /ファイルを選び直す/ }));
}

function failure(
  message: string,
  field: string | null = null,
  kind: "validation" | "import_error" = "validation",
) {
  return {
    status: "error" as const,
    error: { kind, message, field, error_id: null, stocktake_recovery: null },
  };
}

beforeEach(() => {
  mockOpen.mockReset();
  mockReadFile.mockReset();
  mockPreviewImport.mockReset();
  mockCommitImport.mockReset();
  mockPrepare.mockReset();
  mockListPrepared.mockReset();
  mockListPrepared.mockResolvedValue({ status: "ok", data: [] });
  mockPreviewPrepared.mockReset();
  mockExportPrepared.mockReset();
  mockGetSettings.mockReset();
  // 既定は、控えを戻したことのない DB（`restore_sales_reimport_since` の key が無い）
  mockGetSettings.mockResolvedValue({ status: "ok", data: [] });
  mockSave.mockReset();
  mockMarkReturned.mockReset();
});

it("REQ-104: 容量超過なら画面と同じ上限を案内し、プレビューを開始しない", () => {
  const client = new QueryClient();
  const { result } = renderHook(useProductImportFlow, {
    wrapper: ({ children }) => (
      <QueryClientProvider client={client}>{children}</QueryClientProvider>
    ),
  });
  const { startRead, selectFile } = result.current;
  act(startRead);
  act(() => {
    selectFile({
      filename: "products.csv",
      bytes: new Uint8Array(),
      size: CSV_IMPORT_FILE_SIZE_LIMIT + 1,
    });
  });
  expect(toast.error).toHaveBeenCalledWith(
    `ファイルサイズが上限(${String(CSV_IMPORT_FILE_SIZE_LIMIT / (1024 * 1024))}MB)を超えています`,
  );
  expect(result.current.state.status).toBe("idle");
  expect(mockPreviewImport).not.toHaveBeenCalled();
});

it.each(["初回選択", "選び直し", "ドロップ"])(
  "REQ-104 UI-01c-D14: %s のイベントの途中で再描画しても選んだCSVを表示する",
  async (operation) => {
    mockPreviewImport.mockResolvedValue({ status: "ok", data: makePreview() });
    renderWithClient(<ProductImportPage />);
    const name = "今回選んだ商品.csv";
    const contents = ORIGINAL.replace("はさみ", "赤いはさみ");
    const bytes = new TextEncoder().encode(contents);
    const reselecting = operation === "選び直し";
    if (reselecting) {
      uploadCsv();
      await screen.findByText(/ファイル: products.csv/);
      mockPreviewImport.mockClear();
    }
    const drop = operation === "ドロップ";
    const target = drop
      ? screen.getByTestId("file-picker-dropzone")
      : screen.getByRole("button", { name: reselecting ? /ファイルを選び直す/ : /ファイルを選択/ });
    // capture と bubble の間に React の更新を反映する。
    target.addEventListener(
      drop ? "drop" : "click",
      () => {
        flushSync(() => undefined);
      },
      { once: true },
    );
    if (drop) {
      uploadCsv(new File([contents], name, { type: "text/csv" }));
    } else {
      mockOpen.mockResolvedValueOnce(name);
      mockReadFile.mockResolvedValueOnce(bytes);
      fireEvent.click(target);
    }
    expect(await screen.findByText("ファイル: " + name)).toBeVisible();
    expect(mockPreviewImport).toHaveBeenCalledTimes(1);
    expect(mockPreviewImport).toHaveBeenCalledWith(Array.from(bytes));
  },
);

describe("ProductImportPage の番号入りCSV（UI-01c-D5・D8、60 §60.3–4、D-188）", () => {
  const COPY = "product-csv-20261210-090000-0a1b2c3d.csv";
  const HASH = "a0".repeat(32);
  const OLDER = "product-csv-20261209-180000-9f8e7d6c.csv";

  it("REQ-104: 写しの一覧を読めない理由を示し、一覧だけを読み直す", async () => {
    const user = userEvent.setup();
    mockListPrepared
      .mockRejectedValueOnce(new Error("合成の一覧読取り失敗"))
      .mockResolvedValueOnce({ status: "ok", data: [{ file_name: COPY, created_at: "" }] });
    renderWithClient(<ProductImportPage />);
    expect(await screen.findByText(/合成の一覧読取り失敗/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "一覧を読み直す" }));
    expect(await screen.findByText(COPY)).toBeInTheDocument();
    expect(mockListPrepared).toHaveBeenCalledTimes(2);
    expect(mockPrepare).not.toHaveBeenCalled();
  });

  it("REQ-104: 保存済みの写しは準備を繰り返さずに確認だけをやり直す", async () => {
    const user = userEvent.setup();
    mockPreviewImport.mockResolvedValue({
      status: "ok",
      data: makePreview({ needs_number_lines: [3] }),
    });
    mockPrepare.mockResolvedValue({
      status: "ok",
      data: { file_name: COPY, copy_sha256: HASH, row_count: 1 },
    });
    mockPreviewPrepared
      .mockRejectedValueOnce(new Error("合成の再表示失敗"))
      .mockResolvedValueOnce({ status: "ok", data: makePreview() });
    renderWithClient(<ProductImportPage />);
    uploadCsv();
    await user.click(await screen.findByRole("button", { name: "番号入りCSVを準備" }));
    expect(await screen.findByText(/合成の再表示失敗/)).toBeInTheDocument();
    expect(screen.getByText(/写しは保存しました/)).toHaveTextContent(COPY);
    await user.click(screen.getByRole("button", { name: "写しの内容をもう一度確かめる" }));
    expect(await screen.findByText("全 1 行を照合しました")).toBeInTheDocument();
    expect(mockPreviewPrepared.mock.calls).toEqual([
      [COPY, HASH],
      [COPY, HASH],
    ]);
    mockCommitImport.mockResolvedValue({
      status: "ok",
      data: { created_count: 1, updated_count: 0, skipped_count: 0 },
    });
    await user.click(commit());
    expect(await screen.findByText("インポート完了")).toBeVisible();
    expect(mockCommitImport).toHaveBeenCalledWith(makePreview().valid_rows, [], "");
    expect(mockPrepare).toHaveBeenCalledTimes(1);
  });

  it("REQ-104: 写しの表示に失敗しても一覧の再取得を待たずに別のCSVを確認できる", async () => {
    const user = userEvent.setup();
    const list = createDeferred<Awaited<ReturnType<typeof commands.listPreparedInstoreCsvs>>>();
    mockListPrepared
      .mockResolvedValueOnce({ status: "ok", data: [{ file_name: OLDER, created_at: "" }] })
      .mockReturnValueOnce(list.promise);
    mockPreviewImport.mockResolvedValue({
      status: "ok",
      data: makePreview({ needs_number_lines: [3] }),
    });
    mockPrepare.mockResolvedValue({
      status: "ok",
      data: { file_name: COPY, copy_sha256: HASH, row_count: 1 },
    });
    mockPreviewPrepared.mockRejectedValueOnce(new Error("合成の再表示失敗"));
    renderWithClient(<ProductImportPage />);
    await screen.findByText(OLDER);
    uploadCsv();
    await user.click(await screen.findByRole("button", { name: "番号入りCSVを準備" }));
    expect(await screen.findByText(/合成の再表示失敗/)).toBeVisible();
    expect(mockListPrepared).toHaveBeenCalledTimes(2);

    const contents = "商品コード,商品名\nN-2,二品目";
    const file = new File([contents], "別の表.csv", { type: "text/csv" });
    fireEvent.drop(screen.getByTestId("file-picker-dropzone"), { dataTransfer: { files: [file] } });
    await waitFor(() => {
      expect(mockPreviewImport).toHaveBeenNthCalledWith(
        2,
        Array.from(new TextEncoder().encode(contents)),
      );
    });
    await act(async () => {
      list.resolve({ status: "ok", data: [] });
      await list.promise;
    });
  });

  const numbered = (code: string, lineNo: number) =>
    makeImportRow({ line_no: lineNo, product_code: code, instore_code: code });

  const duplicateRow = numbered("2402000010016", 3);
  const mixed = makePreview({ duplicate_rows: [duplicate(duplicateRow)] });
  const numbersLabel = "対象外行の外部番号（任意）";
  const prepare = () => screen.getByRole("button", { name: "番号入りCSVを準備" });
  const commit = () => screen.getByRole("button", { name: "インポート実行" });
  const inherit = "前の番号を引き継ぐ";
  const startEmpty = "別の取込みとして空で始める";
  const changeNumbers = (value: string) =>
    fireEvent.change(screen.getByLabelText(numbersLabel), { target: { value } });

  it("REQ-104 csv_prepare UI-01c-D8: 操作を直接呼んでも古い確認・衝突中・引継ぎ待ち・読取り専用の書込みを拒む", async () => {
    const client = new QueryClient();
    const { result } = renderHook(useProductImportFlow, {
      wrapper: ({ children }) => (
        <QueryClientProvider client={client}>{children}</QueryClientProvider>
      ),
    });
    async function select(filename: string) {
      const { startRead, selectFile } = result.current;
      act(startRead);
      act(() => {
        selectFile({ filename, bytes: new TextEncoder().encode(filename), size: 1 });
      });
      await waitFor(() => {
        expect(result.current.state).toMatchObject({ status: "preview", filename });
      });
    }
    mockPreviewImport
      .mockResolvedValueOnce({ status: "ok", data: makePreview({ needs_number_lines: [3] }) })
      .mockResolvedValueOnce({ status: "ok", data: makePreview({ has_number_conflict: true }) })
      .mockResolvedValue({ status: "ok", data: mixed });
    mockPrepare.mockResolvedValueOnce(failure("衝突", "file_bytes")).mockResolvedValueOnce({
      status: "ok",
      data: { file_name: COPY, copy_sha256: HASH, row_count: 2 },
    });
    mockPreviewPrepared.mockResolvedValue({ status: "ok", data: mixed });
    await select("X");
    act(result.current.confirmImport);
    await select("Y");
    act(result.current.confirmImport);
    await select("A");
    const active = result.current;
    act(active.startRead);
    act(active.confirmImport);
    act(active.prepareNumberedCsv);
    expect(mockCommitImport).not.toHaveBeenCalled();
    expect(mockPrepare).not.toHaveBeenCalled();
    act(active.endRead);
    const beforeEdit = result.current.confirmImport;
    act(() => {
      result.current.changeNumbers("0001");
    });
    act(beforeEdit);
    const beforePrepare = result.current.confirmImport;
    act(result.current.prepareNumberedCsv);
    await waitFor(() => {
      expect(result.current.prepareError).toBe("衝突");
    });
    act(beforePrepare);
    act(result.current.confirmImport);
    await select("B");
    const { chooseNumbers } = result.current;
    act(result.current.prepareNumberedCsv);
    act(result.current.confirmImport);
    expect(mockPrepare).toHaveBeenCalledTimes(1);
    await select("A");
    act(() => {
      chooseNumbers(false);
    });
    expect(result.current.externalNumbers).toBe("0001");
    act(result.current.confirmImport);
    act(result.current.prepareNumberedCsv);
    await waitFor(() => {
      expect(result.current.state).toMatchObject({ status: "preview", filename: COPY });
    });
    const stale = result.current.confirmImport;
    act(result.current.reset);
    act(stale);
    act(() => {
      result.current.openPreparedCsv(COPY);
    });
    await waitFor(() => {
      expect(result.current.state.status).toBe("preview");
    });
    act(result.current.prepareNumberedCsv);
    act(result.current.confirmImport);
    await act(async () => {
      await Promise.resolve();
    });
    expect(mockPrepare).toHaveBeenCalledTimes(2);
    expect(mockCommitImport).not.toHaveBeenCalled();
  });

  it("REQ-104 csv_prepare TD-1385: 選び直しの読取り中に訂正した入力を引き継ぎ、古い選択は反映しない", async () => {
    const earlier = createDeferred<Uint8Array>();
    const later = createDeferred<Uint8Array>();
    mockOpen.mockResolvedValueOnce("先.csv").mockResolvedValueOnce("後.csv");
    mockReadFile.mockReturnValueOnce(earlier.promise).mockReturnValueOnce(later.promise);
    mockPreviewImport.mockResolvedValue({ status: "ok", data: mixed });
    renderWithClient(<ProductImportPage />);
    uploadCsv();
    const pick = await screen.findByRole("button", { name: /ファイルを選び直す/ });
    fireEvent.click(pick);
    fireEvent.click(pick);
    changeNumbers("0123");
    later.resolve(new Uint8Array([2]));
    await screen.findByText(/ファイル: 後.csv/);
    await act(async () => {
      earlier.resolve(new Uint8Array([1]));
      await earlier.promise;
    });
    fireEvent.click(screen.getByText(inherit));
    expect(screen.getByLabelText(numbersLabel)).toHaveValue("0123");
    expect(mockPreviewImport).toHaveBeenCalledTimes(2);
  });

  it("REQ-104 csv_prepare TD-1352: 51件目で入力を変えると、表示と上書き選択を残して確認だけ閉じる", async () => {
    const user = userEvent.setup();
    const rows = Array.from({ length: 51 }, (_, index) =>
      duplicate(makeImportRow({ line_no: index + 3, product_code: `上書き${String(index + 1)}` })),
    );
    mockPreviewImport.mockResolvedValue({
      status: "ok",
      data: makePreview({ duplicate_rows: rows }),
    });
    renderWithClient(<ProductImportPage />);
    uploadCsv();
    await user.click(await screen.findByText("次の 50 件を表示"));
    await user.click(screen.getByLabelText("上書き51 を上書き"));
    const field = screen.getByLabelText(numbersLabel);
    await user.click(commit());
    expect(await screen.findByRole("alertdialog")).toBeVisible();
    fireEvent.change(field, { target: { value: "01234565" } });
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(screen.getByLabelText("上書き51 を上書き")).toBeChecked();
    expect(mockCommitImport).not.toHaveBeenCalled();
  });

  it("REQ-104 csv_prepare TD-1385: 未選択で戻る・写しの閲覧・照合失敗・プレビュー失敗では直前の入力が残り、画面を離れると消える", async () => {
    const user = userEvent.setup();
    mockPreviewImport.mockResolvedValue({ status: "ok", data: mixed });
    mockListPrepared.mockResolvedValue({
      status: "ok",
      data: [{ file_name: COPY, created_at: "" }],
    });
    mockPreviewPrepared.mockResolvedValue({ status: "ok", data: mixed });
    const page = renderWithClient(<ProductImportPage />);
    uploadCsv();
    await screen.findByLabelText(numbersLabel);
    changeNumbers("01234565");
    reselect("B");
    await screen.findByText(inherit);
    await user.click(screen.getByText("ファイルの選択へ戻る"));
    await user.click(await screen.findByRole("button", { name: `内容を確かめる: ${COPY}` }));
    await screen.findByText("作成した番号入りCSVの内容です");
    expect(screen.queryByText(inherit)).toBeNull();
    expect(screen.queryByLabelText(numbersLabel)).toBeNull();
    vi.spyOn(crypto.subtle, "digest").mockRejectedValueOnce(new Error("照合失敗"));
    reselect("C");
    expect(await screen.findByText(/内容を照合できませんでした/)).toBeVisible();
    expect(screen.queryByText("インポート実行")).toBeNull();
    await user.click(screen.getByText("戻る"));
    mockPreviewImport.mockResolvedValueOnce(failure("合成のプレビュー失敗"));
    uploadCsv();
    await user.click(await screen.findByText("戻る"));
    uploadCsv();
    expect(await screen.findByLabelText(numbersLabel)).toHaveValue("01234565");
    expect(screen.queryByText(inherit)).toBeNull();
    mockPrepare.mockResolvedValue(failure("元CSVの衝突", "file_bytes"));
    await user.click(prepare());
    expect(await screen.findByText("元CSVの衝突")).toBeVisible();
    page.unmount();
    renderWithClient(<ProductImportPage />);
    uploadCsv();
    expect(await screen.findByLabelText(numbersLabel)).toHaveValue("");
    expect(commit()).toBeEnabled();
  });

  it("REQ-104 csv_prepare TD-1350・1385: 読取り・照合・プレビューが逆順でも最後に選んだ元CSVだけを準備する", async () => {
    const lateRead = createDeferred<ArrayBuffer>();
    const slowFile = new File(["A"], "same.csv");
    slowFile.arrayBuffer = () => lateRead.promise;
    const lateDigest = createDeferred<ArrayBuffer>();
    const digest = vi.spyOn(crypto.subtle, "digest").mockReturnValueOnce(lateDigest.promise);
    const latePreview = createDeferred<Awaited<ReturnType<typeof commands.previewImport>>>();
    mockPreviewImport
      .mockResolvedValueOnce({ status: "ok", data: makePreview() })
      .mockReturnValueOnce(latePreview.promise)
      .mockResolvedValue({ status: "ok", data: mixed });
    mockPrepare.mockResolvedValue(failure("選択中のCSV", "file_bytes"));
    renderWithClient(<ProductImportPage />);
    uploadCsv(slowFile);
    uploadCsv(new File(["B"], "same.csv"));
    await waitFor(() => {
      expect(digest).toHaveBeenCalledTimes(1);
    });
    uploadCsv(new File(["C"], "same.csv"));
    await waitFor(() => {
      expect(mockPreviewImport).toHaveBeenCalledTimes(2);
    });
    const finalRead = createDeferred<ArrayBuffer>();
    const last = new File(["D"], "最後.csv");
    last.arrayBuffer = () => finalRead.promise;
    uploadCsv(last);
    await act(async () => {
      latePreview.resolve(failure("古いプレビューの失敗"));
      await latePreview.promise;
    });
    finalRead.resolve(new Uint8Array([68]).buffer);
    expect(await screen.findByText(/ファイル: 最後.csv/)).toBeVisible();
    changeNumbers("001");
    await act(async () => {
      lateRead.resolve(new Uint8Array([65]).buffer);
      lateDigest.resolve(new ArrayBuffer(32));
      await Promise.all([lateRead.promise, lateDigest.promise]);
    });
    fireEvent.click(prepare());
    expect(await screen.findByText("選択中のCSV")).toBeVisible();
    expect(mockPreviewImport.mock.calls).toEqual([[[66]], [[67]], [[68]]]);
    expect(mockPrepare).toHaveBeenCalledWith([68], "001");
    expect(digest).toHaveBeenLastCalledWith("SHA-256", new Uint8Array([68]));
    expect(screen.getByText(/ファイル: 最後.csv/)).toBeVisible();
    expect(screen.getByLabelText(numbersLabel)).toHaveValue("001");
    expect(commit()).toBeDisabled();
  });

  it("REQ-104 csv_prepare TD-1337・1350・1351: 衝突の全行と最新入力を内容別に保ち、空にしても再準備成功まで止める", async () => {
    const user = userEvent.setup();
    const conflict = Array.from(
      { length: 52 },
      (_, i) => `${String(i + 2)} 行目の番号が重なっています`,
    ).join("\n");
    const saveError = "番号入りCSVを一覧に保存できませんでした。もう一度準備してください";
    mockPreviewImport.mockResolvedValue({ status: "ok", data: mixed });
    mockPrepare
      .mockResolvedValueOnce(failure(conflict, "file_bytes"))
      .mockResolvedValueOnce(failure(saveError, null, "import_error"))
      .mockResolvedValueOnce(failure("B の衝突", "file_bytes"))
      .mockResolvedValueOnce({
        status: "ok",
        data: { file_name: COPY, copy_sha256: HASH, row_count: 2 },
      });
    mockPreviewPrepared.mockResolvedValue({ status: "ok", data: mixed });
    renderWithClient(<ProductImportPage />);
    uploadCsv();
    await user.click(await screen.findByRole("checkbox"));
    changeNumbers("01234565\n2402000010016");
    const start = prepare();
    await user.click(commit());
    expect(await screen.findByRole("alertdialog")).toBeVisible();
    fireEvent.click(start);
    const message = await screen.findByText(/53 行目の番号/);
    expect(message.textContent).toBe(conflict);
    expect(message).toHaveClass("whitespace-pre-wrap", "break-all");
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(screen.getByLabelText(numbersLabel)).toHaveValue("01234565\n2402000010016");
    expect(screen.getByRole("checkbox")).toBeChecked();
    expect(commit()).toBeDisabled();
    expect(commit()).toHaveAccessibleDescription(/もう一度準備/);
    changeNumbers("00123");
    expect(commit()).toBeDisabled();
    reselect(ORIGINAL, "別名.csv");
    expect(await screen.findByText(/ファイル: 別名.csv/)).toBeVisible();
    expect(screen.getByLabelText(numbersLabel)).toHaveValue("00123");
    expect(screen.getByRole("checkbox")).not.toBeChecked();
    expect(commit()).toBeDisabled();
    changeNumbers("");
    await user.click(prepare());
    expect(await screen.findByText(saveError)).toBeVisible();
    expect(commit()).toBeDisabled();

    reselect("B", "別名.csv");
    await waitFor(() => {
      expect(commit()).toBeEnabled();
    });
    expect(await screen.findByLabelText(numbersLabel)).toHaveValue("");
    changeNumbers("0001");
    await user.click(prepare());
    expect(await screen.findByText("B の衝突")).toBeVisible();
    await user.click(screen.getByRole("button", { name: "ファイルの選択へ戻る" }));
    uploadCsv();
    expect((await screen.findByText(/53 行目の番号/)).textContent).toBe(conflict);
    expect(screen.queryByText(inherit)).toBeNull();
    expect(screen.getByLabelText(numbersLabel)).toHaveValue("");
    expect(commit()).toBeDisabled();
    await user.click(prepare());
    expect(await screen.findByText("全 2 行を照合しました")).toBeVisible();
    expect(screen.queryByText(/53 行目の番号/)).toBeNull();
    expect(screen.queryByLabelText(numbersLabel)).toBeNull();
    expect(commit()).toBeEnabled();
    expect(screen.getByRole("checkbox")).not.toBeChecked();
    reselect(ORIGINAL);
    expect(await screen.findByLabelText(numbersLabel)).toHaveValue("");
    expect(commit()).toBeEnabled();
    reselect("B");
    expect(await screen.findByText("B の衝突")).toBeVisible();
    expect(screen.getByLabelText(numbersLabel)).toHaveValue("0001");
    expect(commit()).toBeDisabled();
    expect(mockCommitImport).not.toHaveBeenCalled();
  });

  it("REQ-104 csv_prepare TD-1385・1352: 引継ぎを選ぶまで準備と確定を止め、準備欄のない訂正版でも入力を直せる", async () => {
    const user = userEvent.setup();
    mockPreviewImport
      .mockResolvedValueOnce({ status: "ok", data: mixed })
      .mockResolvedValueOnce({ status: "ok", data: mixed })
      .mockResolvedValue({ status: "ok", data: makePreview() });
    mockCommitImport
      .mockResolvedValueOnce(failure("対象外行の外部番号の 2 行目を直してください"))
      .mockResolvedValueOnce({
        status: "ok",
        data: { created_count: 1, updated_count: 0, skipped_count: 0 },
      });
    renderWithClient(<ProductImportPage />);
    uploadCsv();
    await user.click(await screen.findByRole("checkbox"));
    changeNumbers("01234565\n誤り");
    reselect("訂正版");
    expect(await screen.findByText(inherit)).toBeVisible();
    expect(screen.getByText(/前の.*products.csv.*2 件/)).toBeVisible();
    expect(screen.getByText(/今回.*products.csv/)).toBeVisible();
    expect(screen.getByRole("checkbox")).not.toBeChecked();
    expect(prepare()).toBeDisabled();
    expect(commit()).toBeDisabled();
    await user.click(prepare());
    await user.click(commit());
    expect(mockPrepare).not.toHaveBeenCalled();
    expect(mockCommitImport).not.toHaveBeenCalled();
    reselect("訂正版2", "訂正.csv");
    await screen.findByText(/今回.*訂正.csv/);
    await user.click(screen.getByText(inherit));
    expect(screen.queryByText("番号入りCSVを準備")).toBeNull();
    expect(screen.getByLabelText(numbersLabel)).toHaveValue("01234565\n誤り");
    await user.click(commit());
    expect(await screen.findByText(/2 行目を直してください/)).toBeVisible();
    expect(mockCommitImport).toHaveBeenCalledWith(makePreview().valid_rows, [], "01234565\n誤り");
    await user.click(screen.getByRole("button", { name: "戻る" }));
    expect(screen.getByLabelText(numbersLabel)).toHaveValue("01234565\n誤り");
    changeNumbers("01234565");
    await user.click(commit());
    expect(await screen.findByText("インポート完了")).toBeVisible();
    expect(mockCommitImport).toHaveBeenLastCalledWith(makePreview().valid_rows, [], "01234565");
  });

  it.each([
    [inherit, "00123"],
    [startEmpty, ""],
  ])(
    "REQ-104 csv_prepare TD-1351・1352・1385: %s を選び、保存だけの失敗なら上書きの確定に最新入力を渡す",
    async (choice, value) => {
      const user = userEvent.setup();
      const reason = "合成の拒否";
      mockPreviewImport.mockResolvedValue({ status: "ok", data: mixed });
      mockPrepare
        .mockResolvedValueOnce(failure(reason))
        .mockResolvedValueOnce(failure(reason, "file_bytes", "import_error"));
      mockCommitImport
        .mockResolvedValueOnce(failure("3 行目の店内コードが重なっています", null, "import_error"))
        .mockResolvedValueOnce({
          status: "ok",
          data: { created_count: 1, updated_count: 1, skipped_count: 0 },
        });
      renderWithClient(<ProductImportPage />);
      uploadCsv();
      await screen.findByLabelText(numbersLabel);
      changeNumbers("00123");
      reselect("B");
      await user.click(await screen.findByText(choice));
      expect(screen.getByLabelText(numbersLabel)).toHaveValue(value);
      await user.click(prepare());
      expect(await screen.findByText(reason)).toBeVisible();
      expect(commit()).toBeEnabled();
      await user.click(prepare());
      await waitFor(() => {
        expect(mockPrepare).toHaveBeenCalledTimes(2);
      });
      expect(mockPrepare.mock.calls).toEqual([
        [[66], value],
        [[66], value],
      ]);
      await user.click(screen.getByRole("checkbox"));
      const field = screen.getByLabelText(numbersLabel);
      await user.click(commit());
      expect(await screen.findByRole("alertdialog")).toBeVisible();
      fireEvent.change(field, { target: { value: "00234" } });
      expect(screen.queryByRole("alertdialog")).toBeNull();
      expect(mockCommitImport).not.toHaveBeenCalled();
      await user.click(commit());
      await user.click(await screen.findByText("上書きして実行"));
      expect(await screen.findByText(/3 行目の店内コード/)).toBeVisible();
      const rows = [...mixed.valid_rows, duplicateRow];
      expect(mockCommitImport).toHaveBeenCalledWith(rows, [duplicateRow.product_code], "00234");
      await user.click(screen.getByRole("button", { name: "戻る" }));
      expect(screen.getByRole("checkbox")).toBeChecked();
      expect(screen.getByLabelText(numbersLabel)).toHaveValue("00234");
      changeNumbers(value);
      await user.click(commit());
      await user.click(await screen.findByText("上書きして実行"));
      expect(await screen.findByText("インポート完了")).toBeVisible();
      expect(mockCommitImport).toHaveBeenLastCalledWith(rows, [duplicateRow.product_code], value);
    },
  );

  it("REQ-104 / UI-01c-D8: 列の案内から要採番だけのCSVを選んでも、上書きや行エラーの修正を求めない", async () => {
    const user = userEvent.setup();
    mockPreviewImport.mockResolvedValue({
      status: "ok",
      data: makePreview({ valid_rows: [], duplicate_rows: [], needs_number_lines: [2] }),
    });
    renderWithClient(<ProductImportPage />);
    await user.click(screen.getByText("商品CSVの列名を確認する"));
    expect(
      screen.getByText(/必須の列は、商品コード・商品名・部門ID・売価・原価・税率/),
    ).toBeVisible();
    expect(screen.getByText(/任意の列は、.*JANコード・店内コード/)).toBeVisible();
    uploadCsv();
    expect(await screen.findByText("店内コードが要る行があります")).toBeVisible();
    expect(screen.queryByText("登録できる行がありません")).not.toBeInTheDocument();
  });

  it("REQ-104 csv_prepare: 要採番の行があれば確定を止め、準備の直後に確認して書出しだけでも終われる", async () => {
    const user = userEvent.setup();
    mockPreviewImport.mockResolvedValue({
      status: "ok",
      data: makePreview({ needs_number_lines: [3, 4] }),
    });
    mockPrepare.mockResolvedValue({
      status: "ok",
      data: { file_name: COPY, copy_sha256: HASH, row_count: 3 },
    });
    mockPreviewPrepared.mockResolvedValue({
      status: "ok",
      data: makePreview({
        valid_rows: [makeImportRow(), numbered("2402000010016", 3), numbered("2402000020015", 4)],
      }),
    });
    mockSave.mockResolvedValue("E:\\numbered.csv");
    mockExportPrepared.mockResolvedValue({ status: "ok", data: null });
    renderWithClient(<ProductImportPage />);
    uploadCsv();

    // 行番号と理由を示し、確定は押せない
    expect(await screen.findByText("店内コードが要る行があります")).toBeInTheDocument();
    expect(screen.getByText(/2 行（3、4 行目）は、JANコードが無いか/)).toBeInTheDocument();
    expect(commit()).toBeDisabled();
    expect(commit()).toHaveAccessibleDescription(
      "店内コードが要る行が残っているため、取り込めません。「番号入りCSVを準備」で番号を入れてから取り込んでください。",
    );

    // 対象外行の外部番号は先頭の 0 を保って渡し、入力した件数を示す
    await user.type(
      screen.getByLabelText("対象外行の外部番号（任意）"),
      "01234565\n\n4901234567887",
    );
    expect(screen.getByText(/入力した番号: 2 件/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "番号入りCSVを準備" }));

    expect(await screen.findByText("全 3 行を照合しました")).toBeInTheDocument();
    const [bytes, external] = mockPrepare.mock.calls[0];
    expect(new TextDecoder().decode(new Uint8Array(bytes))).toBe("商品コード,商品名\nP-001,はさみ");
    expect(external).toBe("01234565\n\n4901234567887");
    expect(mockPreviewPrepared).toHaveBeenCalledWith(COPY, HASH);
    // UI-01c-D20: 準備だけで登録しない。番号の表示と持出しの動作は保つ。
    expect(commit()).toBeEnabled();
    expect(screen.getByText(/まだ取り込んでいません/)).toBeVisible();
    expect(screen.queryByText("店内コードが要る行があります")).not.toBeInTheDocument();
    const numberedRow = screen.getByRole("row", { name: /2402000010016/ });
    expect(within(numberedRow).getAllByRole("cell", { name: "2402000010016" })).toHaveLength(2);
    expect(mockCommitImport).not.toHaveBeenCalled();

    // 書出しは選んだ写しと同じ名前の file を BIZ が写す
    await user.click(screen.getByRole("button", { name: "USB などへ書き出す" }));
    await waitFor(() => {
      expect(mockExportPrepared).toHaveBeenCalledWith(COPY, "E:\\numbered.csv");
    });
    expect(mockCommitImport).not.toHaveBeenCalled();
  });

  it.each([true, false])(
    "REQ-104 UI-01c-D20: 選び直し中に前のCSVを準備・確定しない（準備済み %s）",
    async (prepared) => {
      const user = userEvent.setup();
      const reading = createDeferred<Uint8Array>();
      mockPreviewImport.mockResolvedValue({ status: "ok", data: mixed });
      mockPrepare.mockResolvedValue({
        status: "ok",
        data: { file_name: COPY, copy_sha256: HASH, row_count: 2 },
      });
      mockPreviewPrepared.mockResolvedValue({ status: "ok", data: mixed });
      mockOpen.mockResolvedValueOnce(null).mockResolvedValueOnce("B.csv");
      mockReadFile.mockReturnValueOnce(reading.promise);
      renderWithClient(<ProductImportPage />);
      uploadCsv();
      await screen.findByText("番号入りCSVを準備");
      if (prepared) {
        await user.click(prepare());
        await screen.findByText("全 2 行を照合しました");
      }
      const pick = screen.getByRole("button", { name: /ファイルを選び直す/ });
      await user.click(pick);
      expect(mockReadFile).not.toHaveBeenCalled();
      expect(commit()).toBeEnabled();
      await user.click(pick);
      await waitFor(() => {
        expect(mockReadFile).toHaveBeenCalledWith("B.csv");
      });
      await user.click(commit());
      expect(mockCommitImport).not.toHaveBeenCalled();
      expect(commit()).toBeDisabled();
      if (!prepared) expect(prepare()).toBeDisabled();
      reading.resolve(new Uint8Array([1]));
      expect(await screen.findByText(/ファイル: B.csv/)).toBeVisible();
      expect(commit()).toBeEnabled();
      expect(mockPrepare).toHaveBeenCalledTimes(prepared ? 1 : 0);
    },
  );

  it("REQ-104 UI-01c-D20: 前の選択の終了で待機を解かず、最新の読取り失敗で選び直せる", async () => {
    const user = userEvent.setup();
    const pending = createDeferred<Uint8Array>();
    mockPreviewImport.mockResolvedValue({ status: "ok", data: mixed });
    mockOpen
      .mockResolvedValueOnce("先.csv")
      .mockResolvedValueOnce("後.csv")
      .mockResolvedValueOnce("失敗.csv");
    const second = createDeferred<Uint8Array>();
    mockReadFile
      .mockReturnValueOnce(pending.promise)
      .mockReturnValueOnce(second.promise)
      .mockRejectedValueOnce(new Error("unreadable"));
    renderWithClient(<ProductImportPage />);
    uploadCsv();
    const pick = await screen.findByRole("button", { name: /ファイルを選び直す/ });
    await user.click(pick);
    await user.click(pick);
    await act(async () => {
      pending.resolve(new Uint8Array([1]));
      await pending.promise;
    });
    expect(commit()).toBeDisabled();
    second.resolve(new Uint8Array([2]));
    await screen.findByText(/ファイル: 後.csv/);
    await user.click(screen.getByRole("button", { name: /ファイルを選び直す/ }));
    expect(screen.getByText(/ファイル: 後.csv/)).toBeVisible();
    expect(commit()).toBeEnabled();
    expect(mockCommitImport).not.toHaveBeenCalled();
  });

  it("REQ-104 prepared_import direct_commit: 写しの行と準備時の入力で確定し、拒否・確認取消から戻れる", async () => {
    const user = userEvent.setup();
    const external = "00123\n\n00456";
    const newRow = numbered("2402000020015", 4);
    const save = createDeferred<Awaited<ReturnType<typeof commands.commitImport>>>();
    mockPreviewImport.mockResolvedValue({
      status: "ok",
      data: makePreview({ ...mixed, needs_number_lines: [4] }),
    });
    mockPrepare.mockResolvedValue({
      status: "ok",
      data: { file_name: COPY, copy_sha256: HASH, row_count: 2 },
    });
    mockPreviewPrepared.mockResolvedValue({
      status: "ok",
      data: { ...mixed, valid_rows: [newRow] },
    });
    mockCommitImport
      .mockResolvedValueOnce(failure("相手の行も選んでください"))
      .mockReturnValueOnce(save.promise);
    const { queryClient } = renderWithClient(<ProductImportPage />);
    const spy = vi.spyOn(queryClient, "invalidateQueries");
    uploadCsv();
    await user.click(await screen.findByRole("checkbox"));
    expect(screen.getByText(/準備後に.*上書き/)).toBeVisible();
    changeNumbers(external);
    await user.click(prepare());
    expect(await screen.findByText("全 2 行を照合しました")).toBeVisible();
    expect(screen.getByRole("checkbox")).not.toBeChecked();
    expect(screen.getByText(/このPCで予約した番号/)).toBeInTheDocument();
    expect(screen.getByText(/対象外行の外部番号（2 件）/)).toBeVisible();
    expect(screen.getByText(/00123/)).toHaveTextContent("00456");
    await user.click(commit());
    await user.click(await screen.findByRole("button", { name: "戻る" }));
    expect(mockCommitImport).toHaveBeenCalledWith([newRow], [], external);
    expect(screen.getByText("全 2 行を照合しました")).toBeVisible();
    await user.click(screen.getByRole("checkbox"));
    await user.click(commit());
    await user.click(screen.getByRole("button", { name: "キャンセル" }));
    expect(screen.getByRole("checkbox")).toBeChecked();
    expect(mockCommitImport).toHaveBeenCalledTimes(1);
    await user.click(commit());
    await user.dblClick(screen.getByRole("button", { name: "上書きして実行" }));
    expect(await screen.findByText("インポート中...")).toBeDisabled();
    expect(screen.getByRole("checkbox")).toBeDisabled();
    expect(screen.queryByRole("button", { name: "ファイルの選択へ戻る" })).toBeNull();
    expect(screen.queryByRole("button", { name: "USB などへ書き出す" })).toBeNull();
    expect(screen.getByRole("button", { name: /ファイルを選び直す/ })).toBeDisabled();
    expect(mockCommitImport).toHaveBeenCalledTimes(2);
    expect(mockCommitImport).toHaveBeenLastCalledWith(
      [newRow, duplicateRow],
      [duplicateRow.product_code],
      external,
    );
    save.resolve({ status: "ok", data: { created_count: 1, updated_count: 1, skipped_count: 0 } });
    expect(await screen.findByText("インポート完了")).toBeVisible();
    expect(mockExportPrepared).not.toHaveBeenCalled();
    expect(mockOpen).not.toHaveBeenCalled();
    expect(mockPreviewImport).toHaveBeenCalledTimes(1);
    await waitFor(() => {
      expectExactInvalidations(spy.mock.calls, d052InvalidationOracle.productImport());
    });
  });

  it("REQ-104 prepared_import direct_commit: 更新だけなら上書きを選んでから実行を案内する", async () => {
    const user = userEvent.setup();
    const preview = { ...mixed, valid_rows: [] };
    mockPreviewImport.mockResolvedValue({ status: "ok", data: preview });
    mockPrepare.mockResolvedValue({
      status: "ok",
      data: { file_name: COPY, copy_sha256: HASH, row_count: 1 },
    });
    mockPreviewPrepared.mockResolvedValue({ status: "ok", data: preview });
    renderWithClient(<ProductImportPage />);
    uploadCsv();
    await user.click(await screen.findByText("番号入りCSVを準備"));
    expect(await screen.findByText("全 1 行を照合しました")).toBeVisible();
    expect(commit()).toBeDisabled();
    expect(screen.queryByText(/このPCに登録する場合/)).toBeNull();
    expect(screen.getByText(/更新する商品の/)).toBeVisible();
    await user.click(screen.getByRole("checkbox"));
    expect(screen.getByText(/このPCに登録する場合/)).toBeVisible();
    await user.click(commit());
    await user.click(screen.getByRole("button", { name: "キャンセル" }));
    expect(screen.getByRole("checkbox")).toBeChecked();
    expect(mockCommitImport).not.toHaveBeenCalled();
  });

  it.each(["bad", HASH])(
    "REQ-104 prepared_import copy_identity: 照合できない写しを確定しない %s",
    async (hash) => {
      const user = userEvent.setup();
      mockPreviewImport.mockResolvedValue({ status: "ok", data: mixed });
      mockPrepare.mockResolvedValue({
        status: "ok",
        data: { file_name: COPY, copy_sha256: hash, row_count: 2 },
      });
      mockPreviewPrepared.mockResolvedValue(
        failure("元のCSVを選び直してください", "expected_sha256"),
      );
      renderWithClient(<ProductImportPage />);
      uploadCsv();
      await user.click(await screen.findByText("番号入りCSVを準備"));
      expect(await screen.findByText(/元のCSVを選び直し/)).toBeVisible();
      expect(screen.queryByText("写しの内容をもう一度確かめる")).toBeNull();
      expect(screen.queryByText("インポート実行")).toBeNull();
      expect(mockCommitImport).not.toHaveBeenCalled();
      expect(mockPreviewPrepared).toHaveBeenCalledTimes(hash === HASH ? 1 : 0);
    },
  );

  it("REQ-104 csv_prepare: 準備の失敗は行番号と欄の文を出し、panel と入力を残す（写しの preview へ進まない）", async () => {
    const user = userEvent.setup();
    const MISMATCH =
      "番号入りCSVの 51 行目の「商品名」が元のCSVと一致しません。今回は新たに番号を予約していません。もう一度準備してください";
    mockPreviewImport.mockResolvedValue({
      status: "ok",
      data: makePreview({ needs_number_lines: [51] }),
    });
    mockPrepare.mockResolvedValue({
      status: "error",
      error: {
        kind: "import_error",
        message: MISMATCH,
        field: null,
        error_id: null,
        stocktake_recovery: null,
      },
    });
    renderWithClient(<ProductImportPage />);
    uploadCsv();
    await user.click(await screen.findByRole("button", { name: "番号入りCSVを準備" }));

    expect(await screen.findByText(MISMATCH)).toBeInTheDocument();
    expect(screen.getByText("番号入りCSVを準備できませんでした")).toBeInTheDocument();
    expect(screen.getByText("店内コードが要る行があります")).toBeInTheDocument();
    expect(screen.queryByText(/行を照合しました/)).not.toBeInTheDocument();
    expect(mockPreviewPrepared).not.toHaveBeenCalled();
  });

  it("REQ-104 csv_prepare: 準備の間はファイルを選び直せない（表示名・行・書出しの対象が同じ選択のものになる）", async () => {
    // Final round 1 の Codex P2-10（60 §60.3）: 準備の応答が、後から選んだ別の file の preview を上書きしない
    const user = userEvent.setup();
    mockPreviewImport.mockResolvedValue({
      status: "ok",
      data: makePreview({ needs_number_lines: [3] }),
    });
    const preparing = createDeferred<Awaited<ReturnType<typeof commands.prepareInstoreCodeCsv>>>();
    mockPrepare.mockReturnValue(preparing.promise);
    mockPreviewPrepared.mockResolvedValue({
      status: "ok",
      data: makePreview({ valid_rows: [numbered("2402000010016", 3)] }),
    });
    renderWithClient(<ProductImportPage />);
    uploadCsv();
    await user.click(await screen.findByRole("button", { name: "番号入りCSVを準備" }));

    const reselect = screen.getByRole("button", { name: "ファイルを選び直す（商品マスタCSV）" });
    await waitFor(() => {
      expect(reselect).toBeDisabled();
    });
    expect(mockPreviewImport).toHaveBeenCalledTimes(1);

    await act(async () => {
      preparing.resolve({
        status: "ok",
        data: { file_name: COPY, copy_sha256: HASH, row_count: 1 },
      });
      await preparing.promise;
    });
    expect(await screen.findByText("全 1 行を照合しました")).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "ファイルを選び直す（商品マスタCSV）" }),
    ).toBeEnabled();
  });

  it("REQ-104 csv_prepare: 店内コード入りで要採番が 0 行の CSV も、番号を変えずに準備（照合・写しの保存・書出し）へ進める", async () => {
    // Final round 1 の Codex P2-17（60 §60.3、initial-load-runbook 流れ 1 手順 5 の訂正版）
    const user = userEvent.setup();
    mockPreviewImport.mockResolvedValue({
      status: "ok",
      data: makePreview({ valid_rows: [numbered("2402000010016", 2)] }),
    });
    mockPrepare.mockResolvedValue({
      status: "ok",
      data: { file_name: COPY, copy_sha256: HASH, row_count: 1 },
    });
    mockPreviewPrepared.mockResolvedValue({
      status: "ok",
      data: makePreview({ valid_rows: [numbered("2402000010016", 2)] }),
    });
    renderWithClient(<ProductImportPage />);
    uploadCsv();

    expect(await screen.findByText("番号を変えずに写しを保存できます")).toBeInTheDocument();
    expect(screen.queryByText("店内コードが要る行があります")).not.toBeInTheDocument();
    // 要採番が無いので、そのまま取り込むこともできる
    expect(screen.getByRole("button", { name: "インポート実行" })).toBeEnabled();

    await user.click(screen.getByRole("button", { name: "番号入りCSVを準備" }));

    expect(await screen.findByText("全 1 行を照合しました")).toBeInTheDocument();
    expect(mockPrepare).toHaveBeenCalledTimes(1);
    expect(screen.getByRole("button", { name: "USB などへ書き出す" })).toBeInTheDocument();
  });

  it("REQ-104 / UI-01c-D8: 番号の衝突・割当の不一致がある間は、正常行があっても確定できない", async () => {
    mockPreviewImport.mockResolvedValue({
      status: "ok",
      data: makePreview({
        error_rows: [
          {
            line_no: 3,
            raw_data: {},
            errors: ["店内コード 2401000010019 は別の商品（X-1）に発行した番号です"],
          },
        ],
        has_number_conflict: true,
      }),
    });
    renderWithClient(<ProductImportPage />);
    uploadCsv();

    const commit = await screen.findByRole("button", { name: "インポート実行" });
    expect(commit).toBeDisabled();
    expect(commit).toHaveAccessibleDescription(
      /番号の重なりや割当の不一致があるため、取り込めません/,
    );
    expect(screen.queryByRole("button", { name: "番号入りCSVを準備" })).not.toBeInTheDocument();
  });

  it("REQ-104 csv_prepare TD-1338: 同じ欄の形式と衝突を両方示し、形式だけなら正常行を取り込める", async () => {
    const format = "店内コードの先頭が24ではありません";
    const conflict = "店内コードが別の商品の元JANと重なっています";
    const preview = (errors: string[], has_number_conflict: boolean) =>
      makePreview({
        error_rows: [{ line_no: 3, raw_data: {}, errors }],
        has_number_conflict,
      });
    mockPreviewImport
      .mockResolvedValueOnce({ status: "ok", data: preview([format, conflict], true) })
      .mockResolvedValueOnce({ status: "ok", data: preview([format], false) });
    mockCommitImport.mockResolvedValue({
      status: "ok",
      data: { created_count: 1, updated_count: 0, skipped_count: 0 },
    });
    renderWithClient(<ProductImportPage />);
    uploadCsv();
    expect(await screen.findByText(`${format} / ${conflict}`)).toBeVisible();
    expect(commit()).toBeDisabled();
    reselect("形式だけ");
    await screen.findByText(format);
    fireEvent.click(commit());
    await screen.findByText("インポート完了");
    expect(mockCommitImport).toHaveBeenCalledWith(makePreview().valid_rows, [], "");
  });

  it("REQ-104 csv_prepare: 作成した番号入りCSV を新しい順に並べ、選んだ写しを確かめ直せる", async () => {
    const user = userEvent.setup();
    mockListPrepared.mockResolvedValue({
      status: "ok",
      data: [
        { file_name: COPY, created_at: "2026-12-10 09:00:00" },
        { file_name: OLDER, created_at: "2026-12-09 18:00:00" },
      ],
    });
    mockPreviewPrepared.mockResolvedValue({
      status: "ok",
      data: makePreview({ valid_rows: [numbered("2402000010016", 2)] }),
    });
    renderWithClient(<ProductImportPage />);

    expect(await screen.findByText("作成した番号入りCSV")).toBeInTheDocument();
    const rows = screen.getAllByRole("row").slice(1);
    expect(rows.map((row) => row.textContent)).toEqual([
      `2026-12-10 09:00:00${COPY}内容を確かめるUSB などへ書き出す`,
      `2026-12-09 18:00:00${OLDER}内容を確かめるUSB などへ書き出す`,
    ]);

    await user.click(screen.getByRole("button", { name: `内容を確かめる: ${OLDER}` }));

    expect(await screen.findByText("作成した番号入りCSVの内容です")).toBeInTheDocument();
    expect(mockPreviewPrepared).toHaveBeenCalledWith(OLDER, null);
    expect(screen.getByText(/確認用です。取り込むには元のCSV/)).toBeVisible();
    expect(screen.getByText(/このPCで予約した番号/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "インポート実行" })).not.toBeInTheDocument();
    expect(mockPreviewImport).not.toHaveBeenCalled();
  });
});

describe("ProductImportPage の JAN の入れ直しの案内（UI-01c-D19、68 §68.4、TD-1281）", () => {
  const FIX_JAN = { productCode: "0490000000024", name: "毛糸 白" };

  it("REQ-907: 「復元の後に直す品」の一覧から移ったときは、品名・商品キーと手順を出し、取込みの後に一覧へ戻る link を出す", async () => {
    const user = userEvent.setup();
    const row = makeImportRow({ product_code: FIX_JAN.productCode, name: FIX_JAN.name });
    mockPreviewImport.mockResolvedValue({
      status: "ok",
      data: makePreview({
        valid_rows: [],
        duplicate_rows: [duplicate(row)],
      }),
    });
    mockCommitImport.mockResolvedValue({
      status: "ok",
      data: { created_count: 0, updated_count: 1, skipped_count: 0 },
    });
    renderWithClient(<ProductImportPage fixJan={FIX_JAN} />);

    const guide = screen.getByRole("region", { name: "毛糸 白 の JAN を入れ直します" });
    expect(guide).toHaveTextContent(
      "毛糸 白 の JAN を入れ直します商品キー 0490000000024" +
        "商品 CSV の 毛糸 白 の行で、「商品コード」の欄に商品キー 0490000000024 を書きます。" +
        "同じ行の「JANコード」の欄に、箱にある JAN を書きます。" +
        "商品名・売価などのほかの欄は、今の登録と同じ内容にします（CSV の内容で上書きします）。" +
        "その商品 CSV を、この画面の「ファイルを選択」で読み込みます。" +
        "「既存商品との重複」の表で、0490000000024 の「上書き」を選びます。" +
        "「インポート実行」を押し、確認の「上書きして実行」を押します。" +
        "取り込みが済むと、「復元の後に直す品の一覧へ戻る」が出ます。",
    );
    expect(within(guide).getAllByRole("listitem")).toHaveLength(6);
    expect(screen.queryByRole("link", { name: "復元の後に直す品の一覧へ戻る" })).toBeNull();

    // 案内のとおりに上書きを選んで取り込む（案内は preview の間も出ている）
    uploadCsv();
    await user.click(await screen.findByRole("checkbox", { name: "0490000000024 を上書き" }));
    expect(screen.getByRole("region", { name: "毛糸 白 の JAN を入れ直します" })).toBeVisible();
    await user.click(screen.getByRole("button", { name: "インポート実行" }));
    await user.click(await screen.findByRole("button", { name: "上書きして実行" }));

    // 取込みの後: 一覧へ戻る link（戻った訪問で、一覧が直し終わった結果を出す）
    expect(await screen.findByText("インポート完了")).toBeInTheDocument();
    const back = screen.getByRole("link", { name: "復元の後に直す品の一覧へ戻る" });
    expect(back).toHaveAttribute("href", "/settings/backup");
    expect(mockMarkReturned).not.toHaveBeenCalled();
    await user.click(back);
    expect(mockMarkReturned).toHaveBeenCalledTimes(1);
  });

  it("REQ-907: 一覧を経ずに開いた取込みの画面には、案内も一覧へ戻る link も出さない", async () => {
    const user = userEvent.setup();
    mockPreviewImport.mockResolvedValue({ status: "ok", data: makePreview() });
    mockCommitImport.mockResolvedValue({
      status: "ok",
      data: { created_count: 1, updated_count: 0, skipped_count: 0 },
    });
    renderWithClient(<ProductImportPage />);

    expect(screen.queryByText(/JAN を入れ直します/)).toBeNull();
    uploadCsv();
    await user.click(await screen.findByRole("button", { name: "インポート実行" }));
    expect(await screen.findByText("インポート完了")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "復元の後に直す品の一覧へ戻る" })).toBeNull();
    expect(screen.getByRole("link", { name: "商品一覧を確認" })).toBeInTheDocument();
  });
});

describe("ProductImportPage の控えを戻した後の案内（UI-01c-D21、TD-1519）", () => {
  const HEADING = "控え（バックアップ）を戻した後に、前にも準備したCSVを選んだとき";
  const PARAGRAPHS = [
    "控えを戻すと、前に準備したCSVと番号の対応が失われることがあります。商品コードもJANコードも空の行は、同じCSVでも新しい番号が付くことがあります。その行の品がもう登録されているときは、そのまま取り込むと、同じ品がもう 1 つ登録されることがあります。",
    "商品コードもJANコードも空の行で、品がもう登録されているものは、「商品検索・一覧」でその品の商品コードを確かめて、元のCSVの「商品コード」の欄に書いてください。「一括インポート」に戻り、「ファイルを選択」で直したCSVを読み込んでください。その行が「既存商品との重複」に出るか確かめてください。「エラー行」に出たときは、その行の案内に従ってください。対象外行の外部番号を入力していた場合は、もう一度入力してください。まだ登録していない品の行は、そのままで構いません。「インポート実行」を押す前に、画面上部の「新規候補」の件数が、今回新しく登録する品の数と合うか確かめてください。",
  ];
  const setting = (key: string, value: string) => ({
    key,
    value,
    updated_at: "2026-12-16T09:00:00",
  });
  const restored = {
    status: "ok" as const,
    // 一覧から売上の取込みの項目を外した後の値（空文字）でも、key があれば戻したことがある
    data: [setting("restore_sales_reimport_since", "")],
  };
  const notRestored = { status: "ok" as const, data: [setting("backup_dir", "E:\\backup")] };

  async function selectCsv(needsNumberLines: number[]) {
    mockPreviewImport.mockResolvedValue({
      status: "ok",
      data: makePreview({ needs_number_lines: needsNumberLines }),
    });
    uploadCsv();
    await screen.findByText(/ファイル: products.csv/);
    await waitFor(() => {
      expect(mockGetSettings).toHaveBeenCalled();
    });
  }

  /** 「店内コードが要る行があります」の枠（無ければ null） */
  function needsNumberCard() {
    return (
      screen
        .queryByText("店内コードが要る行があります")
        ?.closest<HTMLElement>('[data-slot="card"]') ?? null
    );
  }

  it("REQ-104: 控えを戻したことのある DB で要採番の行のある CSV を選ぶと、枠の中に見出しと 2 つの段の全文を畳まずに出す", async () => {
    mockGetSettings.mockResolvedValue(restored);
    renderWithClient(<ProductImportPage />);
    await selectCsv([2]);

    const card = needsNumberCard();
    if (card === null) throw new Error("店内コードが要る行の枠が無い");
    const guide = await within(card).findByRole("region", { name: HEADING });
    expect(within(guide).getByRole("heading", { name: HEADING })).toBeVisible();
    for (const paragraph of PARAGRAPHS) {
      expect(within(guide).getByText(paragraph)).toBeVisible();
    }
    expect(guide.closest("details")).toBeNull();
  });

  it("REQ-104: 設定を読めて key が無いときと、要採番の行が無いときは出さない", async () => {
    mockGetSettings.mockResolvedValue(notRestored);
    const first = renderWithClient(<ProductImportPage />);
    await selectCsv([2]);
    expect(needsNumberCard()).not.toBeNull();
    expect(screen.queryByText(HEADING)).not.toBeInTheDocument();
    first.unmount();

    for (const settings of [restored, failure("設定を読めません")]) {
      mockGetSettings.mockReset();
      mockGetSettings.mockResolvedValue(settings);
      const page = renderWithClient(<ProductImportPage />);
      await selectCsv([]);
      expect(await screen.findByText("取り込む番号の確認")).toBeVisible();
      expect(screen.queryByText(HEADING)).not.toBeInTheDocument();
      page.unmount();
    }
  });

  it("REQ-104: 設定を読めなかったときは、要採番の行があれば出す（読めないことを、戻していないことにしない）", async () => {
    mockGetSettings.mockResolvedValue(failure("設定を読めません"));
    renderWithClient(<ProductImportPage />);
    await selectCsv([2, 3]);

    const card = needsNumberCard();
    if (card === null) throw new Error("店内コードが要る行の枠が無い");
    expect(await within(card).findByRole("region", { name: HEADING })).toBeVisible();
  });

  it("REQ-104: 今回の設定をまだ取得できていない間は、要採番の行があれば出し、取得できて key が無いと分かれば外す", async () => {
    // 設定の返事が CSV の確認より遅いと、案内を一度も読めないまま「番号入りCSVを準備」「インポート実行」へ進めた
    const late = createDeferred<Awaited<ReturnType<typeof commands.getSettings>>>();
    mockGetSettings.mockReturnValue(late.promise);
    renderWithClient(<ProductImportPage />);
    await selectCsv([2]);

    // 設定の返事はまだ無い。準備へ進める時点で、枠の中に案内が出ている
    const card = needsNumberCard();
    if (card === null) throw new Error("店内コードが要る行の枠が無い");
    expect(within(card).getByRole("region", { name: HEADING })).toBeVisible();
    expect(within(card).getByRole("button", { name: "番号入りCSVを準備" })).toBeEnabled();

    await act(async () => {
      late.resolve(notRestored);
      await late.promise;
    });
    await waitFor(() => {
      expect(screen.queryByText(HEADING)).not.toBeInTheDocument();
    });
    expect(needsNumberCard()).not.toBeNull();
  });

  it("REQ-104: 画面を開くたびに設定を読み直す（前に開いたときの結果を使い回さない）", async () => {
    mockGetSettings.mockResolvedValue(notRestored);
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const open = () =>
      render(
        <QueryClientProvider client={queryClient}>
          <ProductImportPage />
        </QueryClientProvider>,
      );
    const first = open();
    await selectCsv([2]);
    expect(screen.queryByText(HEADING)).not.toBeInTheDocument();
    first.unmount();

    // 控えを戻してから、同じ画面を開き直す
    mockGetSettings.mockResolvedValue(restored);
    open();
    await selectCsv([2]);
    expect(await screen.findByRole("region", { name: HEADING })).toBeVisible();
    expect(mockGetSettings).toHaveBeenCalledTimes(2);
  });
});

describe("ProductImportPage (UI-01c / REQ-104)", () => {
  it("UI-01c-D8: 有効行があれば商品インポートを確定できる", async () => {
    const user = userEvent.setup();
    const preview = makePreview();
    mockPreviewImport.mockResolvedValue({ status: "ok", data: preview });
    mockCommitImport.mockResolvedValue({
      status: "ok",
      data: { created_count: 1, updated_count: 0, skipped_count: 0 },
    });

    const { queryClient } = renderWithClient(<ProductImportPage />);
    const invalidateSpy = vi.spyOn(queryClient, "invalidateQueries");
    uploadCsv();

    expect(await screen.findByText("P-001")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "インポート実行" }));

    await waitFor(() => {
      expect(mockCommitImport).toHaveBeenCalledWith(preview.valid_rows, [], "");
    });
    expect(await screen.findByText("インポート完了")).toBeInTheDocument();
    expect(screen.getByText("新規登録")).toBeInTheDocument();
    expect(screen.getByText("上書き更新")).toBeInTheDocument();
    expect(screen.getByText("スキップ")).toBeInTheDocument();
    expect(screen.getByText("1 件")).toBeInTheDocument();
    expect(screen.getAllByText("0 件")).toHaveLength(2);
    await waitFor(() => {
      expectExactInvalidations(invalidateSpy.mock.calls, d052InvalidationOracle.productImport());
    });
  });

  it("UI-01c-D12: commit 中は離脱導線と再選択を出さない", async () => {
    const user = userEvent.setup();
    const preview = makePreview();
    const commitDeferred = createDeferred<{
      status: "ok";
      data: { created_count: number; updated_count: number; skipped_count: number };
    }>();
    mockPreviewImport.mockResolvedValue({ status: "ok", data: preview });
    mockCommitImport.mockReturnValue(commitDeferred.promise);

    renderWithClient(<ProductImportPage />);
    uploadCsv();
    await user.click(await screen.findByRole("button", { name: "インポート実行" }));

    await waitFor(() => {
      expect(screen.queryByRole("link", { name: "商品一覧へ戻る" })).not.toBeInTheDocument();
      expect(screen.getByRole("button", { name: "インポート中..." })).toBeDisabled();
      expect(
        screen.getByRole("button", { name: "ファイルを選び直す（商品マスタCSV）" }),
      ).toBeDisabled();
    });

    act(() => {
      commitDeferred.resolve({
        status: "ok",
        data: { created_count: 1, updated_count: 0, skipped_count: 0 },
      });
    });
  });

  it("REQ-104 / UI-01c-D9: 見出しだけならデータ行が必要と案内する", async () => {
    mockPreviewImport.mockResolvedValue({
      status: "ok",
      data: makePreview({ valid_rows: [], duplicate_rows: [], error_rows: [] }),
    });
    renderWithClient(<ProductImportPage />);
    uploadCsv();
    expect(await screen.findByText(/データ行のあるCSV/)).toBeVisible();
    expect(screen.getByRole("button", { name: "インポート実行" })).toBeDisabled();
  });

  it("REQ-104 / UI-01c-D6・D11: 未選択の重複行だけをスキップ件数に含める", async () => {
    const preview = makePreview({
      duplicate_rows: [duplicate(makeImportRow({ line_no: 3, product_code: "P-002" }))],
      error_rows: [{ line_no: 4, raw_data: {}, errors: ["価格が不正です"] }],
    });
    mockPreviewImport.mockResolvedValue({ status: "ok", data: preview });
    mockCommitImport.mockResolvedValue({
      status: "ok",
      data: { created_count: 1, updated_count: 0, skipped_count: 0 },
    });
    renderWithClient(<ProductImportPage />);
    uploadCsv();
    fireEvent.click(await screen.findByRole("button", { name: "インポート実行" }));
    expect((await screen.findByText("スキップ")).parentElement).toHaveTextContent("1 件");
    expect(mockCommitImport).toHaveBeenCalledWith(preview.valid_rows, [], "");
  });

  it("UI-01c-D7: 選択した重複行だけを commit 対象と overwriteCodes に含める", async () => {
    const user = userEvent.setup();
    const duplicateRow = makeImportRow({ line_no: 3, product_code: "P-002", name: "布" });
    const preview = makePreview({
      duplicate_rows: [
        duplicate(duplicateRow),
        duplicate(makeImportRow({ line_no: 4, product_code: "P-003" })),
      ],
    });
    mockPreviewImport.mockResolvedValue({ status: "ok", data: preview });
    mockCommitImport.mockResolvedValue({
      status: "ok",
      data: { created_count: 1, updated_count: 1, skipped_count: 0 },
    });

    renderWithClient(<ProductImportPage />);
    uploadCsv();

    await user.click(await screen.findByLabelText("P-002 を上書き"));
    await user.click(screen.getByRole("button", { name: "インポート実行" }));
    await user.click(await screen.findByRole("button", { name: "上書きして実行" }));

    await waitFor(() => {
      expect(mockCommitImport).toHaveBeenCalledWith(
        [...preview.valid_rows, duplicateRow],
        ["P-002"],
        "",
      );
    });
    expect((await screen.findByText("スキップ")).parentElement).toHaveTextContent("1 件");
  });

  it("J3 commit rejection shows the named row and keeps the preview", async () => {
    // 60 の D-118 の節: 確定の TX で行が拒まれたら Alert に BIZ の文をそのまま出し、
    // 「戻る」で preview と上書きの選択に戻る
    const user = userEvent.setup();
    const duplicateRow = makeImportRow({ line_no: 3, product_code: "P-002", name: "布" });
    const preview = makePreview({
      duplicate_rows: [duplicate(duplicateRow)],
    });
    const message =
      "商品 P-002 の行: 同じ JAN の商品（P-009）があるため、在庫連動にできません。読み込みの後に登録か売上が変わったか、上書きを選んだほかの行と重なったため、取込みを止めました（どの行も取り込んでいません）。その行をスキップにするか、ファイルを選び直してもう一度読み込んでください";
    mockPreviewImport.mockResolvedValue({ status: "ok", data: preview });
    mockCommitImport.mockResolvedValue({
      status: "error",
      error: {
        kind: "validation",
        message,
        field: null,
        error_id: null,
        stocktake_recovery: null,
      },
    });

    renderWithClient(<ProductImportPage />);
    uploadCsv();
    await user.click(await screen.findByLabelText("P-002 を上書き"));
    await user.click(screen.getByRole("button", { name: "インポート実行" }));
    await user.click(await screen.findByRole("button", { name: "上書きして実行" }));

    expect(await screen.findByText("インポートに失敗しました")).toBeInTheDocument();
    expect(screen.getByText(message)).toBeInTheDocument();
    expect(screen.queryByText("インポート完了")).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "戻る" }));
    expect(await screen.findByLabelText("P-002 を上書き")).toBeChecked();
    expect(screen.getByText("P-001")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "インポート実行" })).toBeEnabled();
  });

  it("UI-01c-D8: エラー行だけの preview では commit を実行しない", async () => {
    mockPreviewImport.mockResolvedValue({
      status: "ok",
      data: makePreview({
        valid_rows: [],
        duplicate_rows: [],
        error_rows: [{ line_no: 2, raw_data: {}, errors: ["商品コードが空です"] }],
        needs_number_lines: [],
        has_number_conflict: false,
      }),
    });

    renderWithClient(<ProductImportPage />);
    uploadCsv();

    expect(await screen.findByText("登録できる行がありません")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "インポート実行" })).toBeDisabled();
    expect(mockCommitImport).not.toHaveBeenCalled();
  });
});

it("⑮ SC4: 確定済みの操作説明を全文表示する", () => {
  renderWithClient(<ProductImportPage />);
  expect(screen.getByText("上限 20MB")).toBeVisible();
  expect(
    screen.getByText(
      "CSVファイルから複数の商品をまとめて登録・更新するページです。ファイルを選ぶと新規登録候補・既存商品との重複・エラー・要採番を確認でき、重複行は初期状態でスキップされるので上書きする行だけ個別に選んで取り込みます。取り込みを実行すると、新規登録・上書き更新・スキップの件数が画面に表示されます。",
    ),
  ).toBeInTheDocument();
});
