import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactNode } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type ImportPreview, type ImportRow } from "@/lib/bindings";
import { d052InvalidationOracle, expectExactInvalidations } from "@/test/invalidation-oracle";
import { ProductImportPage } from "./ProductImportPage";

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
    },
  };
});

const mockSave = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/plugin-dialog", () => ({ save: mockSave }));

const mockPreviewImport = vi.mocked(commands.previewImport);
const mockCommitImport = vi.mocked(commands.commitImport);
const mockPrepare = vi.mocked(commands.prepareInstoreCodeCsv);
const mockListPrepared = vi.mocked(commands.listPreparedInstoreCsvs);
const mockPreviewPrepared = vi.mocked(commands.previewPreparedInstoreCsv);
const mockExportPrepared = vi.mocked(commands.exportPreparedInstoreCsv);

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

function uploadCsv() {
  const file = new File(["商品コード,商品名\nP-001,はさみ"], "products.csv", {
    type: "text/csv",
  });
  fireEvent.drop(screen.getByTestId("file-picker-dropzone"), {
    dataTransfer: { files: [file] },
  });
}

beforeEach(() => {
  mockPreviewImport.mockReset();
  mockCommitImport.mockReset();
  mockPrepare.mockReset();
  mockListPrepared.mockReset();
  mockListPrepared.mockResolvedValue({ status: "ok", data: [] });
  mockPreviewPrepared.mockReset();
  mockExportPrepared.mockReset();
  mockSave.mockReset();
  mockMarkReturned.mockReset();
});

describe("ProductImportPage の番号入りCSV（UI-01c-D5・D8、60 §60.3–4、D-188）", () => {
  const COPY = "product-csv-20261210-090000-0a1b2c3d.csv";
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
    mockPrepare.mockResolvedValue({ status: "ok", data: { file_name: COPY, row_count: 1 } });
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
    expect(mockPreviewPrepared.mock.calls).toEqual([[COPY], [COPY]]);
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
    mockPrepare.mockResolvedValue({ status: "ok", data: { file_name: COPY, row_count: 1 } });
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

  it("REQ-104 csv_prepare: 要採番の行があれば確定を止め、準備すると写しを読取り専用で示して書き出せる", async () => {
    const user = userEvent.setup();
    mockPreviewImport.mockResolvedValue({
      status: "ok",
      data: makePreview({ needs_number_lines: [3, 4] }),
    });
    mockPrepare.mockResolvedValue({ status: "ok", data: { file_name: COPY, row_count: 3 } });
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
    const commit = screen.getByRole("button", { name: "インポート実行" });
    expect(commit).toBeDisabled();
    expect(commit).toHaveAccessibleDescription(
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
    expect(mockPreviewPrepared).toHaveBeenCalledWith(COPY);
    // 写しは読取り専用: 確定の button も準備の panel も出さず、番号は文字のまま見える
    expect(screen.queryByRole("button", { name: "インポート実行" })).not.toBeInTheDocument();
    expect(screen.queryByText("店内コードが要る行があります")).not.toBeInTheDocument();
    expect(screen.getByText("2402000010016")).toBeInTheDocument();
    expect(mockCommitImport).not.toHaveBeenCalled();

    // 書出しは選んだ写しと同じ名前の file を BIZ が写す
    await user.click(screen.getByRole("button", { name: "USB などへ書き出す" }));
    await waitFor(() => {
      expect(mockExportPrepared).toHaveBeenCalledWith(COPY, "E:\\numbered.csv");
    });
  });

  it("REQ-104 csv_prepare: 準備の失敗は行番号と欄の文を出し、panel と入力を残す（写しの preview へ進まない）", async () => {
    const user = userEvent.setup();
    const MISMATCH =
      "番号入りCSVの 51 行目の「商品名」が元のCSVと一致しません。一覧には載せず、番号の予約もしていません。もう一度準備してください";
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
      preparing.resolve({ status: "ok", data: { file_name: COPY, row_count: 1 } });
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
    mockPrepare.mockResolvedValue({ status: "ok", data: { file_name: COPY, row_count: 1 } });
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
      /別の商品に発行した番号の行があるため、取り込めません/,
    );
    expect(screen.queryByRole("button", { name: "番号入りCSVを準備" })).not.toBeInTheDocument();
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
    expect(mockPreviewPrepared).toHaveBeenCalledWith(OLDER);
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
        duplicate_rows: [
          { line_no: 2, import_row: row, existing_product_code: FIX_JAN.productCode },
        ],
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
      expect(mockCommitImport).toHaveBeenCalledWith(preview.valid_rows, []);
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

  it("UI-01c-D7: 選択した重複行だけを commit 対象と overwriteCodes に含める", async () => {
    const user = userEvent.setup();
    const duplicateRow = makeImportRow({ line_no: 3, product_code: "P-002", name: "布" });
    const preview = makePreview({
      duplicate_rows: [
        {
          line_no: 3,
          import_row: duplicateRow,
          existing_product_code: "P-002",
        },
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
      );
    });
  });

  it("J3 commit rejection shows the named row and keeps the preview", async () => {
    // 60 の D-118 の節: 確定の TX で行が拒まれたら Alert に BIZ の文をそのまま出し、
    // 「戻る」で preview と上書きの選択に戻る（kind validation は preview へ戻る今の分岐）
    const user = userEvent.setup();
    const duplicateRow = makeImportRow({ line_no: 3, product_code: "P-002", name: "布" });
    const preview = makePreview({
      duplicate_rows: [{ line_no: 3, import_row: duplicateRow, existing_product_code: "P-002" }],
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
  expect(
    screen.getByText(
      "CSVファイルから複数の商品をまとめて登録・更新するページです。ファイルを選ぶと新規登録候補・既存商品との重複・エラー・要採番を確認でき、重複行は初期状態でスキップされるので上書きする行だけ個別に選んで取り込みます。取り込みを実行すると、新規登録・上書き更新・スキップの件数が画面に表示されます。",
    ),
  ).toBeInTheDocument();
});
