import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { commands } from "@/lib/bindings";
import { d052InvalidationOracle, expectExactInvalidations } from "@/test/invalidation-oracle";
import { save } from "@tauri-apps/plugin-dialog";
import { writeFile } from "@tauri-apps/plugin-fs";
import { PLU_EXPORT_PENDING_STORAGE_KEY, PluExportPage } from "./PluExportPage";

vi.mock("@tanstack/react-router", () => ({
  Link: ({ to, children }: { to: string; children: ReactNode }) => <a href={to}>{children}</a>,
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({
  save: vi.fn(),
}));

vi.mock("@tauri-apps/plugin-fs", () => ({
  writeFile: vi.fn(),
}));

vi.mock("sonner", () => ({
  toast: { success: vi.fn(), error: vi.fn() },
}));

vi.mock("@/lib/bindings", () => ({
  commands: {
    listPluDirty: vi.fn(),
    preparePluExport: vi.fn(),
    confirmPluExportSaved: vi.fn(),
    getPluSlotSummary: vi.fn(),
  },
}));

const mockListPluDirty = vi.mocked(commands.listPluDirty);
const mockPreparePluExport = vi.mocked(commands.preparePluExport);
const mockConfirmPluExportSaved = vi.mocked(commands.confirmPluExportSaved);
const mockGetPluSlotSummary = vi.mocked(commands.getPluSlotSummary);
const mockSave = vi.mocked(save);
const mockWriteFile = vi.mocked(writeFile);
const mockScrollTo = vi.fn();

function installMemoryStorage() {
  const entries = new Map<string, string>();
  const storage: Storage = {
    get length() {
      return entries.size;
    },
    clear: () => {
      entries.clear();
    },
    getItem: (key: string) => entries.get(key) ?? null,
    key: (index: number) => Array.from(entries.keys())[index] ?? null,
    removeItem: (key: string) => {
      entries.delete(key);
    },
    setItem: (key: string, value: string) => {
      entries.set(key, value);
    },
  };
  Object.defineProperty(window, "localStorage", {
    value: storage,
    configurable: true,
  });
  Object.defineProperty(globalThis, "localStorage", {
    value: storage,
    configurable: true,
  });
}

function pendingExportJson(savedAt: string) {
  return JSON.stringify({
    version: 1,
    mode: "diff",
    savedAt,
    savedPath: "/home/kosei/PLU_20260701.txt",
    suggestedFilename: "PLU_20260701.txt",
    count: 1,
    encoding: "CP932",
    targetProductCodes: ["PLU-001"],
    preparedRows: [{ memory_no: 217, target_product_codes: ["PLU-001"], content_hash: "hash-217" }],
  });
}

function expectStatusRegionBeforeContent() {
  const statusRegion = screen.getByRole("region", { name: "PLU書出し状態" });
  const contentRegion = screen.getByRole("region", { name: "PLU書出し内容" });
  expect(statusRegion.compareDocumentPosition(contentRegion)).toBe(
    Node.DOCUMENT_POSITION_FOLLOWING,
  );
  return statusRegion;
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

function mockDefaultCommands() {
  mockListPluDirty.mockResolvedValue({
    status: "ok",
    data: [
      {
        product_code: "PLU-001",
        jan_code: "4900000000001",
        name: "赤い毛糸",
        department_id: 1,
        selling_price: 550,
        cost_price_centi: 300,
        stock_unit: "pcs",
        stock_quantity: 12,
        plu_dirty: true,
        plu_exported_at: null,
      },
    ],
  });
  mockPreparePluExport.mockResolvedValue({
    status: "ok",
    data: {
      bytes_base64: "QUJD",
      suggested_filename: "PLU_20260701.txt",
      content_type: "text/tab-separated-values",
      encoding: "CP932",
      count: 1,
      target_product_codes: ["PLU-001"],
      prepared_rows: [
        { memory_no: 217, target_product_codes: ["PLU-001"], content_hash: "hash-217" },
      ],
      excluded: [],
    },
  });
  mockConfirmPluExportSaved.mockResolvedValue({
    status: "ok",
    data: { updated_count: 1, confirmed_at: "2026-07-01T12:00:00", remaining_products: [] },
  });
  mockGetPluSlotSummary.mockResolvedValue({
    status: "ok",
    data: {
      snapshot_at: "2026-08-18T12:00:00",
      has_settlement_no: true,
      settlement_no: 130,
    },
  });
}

beforeEach(() => {
  installMemoryStorage();
  window.localStorage.clear();
  mockListPluDirty.mockReset();
  mockPreparePluExport.mockReset();
  mockConfirmPluExportSaved.mockReset();
  mockSave.mockReset();
  mockWriteFile.mockReset();
  mockScrollTo.mockReset();
  vi.stubGlobal("scrollTo", mockScrollTo);
  mockDefaultCommands();
});

afterEach(() => {
  window.localStorage.clear();
  vi.unstubAllGlobals();
});

describe("PluExportPage (UI-08 / REQ-402)", () => {
  it("REQ-402 shows JAN codes in the dirty product table", async () => {
    mockListPluDirty.mockResolvedValue({
      status: "ok",
      data: [
        {
          product_code: "PLU-001",
          jan_code: "4900000000001",
          name: "赤い毛糸",
          department_id: 1,
          selling_price: 550,
          cost_price_centi: 300,
          stock_unit: "pcs",
          stock_quantity: 12,
          plu_dirty: true,
          plu_exported_at: null,
        },
        {
          product_code: "NO-JAN-001",
          jan_code: null,
          name: "JANなし商品",
          department_id: 1,
          selling_price: 330,
          cost_price_centi: 180,
          stock_unit: "pcs",
          stock_quantity: 4,
          plu_dirty: true,
          plu_exported_at: null,
        },
      ],
    });

    renderWithClient(<PluExportPage />);

    expect(await screen.findByRole("columnheader", { name: "JANコード" })).toBeInTheDocument();
    expect(screen.getByText("4900000000001")).toBeInTheDocument();
    expect(screen.getByText("未登録")).toBeInTheDocument();
  });

  it("REQ-907 / UI-08-D11: 未反映の商品が 0 件のときだけ Diff を無効にし、解除待ちの説明を持たない", async () => {
    mockListPluDirty.mockResolvedValue({ status: "ok", data: [] });

    renderWithClient(<PluExportPage />);

    const diffButton = await screen.findByRole("button", { name: "差分を書き出す" });
    expect(diffButton).toBeDisabled();
    expect(screen.getByText("差分対象").nextElementSibling).toHaveTextContent("0 件");
    expect(screen.queryByText(/レジ登録解除待ちが/)).not.toBeInTheDocument();
    expect(await screen.findByText("PLU書出しが必要な商品はありません。")).toBeInTheDocument();
  });

  it("REQ-402 does not confirm when the save dialog is cancelled", async () => {
    const user = userEvent.setup();
    mockSave.mockResolvedValue(null);

    renderWithClient(<PluExportPage />);
    await user.click(await screen.findByRole("button", { name: "差分を書き出す" }));

    await waitFor(() => {
      expect(mockPreparePluExport).toHaveBeenCalledWith("diff");
      expect(mockSave).toHaveBeenCalled();
    });
    expect(mockWriteFile).not.toHaveBeenCalled();
    expect(mockConfirmPluExportSaved).not.toHaveBeenCalled();
    expect(await screen.findByText("保存はキャンセルされました")).toBeInTheDocument();
    expect(screen.getByText("未反映商品は残っています。")).toBeInTheDocument();
    expectStatusRegionBeforeContent();
    expect(mockScrollTo).toHaveBeenCalledWith({ top: 0, left: 0, behavior: "smooth" });
  });

  it("REQ-402 preserves target products when file save fails", async () => {
    const user = userEvent.setup();
    mockSave.mockResolvedValue("/home/kosei/PLU_20260701.txt");
    mockWriteFile.mockRejectedValue(new Error("write failed"));

    renderWithClient(<PluExportPage />);
    await user.click(await screen.findByRole("button", { name: "差分を書き出す" }));

    expect(await screen.findByText("PLUファイルを保存できませんでした")).toBeInTheDocument();
    expect(screen.getByText("PCツールへ進む前に、もう一度保存してください。")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "もう一度保存する" })).toBeEnabled();
    expect(mockConfirmPluExportSaved).not.toHaveBeenCalled();
    expectStatusRegionBeforeContent();
    expect(mockScrollTo).toHaveBeenCalledWith({ top: 0, left: 0, behavior: "smooth" });
  });

  it("REQ-402 shows JAN correction guidance when all prepared targets are excluded", async () => {
    const user = userEvent.setup();
    mockPreparePluExport.mockResolvedValue({
      status: "error",
      error: {
        kind: "validation",
        message:
          "PLUファイルに書き出せる商品がありません。商品マスタで13桁JANを確認してください。対象: JAN-NONE（JAN未登録）、JAN-SHORT（JANが13桁ではありません）",
        field: null,
        error_id: null,
        stocktake_recovery: null,
      },
    });

    renderWithClient(<PluExportPage />);
    await user.click(await screen.findByRole("button", { name: "差分を書き出す" }));

    expect(await screen.findByText("PLU書出しを準備できませんでした")).toBeInTheDocument();
    expect(screen.getByText(/PLUファイルに書き出せる商品がありません/)).toBeInTheDocument();
    expect(screen.getByText(/商品マスタで13桁JANを確認してください/)).toBeInTheDocument();
    expect(screen.getByText(/JAN-NONE/)).toBeInTheDocument();
    expect(screen.getByText(/JAN未登録/)).toBeInTheDocument();
    expect(screen.getByText(/JAN-SHORT/)).toBeInTheDocument();
    expect(screen.getByText(/JANが13桁ではありません/)).toBeInTheDocument();
    expect(mockSave).not.toHaveBeenCalled();
    expect(mockWriteFile).not.toHaveBeenCalled();
    expect(mockConfirmPluExportSaved).not.toHaveBeenCalled();
    expectStatusRegionBeforeContent();
  });

  it("REQ-907 / 67 §67.11: 空き枠の不足だけで書き出せないときは、JAN の確認を案内しない", async () => {
    // 案内は BIZ-04 の文が除外の理由に結んで持つ（33 §16.4）。画面は固定の JAN の案内を足さない
    const user = userEvent.setup();
    mockPreparePluExport.mockResolvedValue({
      status: "error",
      error: {
        kind: "validation",
        message:
          "PLUファイルに書き出せる商品がありません。対象: NO-SLOT-B（レジの空きスロットがありません）",
        field: null,
        error_id: null,
        stocktake_recovery: null,
      },
    });

    renderWithClient(<PluExportPage />);
    await user.click(await screen.findByRole("button", { name: "差分を書き出す" }));

    expect(await screen.findByText("PLU書出しを準備できませんでした")).toBeInTheDocument();
    expect(screen.getByText(/NO-SLOT-B（レジの空きスロットがありません）/)).toBeInTheDocument();
    expect(screen.queryByText(/JANコードを確認/)).not.toBeInTheDocument();
  });

  it("REQ-907 / 67 §67.11: prepare が未照合で拒まれたら summary を読み直し、未照合の知らせだけを出す（汎用の失敗欄と再試行を出さない）", async () => {
    // 画面の summary が古い（照合日時あり）まま拒まれた形。拒否の文が指す「画面の案内」をその場に出す。
    // 照合の前は再試行しても通らず、内部の理由名（register_snapshot_required）は店主に見せない
    const user = userEvent.setup();
    mockPreparePluExport.mockResolvedValue({
      status: "error",
      error: {
        kind: "validation",
        message:
          "register_snapshot_required: レジの登録状況の照合が済んでいないので書き出せません。PLU 書出しの画面の案内に従ってください",
        field: null,
        error_id: null,
        stocktake_recovery: null,
      },
    });

    renderWithClient(<PluExportPage />);
    expect(await screen.findByText(/^レジの登録状況: /)).toBeInTheDocument();
    mockGetPluSlotSummary.mockResolvedValue({
      status: "ok",
      data: { snapshot_at: null, has_settlement_no: true, settlement_no: null },
    });
    await user.click(screen.getByRole("button", { name: "差分を書き出す" }));

    expect(
      await screen.findByText(
        "バックアップから戻した（またはアプリを新しい版にした）ので、今は書き出せません",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "売上データ取込みでレジの SD を読んでください。読んでも書き出せないときは、次の締め（精算）の後にもう一度読んでください。",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "売上データ取込みへ" })).toHaveAttribute(
      "href",
      "/csv-import",
    );
    expect(screen.queryByText(/^レジの登録状況: /)).not.toBeInTheDocument();
    expect(screen.queryByText("PLU書出しを準備できませんでした")).not.toBeInTheDocument();
    expect(screen.queryByText(/register_snapshot_required/)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "もう一度準備する" })).not.toBeInTheDocument();
    expect(mockSave).not.toHaveBeenCalled();
  });

  it("REQ-402 confirms only after operator marks saved PLU file exported", async () => {
    const user = userEvent.setup();
    mockSave.mockResolvedValue("/home/kosei/PLU_20260701.txt");
    mockWriteFile.mockResolvedValue(undefined);

    renderWithClient(<PluExportPage />);
    await user.click(await screen.findByRole("button", { name: "差分を書き出す" }));

    expect(await screen.findByText("PLUファイルを保存しました")).toBeInTheDocument();
    expect(mockSave).toHaveBeenCalledWith({
      defaultPath: "PLU_20260701.txt",
      filters: [{ name: "PLUテキスト", extensions: ["txt"] }],
    });
    expect(mockConfirmPluExportSaved).not.toHaveBeenCalled();
    expect(mockScrollTo).toHaveBeenCalledWith({ top: 0, left: 0, behavior: "smooth" });
    const statusRegion = expectStatusRegionBeforeContent();
    expect(
      within(statusRegion).getByRole("button", { name: "この書出しを未反映から外す" }),
    ).toBeEnabled();
    expect(screen.getByRole("button", { name: "差分を書き出す" })).toHaveAttribute(
      "data-variant",
      "outline",
    );
    expect(
      screen.getAllByText(
        "アプリで確認できるのはPLUファイル保存までです。PCツールへの取込み、SDカード書出し、レジ読込みは手動で確認してください。",
      ).length,
    ).toBeGreaterThanOrEqual(1);

    await user.click(screen.getByRole("button", { name: "この書出しを未反映から外す" }));

    await waitFor(() => {
      expect(mockConfirmPluExportSaved).toHaveBeenCalledWith(
        ["PLU-001"],
        [{ memory_no: 217, target_product_codes: ["PLU-001"], content_hash: "hash-217" }],
      );
    });
    expect(await screen.findByText("未反映から外しました")).toBeInTheDocument();
    expect(mockScrollTo).toHaveBeenCalledWith({ top: 0, left: 0, behavior: "smooth" });
  });

  it("REQ-402 keeps a saved pending export recovery state without PLU file bytes", async () => {
    // 67 処理ステップ 8: 保存形の savedAt は ISO の UTC のまま（表示だけをローカル書式にする）。
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-07-01T12:00:00.000Z"));
    try {
      const user = userEvent.setup();
      mockSave.mockResolvedValue("/home/kosei/PLU_20260701.txt");
      mockWriteFile.mockResolvedValue(undefined);

      renderWithClient(<PluExportPage />);
      await user.click(await screen.findByRole("button", { name: "差分を書き出す" }));

      await screen.findByText("PLUファイルを保存しました");
      const rawPending = window.localStorage.getItem(PLU_EXPORT_PENDING_STORAGE_KEY);
      expect(rawPending).toBeTruthy();
      expect(rawPending).not.toContain("QUJD");
      expect(rawPending).not.toContain("bytes_base64");
      expect(JSON.parse(rawPending ?? "{}")).toMatchObject({
        version: 1,
        mode: "diff",
        savedPath: "/home/kosei/PLU_20260701.txt",
        suggestedFilename: "PLU_20260701.txt",
        count: 1,
        encoding: "CP932",
        targetProductCodes: ["PLU-001"],
        preparedRows: [
          { memory_no: 217, target_product_codes: ["PLU-001"], content_hash: "hash-217" },
        ],
        savedAt: "2026-07-01T12:00:00.000Z",
      });
    } finally {
      vi.useRealTimers();
    }
  });

  it("REQ-402 shows the last snapshot time as YYYY-MM-DD HH:mm:ss without time zone conversion", async () => {
    // 67 処理ステップ 3: snapshot_at は DB の時差なしの文字列で、Date に通さず T を半角スペースにする。
    // TZ を UTC 以外に固定し、UTC として解釈して直す誤りを runner の TZ に依らず捕まえる（pool は forks が前提）。
    const originalTz = process.env.TZ;
    process.env.TZ = "Asia/Tokyo";
    try {
      mockGetPluSlotSummary.mockResolvedValue({
        status: "ok",
        data: {
          snapshot_at: "2026-08-20T17:34:05",
          has_settlement_no: true,
          // 照合日時はあるが key を整数として読めない DB（DR-3）: 精算回数の無い今の文
          settlement_no: null,
        },
      });

      renderWithClient(<PluExportPage />);

      expect(
        await screen.findByText(
          "レジの登録状況: 2026-08-20 17:34:05（売上データ取込みで SD を読んだとき）",
        ),
      ).toBeInTheDocument();
    } finally {
      if (originalTz === undefined) delete process.env.TZ;
      else process.env.TZ = originalTz;
    }
  });

  it("REQ-402 shows the saved time of a restored pending export in local YYYY-MM-DD HH:mm:ss", async () => {
    // 67 処理ステップ 8: savedAt（UTC）をローカル時刻へ直す。日付の境界を跨ぐ値で時差変換漏れを捕まえる。
    // 実行中の process.env.TZ の変更が Date に効くのは vitest の pool が forks（既定）であることに依る。
    const originalTz = process.env.TZ;
    process.env.TZ = "Asia/Tokyo";
    try {
      window.localStorage.setItem(
        PLU_EXPORT_PENDING_STORAGE_KEY,
        pendingExportJson("2026-12-31T15:05:09.000Z"),
      );

      renderWithClient(<PluExportPage />);

      expect(await screen.findByText("保存日時: 2027-01-01 00:05:09")).toBeInTheDocument();
    } finally {
      if (originalTz === undefined) delete process.env.TZ;
      else process.env.TZ = originalTz;
    }
  });

  it("REQ-402 shows an unparsable saved time of a restored pending export as is", async () => {
    window.localStorage.setItem(PLU_EXPORT_PENDING_STORAGE_KEY, pendingExportJson("保存時刻不明"));

    renderWithClient(<PluExportPage />);

    expect(await screen.findByText("保存日時: 保存時刻不明")).toBeInTheDocument();
  });

  it("REQ-402 restores saved pending export after returning to the page", async () => {
    const user = userEvent.setup();
    window.localStorage.setItem(
      PLU_EXPORT_PENDING_STORAGE_KEY,
      JSON.stringify({
        version: 1,
        mode: "diff",
        savedAt: "2026-07-01T12:00:00.000Z",
        savedPath: "/home/kosei/PLU_20260701.txt",
        suggestedFilename: "PLU_20260701.txt",
        count: 1,
        encoding: "CP932",
        targetProductCodes: ["PLU-001"],
        preparedRows: [
          { memory_no: 217, target_product_codes: ["PLU-001"], content_hash: "hash-217" },
        ],
      }),
    );

    renderWithClient(<PluExportPage />);

    expect(await screen.findByText("保存済みで未確認のPLU書出しがあります")).toBeInTheDocument();
    // SC20 / DSR-08: 既存文言・roleを保ってwarning variantへ移行する。
    expect(
      screen.getByText("保存済みで未確認のPLU書出しがあります").closest('[data-slot="alert"]'),
    ).toHaveAttribute("data-variant", "warning");
    expect(
      screen.getByText("保存済みで未確認のPLU書出しがあります").closest('[data-slot="alert"]'),
    ).toHaveAttribute("role", "alert");
    const statusRegion = expectStatusRegionBeforeContent();
    expect(
      within(statusRegion).getByText("保存先: /home/kosei/PLU_20260701.txt"),
    ).toBeInTheDocument();
    expect(within(statusRegion).getByText("件数: 1 件")).toBeInTheDocument();
    expect(within(statusRegion).getByText("文字コード: CP932")).toBeInTheDocument();
    await user.click(
      within(statusRegion).getByRole("button", { name: "この書出しを未反映から外す" }),
    );

    await waitFor(() => {
      expect(mockConfirmPluExportSaved).toHaveBeenCalledWith(
        ["PLU-001"],
        [{ memory_no: 217, target_product_codes: ["PLU-001"], content_hash: "hash-217" }],
      );
    });
    expect(window.localStorage.getItem(PLU_EXPORT_PENDING_STORAGE_KEY)).toBeNull();
  });

  it("REQ-402 lets the operator discard a restored pending export and re-export", async () => {
    const user = userEvent.setup();
    window.localStorage.setItem(
      PLU_EXPORT_PENDING_STORAGE_KEY,
      JSON.stringify({
        version: 1,
        mode: "diff",
        savedAt: "2026-07-01T12:00:00.000Z",
        savedPath: "/home/kosei/PLU_20260701.txt",
        suggestedFilename: "PLU_20260701.txt",
        count: 1,
        encoding: "CP932",
        targetProductCodes: ["PLU-001"],
        preparedRows: [
          { memory_no: 217, target_product_codes: ["PLU-001"], content_hash: "hash-217" },
        ],
      }),
    );

    renderWithClient(<PluExportPage />);
    const statusRegion = await screen.findByRole("region", { name: "PLU書出し状態" });

    await user.click(within(statusRegion).getByRole("button", { name: "破棄して再書出し" }));

    expect(window.localStorage.getItem(PLU_EXPORT_PENDING_STORAGE_KEY)).toBeNull();
    expect(mockConfirmPluExportSaved).not.toHaveBeenCalled();
    expect(screen.queryByText("保存済みで未確認のPLU書出しがあります")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "差分を書き出す" })).toHaveAttribute(
      "data-variant",
      "default",
    );
  });

  it("REQ-402 clears an invalid saved pending export recovery state", () => {
    window.localStorage.setItem(PLU_EXPORT_PENDING_STORAGE_KEY, "{invalid");

    renderWithClient(<PluExportPage />);

    expect(screen.queryByText("保存済みで未確認のPLU書出しがあります")).not.toBeInTheDocument();
    expect(window.localStorage.getItem(PLU_EXPORT_PENDING_STORAGE_KEY)).toBeNull();
  });

  it("REQ-402 rejects saved pending export recovery state with non-allowed fields", () => {
    window.localStorage.setItem(
      PLU_EXPORT_PENDING_STORAGE_KEY,
      JSON.stringify({
        version: 1,
        mode: "diff",
        savedAt: "2026-07-01T12:00:00.000Z",
        savedPath: "/home/kosei/PLU_20260701.txt",
        suggestedFilename: "PLU_20260701.txt",
        count: 1,
        encoding: "CP932",
        targetProductCodes: ["PLU-001"],
        preparedRows: [
          { memory_no: 217, target_product_codes: ["PLU-001"], content_hash: "hash-217" },
        ],
        bytes_base64: "QUJD",
        productName: "赤い毛糸",
        sellingPrice: 550,
      }),
    );

    renderWithClient(<PluExportPage />);

    expect(screen.queryByText("保存済みで未確認のPLU書出しがあります")).not.toBeInTheDocument();
    expect(window.localStorage.getItem(PLU_EXPORT_PENDING_STORAGE_KEY)).toBeNull();
  });

  it.each([
    ["overLimitWarning を持つ形", { overLimitWarning: false }, {}],
    ["row_kind を持つ行", {}, { row_kind: "product" }],
    ["照合の値を持たない行", {}, { content_hash: undefined }],
  ])(
    "REQ-907 / §67.8.1: D-117 の前の復帰状態（%s）は schema 不一致として捨てる",
    (_label, extraState, extraRow) => {
      window.localStorage.setItem(
        PLU_EXPORT_PENDING_STORAGE_KEY,
        JSON.stringify({
          ...(JSON.parse(pendingExportJson("2026-07-01T12:00:00.000Z")) as object),
          preparedRows: [
            {
              memory_no: 217,
              target_product_codes: ["PLU-001"],
              content_hash: "hash-217",
              ...extraRow,
            },
          ],
          ...extraState,
        }),
      );

      renderWithClient(<PluExportPage />);

      expect(screen.queryByText("保存済みで未確認のPLU書出しがあります")).not.toBeInTheDocument();
      expect(window.localStorage.getItem(PLU_EXPORT_PENDING_STORAGE_KEY)).toBeNull();
    },
  );

  it("REQ-907 / 33 §16.5（D-160 (5)）: 復帰状態からの confirm で未反映のまま残った商品を、その場で名指しして知らせる", async () => {
    const user = userEvent.setup();
    window.localStorage.setItem(
      PLU_EXPORT_PENDING_STORAGE_KEY,
      pendingExportJson("2026-07-01T12:00:00.000Z"),
    );
    mockConfirmPluExportSaved.mockResolvedValue({
      status: "ok",
      data: {
        updated_count: 0,
        confirmed_at: "2026-07-01T12:00:00",
        remaining_products: [
          { product_code: "PLU-001", name: "赤い毛糸（改）", reason: "content_changed" },
        ],
      },
    });

    renderWithClient(<PluExportPage />);
    await user.click(await screen.findByRole("button", { name: "この書出しを未反映から外す" }));

    // 復帰状態は照合の値を運ぶ（今の商品との照合は BIZ-04）
    await waitFor(() => {
      expect(mockConfirmPluExportSaved).toHaveBeenCalledWith(
        ["PLU-001"],
        [{ memory_no: 217, target_product_codes: ["PLU-001"], content_hash: "hash-217" }],
      );
    });
    const title = await screen.findByText("未反映のまま残した商品があります");
    const alert = title.closest('[data-slot="alert"]');
    expect(alert).toHaveAttribute("data-variant", "warning");
    const statusRegion = expectStatusRegionBeforeContent();
    expect(within(statusRegion).getByText("赤い毛糸（改）（PLU-001）")).toBeInTheDocument();
    expect(
      within(statusRegion).getByText(
        "保存の後に商品の内容（名称・売価・税率・部門）が変わったため、次の商品は未反映から外していません。差分をもう一度書き出して、レジスターツールで取り込んでください。前に保存したファイルは取り込まないでください。",
      ),
    ).toBeInTheDocument();
    // TD-951: 中身が変わった商品に、代表の交代の文を出さない
    expect(within(statusRegion).queryByText(/代表の商品が代わったため/)).not.toBeInTheDocument();
    // 1 件も外れていないので、外した知らせは出さない
    expect(screen.queryByText("未反映から外しました")).not.toBeInTheDocument();
    expect(window.localStorage.getItem(PLU_EXPORT_PENDING_STORAGE_KEY)).toBeNull();
  });

  it("REQ-907 / 33 §16.5・67 §67.9（owner の決定 TD-951）: 代表の商品が代わって残した商品は、その理由で知らせる", async () => {
    const user = userEvent.setup();
    mockSave.mockResolvedValue("/home/kosei/PLU_20260701.txt");
    mockWriteFile.mockResolvedValue(undefined);
    mockConfirmPluExportSaved.mockResolvedValue({
      status: "ok",
      data: {
        updated_count: 0,
        confirmed_at: "2026-07-01T12:00:00",
        remaining_products: [
          { product_code: "PLU-002", name: "青い毛糸", reason: "representative_changed" },
        ],
      },
    });

    renderWithClient(<PluExportPage />);
    await user.click(await screen.findByRole("button", { name: "差分を書き出す" }));
    await user.click(await screen.findByRole("button", { name: "この書出しを未反映から外す" }));

    await screen.findByText("未反映のまま残した商品があります");
    const statusRegion = expectStatusRegionBeforeContent();
    expect(
      within(statusRegion).getByText(
        "保存の後に、同じJANの代表の商品が代わったため、次の商品は未反映から外していません。差分をもう一度書き出して、レジスターツールで取り込んでください。前に保存したファイルは取り込まないでください。",
      ),
    ).toBeInTheDocument();
    expect(within(statusRegion).getByText("青い毛糸（PLU-002）")).toBeInTheDocument();
    // 商品の中身は変わっていないので、中身が変わった文は出さない
    expect(
      within(statusRegion).queryByText(/商品の内容（名称・売価・税率・部門）が変わったため/),
    ).not.toBeInTheDocument();
  });

  it("REQ-907 / 33 §16.5: 行が変わっていない商品が外れ、残った商品だけを知らせる", async () => {
    const user = userEvent.setup();
    mockSave.mockResolvedValue("/home/kosei/PLU_20260701.txt");
    mockWriteFile.mockResolvedValue(undefined);
    mockConfirmPluExportSaved.mockResolvedValue({
      status: "ok",
      data: {
        updated_count: 1,
        confirmed_at: "2026-07-01T12:00:00",
        remaining_products: [
          { product_code: "PLU-002", name: "青い毛糸", reason: "content_changed" },
        ],
      },
    });

    renderWithClient(<PluExportPage />);
    await user.click(await screen.findByRole("button", { name: "差分を書き出す" }));
    await user.click(await screen.findByRole("button", { name: "この書出しを未反映から外す" }));

    expect(await screen.findByText("未反映から外しました")).toBeInTheDocument();
    expect(screen.getByText("未反映のまま残した商品があります")).toBeInTheDocument();
    expect(screen.getByText("青い毛糸（PLU-002）")).toBeInTheDocument();
  });

  it("REQ-402 shows confirm failure as a destructive top status with retry", async () => {
    const user = userEvent.setup();
    mockSave.mockResolvedValue("/home/kosei/PLU_20260701.txt");
    mockWriteFile.mockResolvedValue(undefined);
    mockConfirmPluExportSaved.mockRejectedValue(new Error("confirm failed"));

    renderWithClient(<PluExportPage />);
    await user.click(await screen.findByRole("button", { name: "差分を書き出す" }));
    await user.click(await screen.findByRole("button", { name: "この書出しを未反映から外す" }));

    expect(await screen.findByText("未反映から外せませんでした")).toBeInTheDocument();
    const statusRegion = expectStatusRegionBeforeContent();
    expect(
      within(statusRegion).getByText("confirm failed。詳細は診断ログに記録されています。"),
    ).toBeInTheDocument();
    expect(
      within(statusRegion).getByRole("button", { name: "もう一度未反映から外す" }),
    ).toBeEnabled();
    expect(within(statusRegion).queryByText("PLUファイルを保存しました")).not.toBeInTheDocument();
    expect(mockScrollTo).toHaveBeenCalledWith({ top: 0, left: 0, behavior: "smooth" });
  });

  it("REQ-907 D-052-C18 invalidates the slot summary after prepare succeeds", async () => {
    const user = userEvent.setup();
    mockSave.mockResolvedValue(null);

    const { queryClient } = renderWithClient(<PluExportPage />);
    const invalidateSpy = vi.spyOn(queryClient, "invalidateQueries");

    await user.click(await screen.findByRole("button", { name: "差分を書き出す" }));

    await waitFor(() => {
      expectExactInvalidations(invalidateSpy.mock.calls, d052InvalidationOracle.pluExportPrepare());
    });
  });

  it("REQ-402 D-052-C14 invalidates the exact seven-key oracle after confirmation", async () => {
    const user = userEvent.setup();
    mockSave.mockResolvedValue("/home/kosei/PLU_20260701.txt");
    mockWriteFile.mockResolvedValue(undefined);

    const { queryClient } = renderWithClient(<PluExportPage />);
    const invalidateSpy = vi.spyOn(queryClient, "invalidateQueries");

    await user.click(await screen.findByRole("button", { name: "差分を書き出す" }));
    await screen.findByText("PLUファイルを保存しました");
    invalidateSpy.mockClear();
    await user.click(await screen.findByRole("button", { name: "この書出しを未反映から外す" }));

    await waitFor(() => {
      expectExactInvalidations(invalidateSpy.mock.calls, d052InvalidationOracle.pluExportConfirm());
    });
  });

  it("REQ-907 shows Diff / Full import guidance and retires the Full-only warning", async () => {
    const user = userEvent.setup();

    renderWithClient(<PluExportPage />);
    await user.click(await screen.findByRole("button", { name: "全件" }));
    // SC20 / DSR-08: 既存文言・roleを保ってwarning variantへ移行する。
    expect(
      screen.getByText("Diff / Full ともレジへ投入できます").closest('[data-slot="alert"]'),
    ).toHaveAttribute("data-variant", "warning");
    expect(
      screen.getByText("Diff / Full ともレジへ投入できます").closest('[data-slot="alert"]'),
    ).toHaveAttribute("role", "alert");
    expect(screen.getByText("Diff / Full ともレジへ投入できます")).toBeInTheDocument();
    // 67 §67.9 の import note はこの 1 文だけ（メモリNo. の永続化の前の file の注意は正本に無い）
    expect(screen.queryByText(/メモリNo\.を永続化する前/)).not.toBeInTheDocument();
    expect(
      screen.queryByText(new RegExp(["全件書出し", "のファイルだけ"].join(""))),
    ).not.toBeInTheDocument();
  });

  it("REQ-402 shows products excluded from PLU export with Japanese reasons", async () => {
    const user = userEvent.setup();
    mockPreparePluExport.mockResolvedValue({
      status: "ok",
      data: {
        bytes_base64: "QUJD",
        suggested_filename: "PLU_20260701.txt",
        content_type: "text/tab-separated-values",
        encoding: "CP932",
        count: 1,
        target_product_codes: ["PLU-001"],
        prepared_rows: [
          { memory_no: 217, target_product_codes: ["PLU-001"], content_hash: "hash-217" },
        ],
        excluded: [
          {
            product_code: "NO-JAN-001",
            jan_code: null,
            name: "JANなし商品",
            memory_no: null,
            reason: "missing_jan",
          },
          {
            product_code: "BAD-CD-001",
            jan_code: "4901234567890",
            name: "検査桁不正",
            memory_no: null,
            reason: "invalid_check_digit",
          },
        ],
      },
    });

    renderWithClient(<PluExportPage />);
    await user.click(await screen.findByRole("button", { name: "差分を書き出す" }));

    expect(
      await screen.findByRole("heading", { name: "書出しに含めなかった商品（要修正）" }),
    ).toBeInTheDocument();
    expect(screen.getByText("NO-JAN-001")).toBeInTheDocument();
    expect(screen.getByText("JAN未登録")).toBeInTheDocument();
    expect(screen.getByText("BAD-CD-001")).toBeInTheDocument();
    expect(screen.getByText("JANのチェックディジットが不正です")).toBeInTheDocument();
  });

  it("REQ-402 falls back for unknown excluded reason", async () => {
    const user = userEvent.setup();
    mockPreparePluExport.mockResolvedValue({
      status: "ok",
      data: {
        bytes_base64: "QUJD",
        suggested_filename: "PLU_20260701.txt",
        content_type: "text/tab-separated-values",
        encoding: "CP932",
        count: 1,
        target_product_codes: ["PLU-001"],
        prepared_rows: [
          { memory_no: 217, target_product_codes: ["PLU-001"], content_hash: "hash-217" },
        ],
        excluded: [
          {
            product_code: "UNKNOWN-001",
            jan_code: "4901234567894",
            name: "未知理由",
            memory_no: null,
            reason: "future_reason",
          },
        ],
      },
    });

    renderWithClient(<PluExportPage />);
    await user.click(await screen.findByRole("button", { name: "差分を書き出す" }));

    expect(await screen.findByText("UNKNOWN-001")).toBeInTheDocument();
    expect(screen.getByText("要修正（詳細不明）")).toBeInTheDocument();
  });

  it("REQ-402 places the excluded list above the export content section", async () => {
    // UI-08-D10: 要修正一覧は注意情報としてページ上部圏（コンテンツ 2 カラムより前）に集約する
    const user = userEvent.setup();
    mockPreparePluExport.mockResolvedValue({
      status: "ok",
      data: {
        bytes_base64: "QUJD",
        suggested_filename: "PLU_20260701.txt",
        content_type: "text/tab-separated-values",
        encoding: "CP932",
        count: 1,
        target_product_codes: ["PLU-001"],
        prepared_rows: [
          { memory_no: 217, target_product_codes: ["PLU-001"], content_hash: "hash-217" },
        ],
        excluded: [
          {
            product_code: "NO-JAN-001",
            jan_code: null,
            name: "JANなし商品",
            memory_no: null,
            reason: "missing_jan",
          },
        ],
      },
    });

    renderWithClient(<PluExportPage />);
    await user.click(await screen.findByRole("button", { name: "差分を書き出す" }));

    const excludedRegion = await screen.findByRole("region", {
      name: "書出しに含めなかった商品",
    });
    const contentRegion = screen.getByRole("region", { name: "PLU書出し内容" });
    expect(excludedRegion.compareDocumentPosition(contentRegion)).toBe(
      Node.DOCUMENT_POSITION_FOLLOWING,
    );
    expect(
      screen.getByText(/これらの商品は今回のPLUファイルに含めていません。/),
    ).toBeInTheDocument();
    // UI-08-D10 L3 P3: 修正対象は JAN だけでなく売価・税率も含む（除外理由と文言を一致させ、後半を強調表示）
    expect(
      screen.getByText("JANコード・売価・税率に不備がある商品は、商品マスタで修正してください。"),
    ).toBeInTheDocument();
  });

  it("REQ-907 / 67 §67.9: 空き枠の不足で含めなかった商品には、商品マスタの修正を案内しない（理由は商品ごとの行に出す）", async () => {
    const user = userEvent.setup();
    mockPreparePluExport.mockResolvedValue({
      status: "ok",
      data: {
        bytes_base64: "QUJD",
        suggested_filename: "PLU_20260701.txt",
        content_type: "text/tab-separated-values",
        encoding: "CP932",
        count: 1,
        target_product_codes: ["PLU-001"],
        prepared_rows: [
          { memory_no: 217, target_product_codes: ["PLU-001"], content_hash: "hash-217" },
        ],
        excluded: [
          {
            product_code: "NO-SLOT-B",
            jan_code: "4901234567894",
            name: "空き枠なし",
            memory_no: null,
            reason: "no_free_slot",
          },
        ],
      },
    });

    renderWithClient(<PluExportPage />);
    await user.click(await screen.findByRole("button", { name: "差分を書き出す" }));

    expect(await screen.findByText("NO-SLOT-B")).toBeInTheDocument();
    expect(screen.getByText("レジの空きスロットがありません")).toBeInTheDocument();
    expect(
      screen.getByText(/これらの商品は今回のPLUファイルに含めていません。/),
    ).toBeInTheDocument();
    expect(screen.queryByText(/商品マスタで修正してください/)).not.toBeInTheDocument();
  });

  it("REQ-907 / 67 §67.9: JAN の不備と空き枠の不足が混ざる一覧では、不備がある商品だけに修正を案内する", async () => {
    // 修正の案内は「不備がある商品は」と対象を言う（空き枠の不足の商品まで直せば含まれる、と読ませない）
    const user = userEvent.setup();
    mockPreparePluExport.mockResolvedValue({
      status: "ok",
      data: {
        bytes_base64: "QUJD",
        suggested_filename: "PLU_20260701.txt",
        content_type: "text/tab-separated-values",
        encoding: "CP932",
        count: 1,
        target_product_codes: ["PLU-001"],
        prepared_rows: [
          { memory_no: 217, target_product_codes: ["PLU-001"], content_hash: "hash-217" },
        ],
        excluded: [
          {
            product_code: "NO-JAN-001",
            jan_code: null,
            name: "JANなし商品",
            memory_no: null,
            reason: "missing_jan",
          },
          {
            product_code: "NO-SLOT-B",
            jan_code: "4901234567894",
            name: "空き枠なし",
            memory_no: null,
            reason: "no_free_slot",
          },
        ],
      },
    });

    renderWithClient(<PluExportPage />);
    await user.click(await screen.findByRole("button", { name: "差分を書き出す" }));

    expect(await screen.findByText("NO-SLOT-B")).toBeInTheDocument();
    expect(screen.getByText("JAN未登録")).toBeInTheDocument();
    expect(screen.getByText("レジの空きスロットがありません")).toBeInTheDocument();
    expect(
      screen.getByText("JANコード・売価・税率に不備がある商品は、商品マスタで修正してください。"),
    ).toBeInTheDocument();
    expect(screen.queryByText(/次回の書出しから含まれます/)).not.toBeInTheDocument();
  });

  it("REQ-402 shows the CV17 recovery note as a separate warning alert after save", async () => {
    // UI-08-D10: 事故防止の回復手順は成功 Alert に埋めず、warning トーンの独立 Alert で強調する
    const user = userEvent.setup();
    mockSave.mockResolvedValue("/home/kosei/PLU_20260701.txt");
    mockWriteFile.mockResolvedValue(undefined);

    renderWithClient(<PluExportPage />);
    await user.click(await screen.findByRole("button", { name: "差分を書き出す" }));

    await screen.findByText("PLUファイルを保存しました");
    expect(screen.getByText("PCツールに取り込めなかった場合の回復手順")).toBeInTheDocument();
    // SC20 / DSR-08: 既存文言・roleを保ってwarning variantへ移行する。
    expect(
      screen.getByText("PCツールに取り込めなかった場合の回復手順").closest('[data-slot="alert"]'),
    ).toHaveAttribute("data-variant", "warning");
    expect(
      screen.getByText("PCツールに取り込めなかった場合の回復手順").closest('[data-slot="alert"]'),
    ).toHaveAttribute("role", "alert");
    expect(
      screen.getByText(
        "PCツールに取り込めなかった場合は、差分または全件を書き出し直してください。前に保存したファイルは取り込まないでください（保存の後にレジの登録状況が変わっていると、レジの登録を上書きします）。",
      ),
    ).toBeInTheDocument();
  });

  it("REQ-402 shows the CV17 recovery note in the restored pending export alert", async () => {
    // UI-08-D10: PCツール取込み失敗に気づくのは復帰画面のことが多いため、pending recovery にも回復手順を出す
    window.localStorage.setItem(
      PLU_EXPORT_PENDING_STORAGE_KEY,
      JSON.stringify({
        version: 1,
        mode: "diff",
        savedAt: "2026-07-01T12:00:00.000Z",
        savedPath: "/home/kosei/PLU_20260701.txt",
        suggestedFilename: "PLU_20260701.txt",
        count: 1,
        encoding: "CP932",
        targetProductCodes: ["PLU-001"],
        preparedRows: [
          { memory_no: 217, target_product_codes: ["PLU-001"], content_hash: "hash-217" },
        ],
      }),
    );

    renderWithClient(<PluExportPage />);

    expect(await screen.findByText("保存済みで未確認のPLU書出しがあります")).toBeInTheDocument();
    const statusRegion = screen.getByRole("region", { name: "PLU書出し状態" });
    expect(
      within(statusRegion).getByText(
        "PCツールに取り込めなかった場合は、差分または全件を書き出し直してください。前に保存したファイルは取り込まないでください（保存の後にレジの登録状況が変わっていると、レジの登録を上書きします）。",
      ),
    ).toBeInTheDocument();
  });

  it("REQ-907 / UI-08-D11: 一度も照合していないときは warning と売上データ取込みへの導線を出し、書出しへ進めない", async () => {
    mockGetPluSlotSummary.mockResolvedValue({
      status: "ok",
      data: { snapshot_at: null, has_settlement_no: false, settlement_no: null },
    });

    renderWithClient(<PluExportPage />);

    const title = await screen.findByText("レジの登録状況がまだ読まれていません");
    const alert = title.closest('[data-slot="alert"]');
    expect(alert).toHaveAttribute("data-variant", "warning");
    expect(alert).toHaveAttribute("role", "alert");
    expect(
      screen.getByText("売上データ取込みでレジの SD を一度読んでください。"),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "売上データ取込みへ" })).toHaveAttribute(
      "href",
      "/csv-import",
    );
    expect(screen.getByRole("button", { name: "差分を書き出す" })).toBeDisabled();
    await userEvent.setup().click(screen.getByRole("button", { name: "全件" }));
    expect(screen.getByRole("button", { name: "全件を書き出す" })).toBeDisabled();
    expect(mockPreparePluExport).not.toHaveBeenCalled();
    expect(screen.queryByText(/^レジの登録状況: /)).not.toBeInTheDocument();
    expect(screen.queryByText(/バックアップから戻した/)).not.toBeInTheDocument();
    // 未照合の知らせは精算回数を出さない（D-183）
    expect(screen.queryByText(/精算 \d/)).not.toBeInTheDocument();
  });

  it("REQ-907 / UI-08-D11: バックアップから戻した後（照合日時が無く、精算回数の記録がある）は、止まった理由と直し方を出し、書出しへ進めない", async () => {
    // 67 §67.9 の snapshot required after restore（owner の決定 TD-954・TD-976）: 今の SD を読めば直る場面があるので、
    // まず読むことを案内し、だめなとき（同じ精算の SD は照合しない）の次の締めを添える
    mockGetPluSlotSummary.mockResolvedValue({
      status: "ok",
      data: { snapshot_at: null, has_settlement_no: true, settlement_no: null },
    });

    renderWithClient(<PluExportPage />);

    const title = await screen.findByText(
      "バックアップから戻した（またはアプリを新しい版にした）ので、今は書き出せません",
    );
    const alert = title.closest('[data-slot="alert"]');
    expect(alert).toHaveAttribute("data-variant", "warning");
    expect(alert).toHaveAttribute("role", "alert");
    expect(
      screen.getByText(
        "売上データ取込みでレジの SD を読んでください。読んでも書き出せないときは、次の締め（精算）の後にもう一度読んでください。",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "売上データ取込みへ" })).toHaveAttribute(
      "href",
      "/csv-import",
    );
    expect(screen.queryByText("レジの登録状況がまだ読まれていません")).not.toBeInTheDocument();
    expect(
      screen.queryByText("売上データ取込みでレジの SD を一度読んでください。"),
    ).not.toBeInTheDocument();
    // key があっても照合日時が無いので、精算回数を出さない（D-183、DR-3）
    expect(screen.queryByText(/精算 \d/)).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "差分を書き出す" })).toBeDisabled();
    await userEvent.setup().click(screen.getByRole("button", { name: "全件" }));
    expect(screen.getByRole("button", { name: "全件を書き出す" })).toBeDisabled();
    expect(mockPreparePluExport).not.toHaveBeenCalled();
  });

  it("REQ-907 / UI-08-D11 / D-183: 照合済みでは最終照合日時と照合した締めの精算回数の 1 行だけを出し、Z004 を選ぶ step と件数の要約を持たない", async () => {
    renderWithClient(<PluExportPage />);

    const line = await screen.findByText(
      "レジの登録状況: 2026-08-18 12:00:00（売上データ取込みで SD を読んだとき。精算 130 の締め）",
    );
    expect(line).toBeInTheDocument();
    expect(screen.getAllByText(/^レジの登録状況: /)).toEqual([line]);
    expect(screen.queryByText("レジの登録状況がまだ読まれていません")).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "売上データ取込みへ" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /レジ登録状況/ })).not.toBeInTheDocument();
    for (const label of ["空き", "外部登録", "アプリ管理", "競合"]) {
      expect(screen.queryByText(label)).not.toBeInTheDocument();
    }
    expect(await screen.findByRole("button", { name: "差分を書き出す" })).toBeEnabled();
  });
});

it("⑮ SC4: 確定済みの操作説明を全文表示する", () => {
  renderWithClient(<PluExportPage />);
  expect(
    screen.getByText(
      "レジに登録する商品のファイルを作るページです。レジの登録状況は、毎日の売上データ取込みでレジの SD を読むと自動で読み込まれます。『差分を書き出す』（未反映の商品だけ）か『全件を書き出す』を選んで保存し、レジスターツールで取り込んでレジへ反映した後、『この書出しを未反映から外す』を押して確定します。",
    ),
  ).toBeInTheDocument();
});

// UI-08 / REQ-402 / SPEC-UNIT-D3 の表の 9: 未書出しの一覧の在庫は、長さの商品だけ m の形
it("REQ-402: 未書出しの一覧は m の商品の在庫 2750 を 27.5 m、個数の商品は今どおりの数で出す", async () => {
  mockDefaultCommands();
  const base = {
    jan_code: "4900000000001",
    department_id: 1,
    selling_price: 550,
    cost_price_centi: 300,
    plu_dirty: true,
    plu_exported_at: null,
  };
  mockListPluDirty.mockResolvedValue({
    status: "ok",
    data: [
      { ...base, product_code: "PLU-M", name: "合成の反物", stock_unit: "m", stock_quantity: 2750 },
      {
        ...base,
        product_code: "PLU-PCS",
        name: "合成の小物",
        stock_unit: "pcs",
        stock_quantity: 12,
      },
    ],
  });
  renderWithClient(<PluExportPage />);

  const meterRow = (await screen.findByText("合成の反物")).closest("tr");
  const pieceRow = screen.getByText("合成の小物").closest("tr");
  expect(meterRow?.querySelector("td:last-child")).toHaveTextContent(/^27\.5 m$/);
  expect(pieceRow?.querySelector("td:last-child")).toHaveTextContent(/^12$/);
});
