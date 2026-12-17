import { QueryClient, QueryClientProvider, useQuery } from "@tanstack/react-query";
import { act, render, renderHook, screen, waitFor } from "@testing-library/react";
import { useBlocker } from "@tanstack/react-router";
import type { ReactNode } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { toast } from "sonner";
import { commands } from "@/lib/bindings";
import type {
  DailyReportImportResult,
  DailyReportPreviewData,
  DailyReportRollbackResult,
} from "@/lib/bindings";
import { d052InvalidationOracle, expectExactInvalidations } from "@/test/invalidation-oracle";
import { createAppQueryClient } from "@/lib/query-client";
import { queryKeys } from "@/lib/query-keys";
import { getWindowCloseGuardKinds } from "@/lib/window-close-guard";
import { open } from "@tauri-apps/plugin-dialog";
import { readFile } from "@tauri-apps/plugin-fs";
import {
  DAILY_REPORT_LAST_DIR_STORAGE_KEY,
  useDailyReportImportFlow,
} from "./useDailyReportImportFlow";

vi.mock("@tanstack/react-router", () => ({
  useBlocker: vi.fn(),
}));

vi.mock("sonner", () => ({
  toast: {
    error: vi.fn(),
    success: vi.fn(),
  },
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: vi.fn(),
}));

vi.mock("@tauri-apps/plugin-fs", () => ({
  readFile: vi.fn(),
}));

vi.mock("@/lib/bindings", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/lib/bindings")>();
  return {
    ...actual,
    commands: {
      parseAndValidateDailyReport: vi.fn(),
      parseAndValidateDailyReportFromSd: vi.fn(),
      scanRegisterSd: vi.fn(),
      commitDailyReportImport: vi.fn(),
      rollbackDailyReportImport: vi.fn(),
      commitRegisterSdBulkImport: vi.fn(),
      importEjFiles: vi.fn(),
    },
  };
});

const mockParse = vi.mocked(commands.parseAndValidateDailyReport);
const mockCommit = vi.mocked(commands.commitDailyReportImport);
const mockRollback = vi.mocked(commands.rollbackDailyReportImport);
// eslint-disable-next-line @typescript-eslint/no-deprecated -- production の現行 hook 配線を spy する。
const mockUseBlocker = vi.mocked(useBlocker);
const mockToast = vi.mocked(toast);
const mockOpen = vi.mocked(open);
const mockReadFile = vi.mocked(readFile);

function makePreview(): DailyReportPreviewData {
  return {
    file_info: {
      report_date: "2026-03-21",
      bundle_hash: "a".repeat(64),
      source_files: [
        { source: "Z001", filename: "Z001_260321.CSV", file_hash: "1".repeat(64), size_bytes: 10 },
        { source: "Z002", filename: "Z002_260321.CSV", file_hash: "2".repeat(64), size_bytes: 10 },
        { source: "Z005", filename: "Z005_260321.CSV", file_hash: "3".repeat(64), size_bytes: 10 },
      ],
    },
    totals: { gross_amount: 12000, net_amount: 11000 },
    payment_summary: [
      { payment_key: "cash", label: "現金", amount: 11000, count: 7, sort_order: 1 },
    ],
    department_summary: [
      {
        department_id: 1,
        raw_department_name: "毛糸",
        normalized_department_name: "毛糸",
        amount: 8000,
        quantity: 5,
        count: 3,
        sort_order: 1,
      },
    ],
    warnings: [],
    duplicate_check: { status: "NoDuplicate", same_date_imports: [] },
    preview_created_at: "2026-03-21T10:00:00",
  };
}

function makeResult(): DailyReportImportResult {
  return {
    daily_report_import_id: 501,
    status: "completed",
    report_date: "2026-03-21",
    gross_amount: 12000,
    net_amount: 11000,
    warning_count: 0,
  };
}

function makeRollback(): DailyReportRollbackResult {
  return {
    daily_report_import_id: 501,
    status: "rolled_back",
    rolled_back_at: "2026-03-21T10:05:00",
  };
}

const THREE_PATHS = [
  "C:\\tmp\\Z001_260321.CSV",
  "C:\\tmp\\Z002_260321.CSV",
  "C:\\tmp\\Z005_260321.CSV",
];

/** UI-07-D16: dialog で 3 つを選び、「確認する」で parse する */
async function chooseAndConfirmThree(flow: () => ReturnType<typeof useDailyReportImportFlow>) {
  mockOpen.mockResolvedValueOnce(THREE_PATHS);
  await act(async () => {
    await flow().chooseFiles();
  });
  act(() => {
    flow().confirmManualFiles();
  });
}

function makeWrapper(queryClient: QueryClient) {
  return function Wrapper({ children }: { children: ReactNode }) {
    return <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>;
  };
}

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

function installThrowingStorage() {
  const storage = {
    get length() {
      return 0;
    },
    clear: () => {
      throw new Error("storage denied");
    },
    getItem: () => {
      throw new Error("storage denied");
    },
    key: () => null,
    removeItem: () => {
      throw new Error("storage denied");
    },
    setItem: () => {
      throw new Error("storage denied");
    },
  } as Storage;
  Object.defineProperty(window, "localStorage", {
    value: storage,
    configurable: true,
  });
}

beforeEach(() => {
  vi.clearAllMocks();
  mockParse.mockResolvedValue({
    status: "ok",
    data: { preview_data: makePreview(), preview_token: "preview-token-req401" },
  });
  mockCommit.mockResolvedValue({ status: "ok", data: makeResult() });
  mockRollback.mockResolvedValue({ status: "ok", data: makeRollback() });
  mockOpen.mockReset();
  mockReadFile.mockReset();
  mockReadFile.mockResolvedValue(new Uint8Array([1, 2, 3]));
  installMemoryStorage();
});

describe("useDailyReportImportFlow_req401", () => {
  it.each([
    ["1 file", ["C:\\tmp\\Z001_260321.CSV"]],
    ["2 files", ["C:\\tmp\\Z001_260321.CSV", "C:\\tmp\\Z002_260321.CSV"]],
  ])(
    "REQ-401 / UI-07-D16: %s cannot be confirmed before 3 series are present",
    async (_label, paths) => {
      mockOpen.mockResolvedValueOnce(paths);
      const queryClient = new QueryClient({
        defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
      });
      const { result } = renderHook(() => useDailyReportImportFlow(), {
        wrapper: makeWrapper(queryClient),
      });

      await act(async () => {
        await result.current.chooseFiles();
      });
      act(() => {
        result.current.confirmManualFiles();
      });

      expect(result.current.manualFiles.map((file) => file.series)).toHaveLength(paths.length);
      expect(mockParse).not.toHaveBeenCalled();
      expect(result.current.state.status).toBe("idle");
    },
  );

  it("REQ-401 / UI-07-D16 (c): the same series twice in one dialog adds none and explains why", async () => {
    mockOpen.mockResolvedValueOnce([
      "C:\\tmp\\Z001_260321.CSV",
      "C:\\tmp\\Z002_260321.CSV",
      "C:\\tmp\\Z005_260321.CSV",
      "C:\\tmp\\Z005_duplicate_260321.CSV",
    ]);
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
    });
    const { result } = renderHook(() => useDailyReportImportFlow(), {
      wrapper: makeWrapper(queryClient),
    });

    await act(async () => {
      await result.current.chooseFiles();
    });
    act(() => {
      result.current.confirmManualFiles();
    });

    expect(result.current.manualFiles).toEqual([]);
    expect(mockParse).not.toHaveBeenCalled();
    expect(result.current.state.lastSelectionError).toBe(
      "Z001・Z002・Z005 は 1 つずつ選んでください（同じ種類のファイルが 2 つ以上あります）。",
    );
  });

  it("REQ-401 / UI-07-D16: the hook no longer accepts path-less File input", () => {
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
    });
    const { result } = renderHook(() => useDailyReportImportFlow(), {
      wrapper: makeWrapper(queryClient),
    });
    expect("selectFiles" in result.current).toBe(false);
  });

  it("REQ-401: native dialog cancellation does not change state or parse", async () => {
    mockOpen.mockResolvedValue(null);
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
    });
    const { result } = renderHook(() => useDailyReportImportFlow(), {
      wrapper: makeWrapper(queryClient),
    });

    await act(async () => {
      await result.current.chooseFiles();
    });

    expect(mockOpen).toHaveBeenCalledWith({
      multiple: true,
      defaultPath: undefined,
      filters: [{ name: "CSV", extensions: ["csv", "CSV"] }],
    });
    expect(mockReadFile).not.toHaveBeenCalled();
    expect(mockParse).not.toHaveBeenCalled();
    expect(result.current.state.status).toBe("idle");
    expect(result.current.state.lastSelectionError).toBeNull();
  });

  it("REQ-401: remembers the selected folder and reopens the dialog from it", async () => {
    mockOpen.mockResolvedValue([
      "C:\\CASIO\\XZ\\2026\\07\\Z001_260321.CSV",
      "C:\\CASIO\\XZ\\2026\\07\\Z002_260321.CSV",
      "C:\\CASIO\\XZ\\2026\\07\\Z005_260321.CSV",
    ]);
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
    });
    const { result } = renderHook(() => useDailyReportImportFlow(), {
      wrapper: makeWrapper(queryClient),
    });

    await act(async () => {
      await result.current.chooseFiles();
    });

    expect(mockOpen).toHaveBeenLastCalledWith(expect.objectContaining({ defaultPath: undefined }));
    expect(window.localStorage.getItem(DAILY_REPORT_LAST_DIR_STORAGE_KEY)).toBe(
      "C:\\CASIO\\XZ\\2026\\07",
    );

    await act(async () => {
      await result.current.chooseFiles();
    });

    expect(mockOpen).toHaveBeenLastCalledWith(
      expect.objectContaining({ defaultPath: "C:\\CASIO\\XZ\\2026\\07" }),
    );
  });

  it("REQ-401: keeps the browsed folder even when fewer than 3 files are chosen", async () => {
    mockOpen.mockResolvedValue(["C:\\tmp\\Z001_260321.CSV", "C:\\tmp\\Z002_260321.CSV"]);
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
    });
    const { result } = renderHook(() => useDailyReportImportFlow(), {
      wrapper: makeWrapper(queryClient),
    });

    await act(async () => {
      await result.current.chooseFiles();
    });

    expect(window.localStorage.getItem(DAILY_REPORT_LAST_DIR_STORAGE_KEY)).toBe("C:\\tmp");
    expect(result.current.manualFiles.map((file) => file.filename)).toEqual([
      "Z001_260321.CSV",
      "Z002_260321.CSV",
    ]);
    expect(mockParse).not.toHaveBeenCalled();
  });

  it("REQ-401: selection flow continues when localStorage is unavailable", async () => {
    installThrowingStorage();
    mockOpen.mockResolvedValue([
      "C:\\tmp\\Z001_260321.CSV",
      "C:\\tmp\\Z002_260321.CSV",
      "C:\\tmp\\Z005_260321.CSV",
    ]);
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
    });
    const { result } = renderHook(() => useDailyReportImportFlow(), {
      wrapper: makeWrapper(queryClient),
    });

    await act(async () => {
      await result.current.chooseFiles();
    });
    act(() => {
      result.current.confirmManualFiles();
    });

    expect(result.current.state.lastSelectionError).toBeNull();
    await waitFor(() => {
      expect(mockParse).toHaveBeenCalledTimes(1);
    });
  });

  it("REQ-401: native dialog with fewer than 3 files does not parse", async () => {
    mockOpen.mockResolvedValue(["C:\\tmp\\Z001_260321.CSV", "C:\\tmp\\Z002_260321.CSV"]);
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
    });
    const { result } = renderHook(() => useDailyReportImportFlow(), {
      wrapper: makeWrapper(queryClient),
    });

    await act(async () => {
      await result.current.chooseFiles();
    });
    act(() => {
      result.current.confirmManualFiles();
    });

    expect(mockParse).not.toHaveBeenCalled();
    expect(result.current.state.status).toBe("idle");
    expect(result.current.state.lastSelectionError).toBeNull();
  });

  it("REQ-401: native dialog read failure stays idle without unhandled parsing", async () => {
    mockOpen.mockResolvedValue([
      "C:\\tmp\\Z001_260321.CSV",
      "C:\\tmp\\Z002_260321.CSV",
      "C:\\tmp\\Z005_260321.CSV",
    ]);
    mockReadFile.mockRejectedValue(new Error("read denied"));
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
    });
    const { result } = renderHook(() => useDailyReportImportFlow(), {
      wrapper: makeWrapper(queryClient),
    });

    await act(async () => {
      await result.current.chooseFiles();
    });

    expect(mockParse).not.toHaveBeenCalled();
    expect(result.current.manualFiles).toEqual([]);
    expect(mockToast.error).toHaveBeenCalledWith("日報ファイルの選択または読み取りに失敗しました");
    expect(result.current.state.status).toBe("idle");
    expect(result.current.state.lastSelectionError).toBe(
      "日報ファイルの選択または読み取りに失敗しました",
    );
  });

  it("REQ-401: native dialog reads 3 files and parses them", async () => {
    mockOpen.mockResolvedValue([
      "C:\\tmp\\Z001_260321.CSV",
      "C:\\tmp\\Z002_260321.CSV",
      "C:\\tmp\\Z005_260321.CSV",
    ]);
    mockReadFile
      .mockResolvedValueOnce(new Uint8Array([1]))
      .mockResolvedValueOnce(new Uint8Array([2]))
      .mockResolvedValueOnce(new Uint8Array([5]));
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
    });
    const { result } = renderHook(() => useDailyReportImportFlow(), {
      wrapper: makeWrapper(queryClient),
    });

    await act(async () => {
      await result.current.chooseFiles();
    });
    act(() => {
      result.current.confirmManualFiles();
    });

    expect(mockReadFile).toHaveBeenCalledTimes(3);
    await waitFor(() => {
      expect(result.current.state.status).toBe("preview");
    });
    expect(result.current.state.lastSelectionError).toBeNull();
    expect(mockParse).toHaveBeenCalledWith([
      { filename: "Z001_260321.CSV", file_bytes: [1], source_path: "C:\\tmp\\Z001_260321.CSV" },
      { filename: "Z002_260321.CSV", file_bytes: [2], source_path: "C:\\tmp\\Z002_260321.CSV" },
      { filename: "Z005_260321.CSV", file_bytes: [5], source_path: "C:\\tmp\\Z005_260321.CSV" },
    ]);
  });

  it("REQ-401: commit invalidates daily report and sales caches without invalidating Z004 csv import lists", async () => {
    // REQ-401 / I-U8 / SPEC-SDI-D7 / D-052: commit後のdaily/monthly/list invalidation exact oracle。
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
    });
    const invalidateSpy = vi.spyOn(queryClient, "invalidateQueries");
    const { result } = renderHook(() => useDailyReportImportFlow(), {
      wrapper: makeWrapper(queryClient),
    });

    await chooseAndConfirmThree(() => result.current);
    await waitFor(() => {
      expect(result.current.state.status).toBe("preview");
    });

    act(() => {
      result.current.confirmImport(false);
    });
    await waitFor(() => {
      expect(result.current.state.status).toBe("result");
    });

    expect(mockCommit).toHaveBeenCalledWith("preview-token-req401", false);
    expectExactInvalidations(invalidateSpy.mock.calls, d052InvalidationOracle.dailyReportImport());
  });

  it("REQ-907 / D-052-C17: SD の読取りの成功で slot summary と未反映一覧を stale にし、失敗では何も stale にしない", async () => {
    // 67 §67.10: 読取りの中の PLU の占有の照合で、最終照合日時と missing・conflict の商品の未反映が変わりうる
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
    });
    const invalidateSpy = vi.spyOn(queryClient, "invalidateQueries");
    const { result } = renderHook(() => useDailyReportImportFlow(), {
      wrapper: makeWrapper(queryClient),
    });

    vi.mocked(commands.scanRegisterSd).mockResolvedValueOnce({
      status: "error",
      error: {
        kind: "import_error",
        message: "SD が見つかりません。",
        field: null,
        error_id: null,
        stocktake_recovery: null,
      },
    });
    act(() => {
      result.current.scanSd();
    });
    await waitFor(() => {
      expect(result.current.scanError).not.toBeNull();
    });
    expect(invalidateSpy).not.toHaveBeenCalled();

    vi.mocked(commands.scanRegisterSd).mockResolvedValueOnce({
      status: "ok",
      data: {
        scan: {
          volume_label: "E:",
          scanned_from: "2026-02-20",
          candidates: [],
          skipped_unknown_count: 0,
          z004_new_count: 0,
          z004_unreadable_count: 0,
          z004_unresolved: [],
          tidy_failure: null,
          ej: null,
        },
        scan_token: "scan-token",
        plu_snapshot: {
          kind: "already_current",
          settlement_no: 130,
          settled_at: "2026-02-20T17:30",
        },
      },
    });
    act(() => {
      result.current.scanSd();
    });
    await waitFor(() => {
      expect(result.current.state.status).toBe("sd_list");
    });
    expect(result.current.state).toMatchObject({
      scan: {
        plu_snapshot: {
          kind: "already_current",
          settlement_no: 130,
          settled_at: "2026-02-20T17:30",
        },
      },
    });
    await waitFor(() => {
      expectExactInvalidations(invalidateSpy.mock.calls, d052InvalidationOracle.registerSdScan());
    });
  });

  it.each([
    ["slot summary", queryKeys.pluSlotSummary()],
    ["未反映一覧", queryKeys.pluDirty()],
  ])(
    "REQ-907 / D-052-C17: SD の読取りの前に始まった %s の遅い応答は捨て、PLU 書出しへ戻ると読み直す",
    async (_label, queryKey) => {
      // PLU 書出しの最初の読取りが返る前に売上データ取込みへ移って SD を読む。古い応答は照合の前の値
      const queryClient = createAppQueryClient();
      const wrapper = makeWrapper(queryClient);
      let resolveStale: (value: string) => void = () => undefined;
      const read = vi
        .fn<() => Promise<string>>()
        .mockImplementationOnce(
          () =>
            new Promise((resolve) => {
              resolveStale = resolve;
            }),
        )
        .mockResolvedValue("照合の後");
      const usePluQuery = () => useQuery({ queryKey, queryFn: read });
      const pluPage = renderHook(usePluQuery, { wrapper });
      await waitFor(() => {
        expect(read).toHaveBeenCalledTimes(1);
      });
      pluPage.unmount();

      const { result } = renderHook(() => useDailyReportImportFlow(), { wrapper });
      vi.mocked(commands.scanRegisterSd).mockResolvedValueOnce({
        status: "ok",
        data: {
          scan: {
            volume_label: "E:",
            scanned_from: "2026-02-20",
            candidates: [],
            skipped_unknown_count: 0,
            z004_new_count: 0,
            z004_unreadable_count: 0,
            z004_unresolved: [],
            tidy_failure: null,
            ej: null,
          },
          scan_token: "scan-token",
          plu_snapshot: { kind: "unchanged" },
        },
      });
      act(() => {
        result.current.scanSd();
      });
      await waitFor(() => {
        expect(result.current.state.status).toBe("sd_list");
      });
      await act(async () => {
        resolveStale("照合の前");
        await Promise.resolve();
      });

      const revisit = renderHook(usePluQuery, { wrapper });
      await waitFor(() => {
        expect(revisit.result.current.data).toBe("照合の後");
      });
      expect(read).toHaveBeenCalledTimes(2);
    },
  );

  it.each([
    ["在庫照会", queryKeys.stockInquiry.list("all", "", null, 1, 50)],
    ["レシートの控え", [...queryKeys.ejRecords.root(), "probe"]],
  ])(
    "U5 REQ-401 / D-052-C26: 一括取込みの前に始まった %s の遅い応答は捨て、開き直すと取込みの後の値を読む",
    async (_label, queryKey) => {
      // 在庫照会の最初の読取りが返る前に売上データ取込みへ移って一括で取り込む。古い応答は取込みの前の値（10）
      const queryClient = createAppQueryClient();
      const wrapper = makeWrapper(queryClient);
      let resolveStale: (value: number) => void = () => undefined;
      const read = vi
        .fn<() => Promise<number>>()
        .mockImplementationOnce(
          () =>
            new Promise((resolve) => {
              resolveStale = resolve;
            }),
        )
        .mockResolvedValue(8);
      const usePageQuery = () => useQuery({ queryKey, queryFn: read });
      const page = renderHook(usePageQuery, { wrapper });
      await waitFor(() => {
        expect(read).toHaveBeenCalledTimes(1);
      });
      page.unmount();

      const { result } = renderHook(() => useDailyReportImportFlow(), { wrapper });
      vi.mocked(commands.scanRegisterSd).mockResolvedValueOnce({
        status: "ok",
        data: {
          scan: {
            volume_label: "E:",
            scanned_from: "2026-02-20",
            candidates: [],
            skipped_unknown_count: 0,
            z004_new_count: 1,
            z004_unreadable_count: 0,
            z004_unresolved: [],
            tidy_failure: null,
            ej: null,
          },
          scan_token: "scan-token",
          plu_snapshot: { kind: "unchanged" },
        },
      });
      act(() => {
        result.current.scanSd();
      });
      await waitFor(() => {
        expect(result.current.state.status).toBe("sd_list");
      });
      vi.mocked(commands.commitRegisterSdBulkImport).mockResolvedValueOnce({
        status: "ok",
        data: { z004_new_count: 0, retry: null, committed_z004_hashes: [], items: [] },
      });
      act(() => {
        result.current.bulkImport();
      });
      await waitFor(() => {
        expect(result.current.state.status).toBe("bulk_result");
      });
      await act(async () => {
        resolveStale(10);
        await Promise.resolve();
      });

      const revisit = renderHook(usePageQuery, { wrapper });
      await waitFor(() => {
        expect(revisit.result.current.data).toBe(8);
      });
      expect(read).toHaveBeenCalledTimes(2);
    },
  );

  it("test_daily_report_command_req401_additional_confirmation_reaches_biz", async () => {
    // REQ-401 / I-W4 / I-U6 / SPEC-SDI-D3,D5: 日報UI trueをgenerated commandへ一回だけ渡す。
    const additional = makePreview();
    additional.duplicate_check = {
      status: "AdditionalImportConfirmationRequired",
      same_date_imports: [
        {
          id: 500,
          source_filenames: ["Z001_old.CSV", "Z002_old.CSV", "Z005_old.CSV"],
          gross_amount: 9000,
          net_amount: 8000,
          imported_at: "2026-03-21T09:00:00",
        },
      ],
    };
    mockParse.mockResolvedValueOnce({
      status: "ok",
      data: { preview_data: additional, preview_token: "additional-preview-token" },
    });
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
    });
    const { result } = renderHook(() => useDailyReportImportFlow(), {
      wrapper: makeWrapper(queryClient),
    });
    await chooseAndConfirmThree(() => result.current);
    await waitFor(() => {
      expect(result.current.state.status).toBe("preview");
    });

    act(() => {
      result.current.confirmImport(true);
    });

    await waitFor(() => {
      expect(result.current.state.status).toBe("result");
    });
    expect(mockCommit).toHaveBeenCalledTimes(1);
    expect(mockCommit).toHaveBeenCalledWith("additional-preview-token", true);
  });

  it("REQ-401: rollback invalidates the same daily report and sales caches", async () => {
    // REQ-401 / I-U8 / SPEC-SDI-D7 / D-052: rollback後も同じexact invalidationでremaining aggregateをrefetchする。
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
    });
    const invalidateSpy = vi.spyOn(queryClient, "invalidateQueries");
    const { result } = renderHook(() => useDailyReportImportFlow(), {
      wrapper: makeWrapper(queryClient),
    });

    await chooseAndConfirmThree(() => result.current);
    await waitFor(() => {
      expect(result.current.state.status).toBe("preview");
    });
    act(() => {
      result.current.confirmImport(false);
    });
    await waitFor(() => {
      expect(result.current.state.status).toBe("result");
    });
    invalidateSpy.mockClear();

    act(() => {
      result.current.rollback(501);
    });
    await waitFor(() => {
      // T7 (UI 表示磨き batch Scope 7(a) gated Amendment): 取消完了 toast は既定 duration
      // (3000ms) より長く表示し、非IT高齢operatorが読み切れる時間を確保する（文言は既存維持）。
      expect(mockToast.success).toHaveBeenCalledWith("日報取込みを取り消しました", {
        duration: 8000,
      });
    });

    expect(mockRollback).toHaveBeenCalledWith(501);
    expectExactInvalidations(invalidateSpy.mock.calls, d052InvalidationOracle.dailyReportImport());
  });

  it("test_daily_report_rollback_req401_failure_retries_same_id_and_refetches_remaining_aggregate", async () => {
    // REQ-401 / I-U8 / I-R6 / SPEC-SDI-D7 / D-052: failure保持→同一ID retry→残存aggregate再表示。
    mockRollback.mockResolvedValueOnce({
      status: "error",
      error: {
        kind: "internal",
        message: "合成 rollback failure",
        field: null,
        error_id: null,
        stocktake_recovery: null,
      },
    });
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
    });
    const reportQuery = vi
      .fn()
      .mockResolvedValueOnce(900)
      .mockResolvedValueOnce(900)
      .mockResolvedValue(500);
    const harness: { flow: ReturnType<typeof useDailyReportImportFlow> | null } = { flow: null };
    function Harness() {
      harness.flow = useDailyReportImportFlow();
      const report = useQuery({
        queryKey: queryKeys.dailySales("2026-03-21"),
        queryFn: reportQuery,
      });
      return <output aria-label="日報公式売上合計">{report.data ?? "loading"}</output>;
    }
    render(
      <QueryClientProvider client={queryClient}>
        <Harness />
      </QueryClientProvider>,
    );
    expect(await screen.findByText("900")).toBeInTheDocument();
    await chooseAndConfirmThree(() => {
      if (!harness.flow) throw new Error("harness not rendered");
      return harness.flow;
    });
    await waitFor(() => {
      expect(harness.flow?.state.status).toBe("preview");
    });
    act(() => {
      harness.flow?.confirmImport(false);
    });
    await waitFor(() => {
      expect(harness.flow?.state.status).toBe("result");
    });
    expect(await screen.findByText("900")).toBeInTheDocument();

    act(() => {
      harness.flow?.rollback(501);
    });
    await waitFor(() => {
      expect(mockToast.error).toHaveBeenCalledWith(
        "取り消しに失敗しました。もう一度お試しください",
      );
    });
    expect(harness.flow?.state.status).toBe("result");
    expect(screen.getByText("900")).toBeInTheDocument();

    act(() => {
      harness.flow?.rollback(501);
    });
    await waitFor(() => {
      expect(harness.flow?.state.status).toBe("idle");
    });
    expect(await screen.findByText("500")).toBeInTheDocument();
    expect(reportQuery).toHaveBeenCalledTimes(3);
    expect(mockRollback).toHaveBeenNthCalledWith(1, 501);
    expect(mockRollback).toHaveBeenNthCalledWith(2, 501);
  });

  it("REQ-401: commit 中だけ useBlocker と beforeunload を有効化する", async () => {
    let resolveCommit!: (
      value: Awaited<ReturnType<typeof commands.commitDailyReportImport>>,
    ) => void;
    mockCommit.mockReturnValueOnce(
      new Promise((resolve) => {
        resolveCommit = resolve;
      }),
    );
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
    });
    const { result } = renderHook(() => useDailyReportImportFlow(), {
      wrapper: makeWrapper(queryClient),
    });

    await chooseAndConfirmThree(() => result.current);
    await waitFor(() => {
      expect(result.current.state.status).toBe("preview");
    });
    act(() => {
      result.current.confirmImport(false);
    });
    await waitFor(() => {
      expect(result.current.state.status).toBe("importing");
    });

    const blockerOptions = mockUseBlocker.mock.calls[mockUseBlocker.mock.calls.length - 1]?.[0] as
      | {
          shouldBlockFn: () => boolean;
          enableBeforeUnload: boolean | (() => boolean);
        }
      | undefined;
    expect(blockerOptions?.shouldBlockFn()).toBe(true);
    expect(
      typeof blockerOptions?.enableBeforeUnload === "function"
        ? blockerOptions.enableBeforeUnload()
        : blockerOptions?.enableBeforeUnload,
    ).toBe(true);

    resolveCommit({ status: "ok", data: makeResult() });
    await waitFor(() => {
      expect(result.current.state.status).toBe("result");
    });
  });

  it("REQ-401 / UI-07-D15 (6): rollback 中も useBlocker と beforeunload で result 画面を離れない", async () => {
    let resolveRollback!: (
      value: Awaited<ReturnType<typeof commands.rollbackDailyReportImport>>,
    ) => void;
    mockRollback.mockReturnValueOnce(
      new Promise((resolve) => {
        resolveRollback = resolve;
      }),
    );
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
    });
    const { result } = renderHook(() => useDailyReportImportFlow(), {
      wrapper: makeWrapper(queryClient),
    });
    // flow は 1 回の描画で useBlocker を 2 回呼ぶ（共有の取消の hook〈UI-07-D19〉と取込み中の止め）。
    // 最後の描画の 2 つのどちらかが止めれば離脱は止まる
    interface Blocker {
      shouldBlockFn: () => boolean;
      enableBeforeUnload: () => boolean;
    }
    const latestBlockers = () =>
      mockUseBlocker.mock.calls.slice(-2).map((call) => call[0] as unknown as Blocker);
    const blocks = () => latestBlockers().some((blocker) => blocker.shouldBlockFn());
    const blocksUnload = () => latestBlockers().some((blocker) => blocker.enableBeforeUnload());

    await chooseAndConfirmThree(() => result.current);
    await waitFor(() => {
      expect(result.current.state.status).toBe("preview");
    });
    act(() => {
      result.current.confirmImport(false);
    });
    await waitFor(() => {
      expect(result.current.state.status).toBe("result");
    });
    expect(blocks()).toBe(false);

    act(() => {
      result.current.rollback(501);
    });
    await waitFor(() => {
      expect(result.current.isRollingBack).toBe(true);
    });
    expect(blocks()).toBe(true);
    expect(blocksUnload()).toBe(true);

    resolveRollback({ status: "ok", data: makeRollback() });
    await waitFor(() => {
      expect(result.current.state.status).toBe("idle");
    });
    expect(blocks()).toBe(false);
  });

  it("T12 REQ-401 / UI-USW-D5 / UI-07-D15 (6): 取込み中だけ close の止めに daily-report-import を入れ、取消の応答を待つ間は入れない", async () => {
    let resolveCommit!: (
      value: Awaited<ReturnType<typeof commands.commitDailyReportImport>>,
    ) => void;
    mockCommit.mockReturnValueOnce(
      new Promise((resolve) => {
        resolveCommit = resolve;
      }),
    );
    let resolveRollback!: (
      value: Awaited<ReturnType<typeof commands.rollbackDailyReportImport>>,
    ) => void;
    mockRollback.mockReturnValueOnce(
      new Promise((resolve) => {
        resolveRollback = resolve;
      }),
    );
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
    });
    const { result } = renderHook(() => useDailyReportImportFlow(), {
      wrapper: makeWrapper(queryClient),
    });

    await chooseAndConfirmThree(() => result.current);
    await waitFor(() => {
      expect(result.current.state.status).toBe("preview");
    });
    expect(getWindowCloseGuardKinds()).toEqual([]);

    act(() => {
      result.current.confirmImport(false);
    });
    await waitFor(() => {
      expect(result.current.state.status).toBe("importing");
    });
    expect(getWindowCloseGuardKinds()).toEqual(["daily-report-import"]);

    resolveCommit({ status: "ok", data: makeResult() });
    await waitFor(() => {
      expect(result.current.state.status).toBe("result");
    });
    expect(getWindowCloseGuardKinds()).toEqual([]);

    act(() => {
      result.current.rollback(501);
    });
    await waitFor(() => {
      expect(result.current.isRollingBack).toBe(true);
    });
    // 取消の応答を待つ間の止めは共有の取消の hook の daily-report-rollback だけ
    expect(getWindowCloseGuardKinds()).toEqual(["daily-report-rollback"]);

    resolveRollback({ status: "ok", data: makeRollback() });
    await waitFor(() => {
      expect(result.current.state.status).toBe("idle");
    });
    expect(getWindowCloseGuardKinds()).toEqual([]);
  });

  it("U2 REQ-401 / UI-07-D17 / UI-USW-D5: 一括と手で選ぶ EJ の応答を待つ間だけ、離脱・beforeunload・close・タブの切替えを止める", async () => {
    vi.mocked(commands.scanRegisterSd).mockResolvedValue({
      status: "ok",
      data: {
        scan: {
          volume_label: "E:",
          scanned_from: "2026-02-20",
          candidates: [],
          skipped_unknown_count: 0,
          z004_new_count: 0,
          z004_unreadable_count: 0,
          z004_unresolved: [],
          tidy_failure: null,
          ej: { new_count: 1, held_count: 0, conflict_count: 0, unreadable_file_count: 0 },
        },
        scan_token: "scan-token",
        plu_snapshot: { kind: "unchanged" },
      },
    });
    let resolveBulk!: (
      value: Awaited<ReturnType<typeof commands.commitRegisterSdBulkImport>>,
    ) => void;
    vi.mocked(commands.commitRegisterSdBulkImport).mockReturnValueOnce(
      new Promise((resolve) => {
        resolveBulk = resolve;
      }),
    );
    let resolveEj!: (value: Awaited<ReturnType<typeof commands.importEjFiles>>) => void;
    vi.mocked(commands.importEjFiles).mockReturnValueOnce(
      new Promise((resolve) => {
        resolveEj = resolve;
      }),
    );
    const ejResult = {
      inserted_count: 2,
      already_count: 0,
      conflict_count: 0,
      conflicts: [],
      held_count: 0,
      unreadable_files: [],
      gaps: [],
    };
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
    });
    const { result } = renderHook(() => useDailyReportImportFlow(), {
      wrapper: makeWrapper(queryClient),
    });
    interface Blocker {
      shouldBlockFn: () => boolean;
      enableBeforeUnload: () => boolean;
    }
    const latestBlockers = () =>
      mockUseBlocker.mock.calls.slice(-2).map((call) => call[0] as unknown as Blocker);
    const blocks = () => latestBlockers().some((blocker) => blocker.shouldBlockFn());
    const blocksUnload = () => latestBlockers().some((blocker) => blocker.enableBeforeUnload());

    act(() => {
      result.current.scanSd();
    });
    await waitFor(() => {
      expect(result.current.state.status).toBe("sd_list");
    });
    expect(blocks()).toBe(false);

    act(() => {
      result.current.bulkImport();
    });
    await waitFor(() => {
      expect(result.current.state.status).toBe("bulk_importing");
    });
    expect(blocks()).toBe(true);
    expect(blocksUnload()).toBe(true);
    expect(getWindowCloseGuardKinds()).toEqual(["sd-bulk-import"]);
    expect(result.current.isBlocking).toBe(true);

    resolveBulk({
      status: "ok",
      data: {
        z004_new_count: 0,
        retry: null,
        committed_z004_hashes: [],
        items: [{ source: { type: "Ej" }, outcome: { type: "ImportedEj", ...ejResult } }],
      },
    });
    await waitFor(() => {
      expect(result.current.state.status).toBe("bulk_result");
    });
    expect(blocks()).toBe(false);
    expect(blocksUnload()).toBe(false);
    expect(getWindowCloseGuardKinds()).toEqual([]);
    expect(result.current.isBlocking).toBe(false);

    mockOpen.mockResolvedValueOnce(["C:\\tmp\\EJ260321_0001.TXT"]);
    // chooseEjFiles は command の終わりまで待つので、待つ間を見るここでは await しない
    act(() => {
      void result.current.chooseEjFiles();
    });
    await waitFor(() => {
      expect(vi.mocked(commands.importEjFiles)).toHaveBeenCalled();
    });
    expect(result.current.ejImport.pending).toBe(true);
    expect(vi.mocked(commands.importEjFiles)).toHaveBeenCalledWith([
      { filename: "EJ260321_0001.TXT", file_bytes: [1, 2, 3] },
    ]);
    expect(blocks()).toBe(true);
    expect(blocksUnload()).toBe(true);
    expect(getWindowCloseGuardKinds()).toEqual(["ej-import"]);
    expect(result.current.isBlocking).toBe(true);

    resolveEj({ status: "ok", data: ejResult });
    await waitFor(() => {
      expect(result.current.ejImport.result).toEqual(ejResult);
    });
    expect(blocks()).toBe(false);
    expect(blocksUnload()).toBe(false);
    expect(getWindowCloseGuardKinds()).toEqual([]);
    expect(result.current.isBlocking).toBe(false);
  });
  it("U6 REQ-401 / UI-07-D17（Final round 1 #4）: 手で選ぶ EJ の再試行が失敗しても、前に成功した結果を保ち、error を別に出す", async () => {
    const first = {
      inserted_count: 2,
      already_count: 0,
      conflict_count: 0,
      conflicts: [],
      held_count: 0,
      unreadable_files: [],
      gaps: [{ machine_prefix: "0001", from_no: "000106", to_no: "000106" }],
    };
    vi.mocked(commands.importEjFiles)
      .mockResolvedValueOnce({ status: "ok", data: first })
      .mockResolvedValueOnce({
        status: "error",
        error: {
          kind: "internal",
          message: "保存できませんでした",
          field: null,
          error_id: null,
          stocktake_recovery: null,
        },
      });
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
    });
    const { result } = renderHook(() => useDailyReportImportFlow(), {
      wrapper: makeWrapper(queryClient),
    });
    // 末尾の一括のやり直しのために先に読む（読取りは手で選んだ結果を消すので、EJ の前に済ませる）
    vi.mocked(commands.scanRegisterSd).mockResolvedValueOnce({
      status: "ok",
      data: {
        scan: {
          volume_label: "E:",
          scanned_from: "2026-02-20",
          candidates: [],
          skipped_unknown_count: 0,
          z004_new_count: 0,
          z004_unreadable_count: 0,
          z004_unresolved: [],
          tidy_failure: null,
          ej: { new_count: 0, held_count: 0, conflict_count: 0, unreadable_file_count: 1 },
        },
        scan_token: "scan-token",
        plu_snapshot: { kind: "unchanged" },
      },
    });
    act(() => {
      result.current.scanSd();
    });
    await waitFor(() => {
      expect(result.current.state.status).toBe("sd_list");
    });
    mockOpen.mockResolvedValueOnce(["C:\\tmp\\EJ260321_0001.TXT"]);
    await act(async () => {
      await result.current.chooseEjFiles();
    });
    await waitFor(() => {
      expect(result.current.ejImport.result).toEqual(first);
    });
    mockOpen.mockResolvedValueOnce(["C:\\tmp\\EJ260321_0002.TXT"]);
    await act(async () => {
      await result.current.chooseEjFiles();
    });
    await waitFor(() => {
      expect(result.current.ejImport.error).not.toBeNull();
    });
    expect(result.current.ejImport.pending).toBe(false);
    expect(result.current.ejImport.result).toEqual(first);

    // closure round 2 #6: 一括のやり直しは、手で選んだ結果と error を消す（前の一括の結果に付いた値を次の結果に出さない）
    vi.mocked(commands.commitRegisterSdBulkImport).mockResolvedValueOnce({
      status: "ok",
      data: { z004_new_count: 0, retry: null, committed_z004_hashes: [], items: [] },
    });
    act(() => {
      result.current.bulkImport();
    });
    await waitFor(() => {
      expect(result.current.state.status).toBe("bulk_result");
    });
    expect(result.current.ejImport.result).toBeNull();
    expect(result.current.ejImport.error).toBeNull();
  });

  it("U2 REQ-401 / UI-07-D17 / UI-USW-D5（closure round 2 #6）: 手で選んだ EJ の読込みが失敗したら、待ちと close の止めを解き、取り込まない", async () => {
    mockReadFile.mockRejectedValueOnce(new Error("合成の読込みの失敗"));
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
    });
    const { result } = renderHook(() => useDailyReportImportFlow(), {
      wrapper: makeWrapper(queryClient),
    });
    mockOpen.mockResolvedValueOnce(["C:\\tmp\\EJ260321_0001.TXT"]);
    await act(async () => {
      await result.current.chooseEjFiles();
    });
    expect(result.current.ejImport.error).toBe("EJ のファイルの選択または読み取りに失敗しました");
    expect(result.current.ejImport.pending).toBe(false);
    expect(result.current.isBlocking).toBe(false);
    expect(getWindowCloseGuardKinds()).toEqual([]);
    expect(vi.mocked(commands.importEjFiles)).not.toHaveBeenCalled();
  });

  it("U2 REQ-401 / UI-07-D17 / UI-USW-D5（Final round 1 #5）: 手で選んだ EJ の読込みの待ちから止め、unmount の後は importEjFiles を呼ばない", async () => {
    let resolveRead!: (value: Uint8Array) => void;
    mockReadFile.mockReturnValueOnce(
      new Promise((resolve) => {
        resolveRead = resolve;
      }),
    );
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
    });
    const { result, unmount } = renderHook(() => useDailyReportImportFlow(), {
      wrapper: makeWrapper(queryClient),
    });
    mockOpen.mockResolvedValueOnce(["C:\\tmp\\EJ260321_0001.TXT"]);
    let choosing!: Promise<void>;
    act(() => {
      choosing = result.current.chooseEjFiles();
    });
    await waitFor(() => {
      expect(result.current.ejImport.pending).toBe(true);
    });
    expect(result.current.isBlocking).toBe(true);
    expect(getWindowCloseGuardKinds()).toEqual(["ej-import"]);
    const blocker = mockUseBlocker.mock.calls[
      mockUseBlocker.mock.calls.length - 1
    ][0] as unknown as {
      shouldBlockFn: () => boolean;
      enableBeforeUnload: () => boolean;
    };
    expect(blocker.shouldBlockFn()).toBe(true);
    expect(blocker.enableBeforeUnload()).toBe(true);
    unmount();
    expect(getWindowCloseGuardKinds()).toEqual([]);
    resolveRead(new Uint8Array([1, 2, 3]));
    await act(async () => {
      await choosing;
    });
    expect(vi.mocked(commands.importEjFiles)).not.toHaveBeenCalled();
  });

  it("I2・G1 REQ-908 / D-052 C27: 手で選ぶ EJ の成功は控えの prefix だけを無効にし、日報の画面に成功の toast を出さない", async () => {
    const ejResult = {
      inserted_count: 1,
      already_count: 0,
      conflict_count: 0,
      conflicts: [],
      held_count: 0,
      unreadable_files: [],
      gaps: [],
    };
    vi.mocked(commands.importEjFiles).mockResolvedValueOnce({ status: "ok", data: ejResult });
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
    });
    const invalidateSpy = vi.spyOn(queryClient, "invalidateQueries");
    const { result } = renderHook(() => useDailyReportImportFlow(), {
      wrapper: makeWrapper(queryClient),
    });
    mockOpen.mockResolvedValueOnce(["C:\\tmp\\EJ260321_0001.TXT"]);
    await act(async () => {
      await result.current.chooseEjFiles();
    });
    expect(result.current.ejImport.result).toEqual(ejResult);
    expectExactInvalidations(invalidateSpy.mock.calls, d052InvalidationOracle.ejImport());
    expect(mockToast.success).not.toHaveBeenCalled();
  });
});

// sd_unresolved（55 UI-07-D17、45 §45.6c）: 回答は file の hash ごとに送り、読み直すと前の読取りの選択を残さない
describe("sd_unresolved REQ-401 useDailyReportImportFlow", () => {
  const candidate = (code: string) => ({ product_code: code, name: code, instore_code: null });
  const rows = [
    {
      line_no: 8,
      normalized_jan: "4900000091011",
      quantity: 1,
      amount: 500,
      candidates: [candidate("RED"), candidate("BLUE")],
    },
  ];
  function scanResponse(token: string) {
    return {
      status: "ok" as const,
      data: {
        scan: {
          volume_label: "E:",
          scanned_from: "2026-02-20",
          candidates: [],
          skipped_unknown_count: 0,
          z004_new_count: 2,
          z004_unreadable_count: 0,
          z004_unresolved: [
            { file_hash: "h10", sd_relative_path: "a", settlement_date: "2026-03-10", rows },
            { file_hash: "h11", sd_relative_path: "b", settlement_date: "2026-03-11", rows },
          ],
          tidy_failure: null,
          ej: null,
        },
        scan_token: token,
        plu_snapshot: { kind: "unchanged" as const },
      },
    };
  }

  it("sd_unresolved REQ-401: bulk sends the answers per file hash and a new reading starts without the old choices", async () => {
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
    });
    const { result } = renderHook(() => useDailyReportImportFlow(), {
      wrapper: makeWrapper(queryClient),
    });
    vi.mocked(commands.scanRegisterSd).mockResolvedValueOnce(scanResponse("scan-1"));
    act(() => {
      result.current.scanSd();
    });
    await waitFor(() => {
      expect(result.current.state.status).toBe("sd_list");
    });
    act(() => {
      result.current.answerSdRow("h10", 8, { kind: "product", productCode: "BLUE" });
      result.current.answerSdRow("h11", 8, { kind: "undecidable" });
    });
    vi.mocked(commands.commitRegisterSdBulkImport).mockResolvedValueOnce({
      status: "ok",
      data: { z004_new_count: 0, retry: null, committed_z004_hashes: ["h10", "h11"], items: [] },
    });
    act(() => {
      result.current.bulkImport();
    });
    await waitFor(() => {
      expect(result.current.state.status).toBe("bulk_result");
    });
    expect(commands.commitRegisterSdBulkImport).toHaveBeenCalledWith("scan-1", [
      { file_hash: "h10", answers: [{ line_no: 8, product_code: "BLUE" }] },
      { file_hash: "h11", answers: [{ line_no: 8, undecidable: true }] },
    ]);

    vi.mocked(commands.scanRegisterSd).mockResolvedValueOnce(scanResponse("scan-2"));
    act(() => {
      result.current.scanSd();
    });
    await waitFor(() => {
      expect(result.current.state).toMatchObject({ status: "sd_list", scanToken: "scan-2" });
    });
    const state = result.current.state;
    if (state.status !== "sd_list") throw new Error("not sd_list");
    expect(state.scan.z004_answers).toEqual({});
    expect(state.scan.z004_unresolved.map((file) => file.file_hash)).toEqual(["h10", "h11"]);
  });
});

// wire_roundtrip（D-052）: 回答つきの一括取込みの後も C26 の query を古くしない
describe("wire_roundtrip REQ-401 useDailyReportImportFlow", () => {
  it("wire_roundtrip REQ-401: a bulk import with answers keeps the C26 set", async () => {
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
    });
    const invalidateSpy = vi.spyOn(queryClient, "invalidateQueries");
    const { result } = renderHook(() => useDailyReportImportFlow(), {
      wrapper: makeWrapper(queryClient),
    });
    vi.mocked(commands.scanRegisterSd).mockResolvedValueOnce({
      status: "ok",
      data: {
        scan: {
          volume_label: "E:",
          scanned_from: "2026-02-20",
          candidates: [],
          skipped_unknown_count: 0,
          z004_new_count: 1,
          z004_unreadable_count: 0,
          z004_unresolved: [
            {
              file_hash: "h10",
              sd_relative_path: "a",
              settlement_date: "2026-03-10",
              rows: [
                {
                  line_no: 8,
                  normalized_jan: "4900000091011",
                  quantity: 1,
                  amount: 500,
                  candidates: [
                    { product_code: "0012", name: "合成 赤", instore_code: null },
                    { product_code: "0013", name: "合成 青", instore_code: null },
                  ],
                },
              ],
            },
          ],
          tidy_failure: null,
          ej: null,
        },
        scan_token: "scan-token",
        plu_snapshot: { kind: "unchanged" },
      },
    });
    act(() => {
      result.current.scanSd();
    });
    await waitFor(() => {
      expect(result.current.state.status).toBe("sd_list");
    });
    act(() => {
      result.current.answerSdRow("h10", 8, { kind: "product", productCode: "0012" });
    });
    invalidateSpy.mockClear();
    vi.mocked(commands.commitRegisterSdBulkImport).mockResolvedValueOnce({
      status: "ok",
      data: { z004_new_count: 0, retry: null, committed_z004_hashes: ["h10"], items: [] },
    });
    act(() => {
      result.current.bulkImport();
    });
    await waitFor(() => {
      expect(result.current.state.status).toBe("bulk_result");
    });
    expect(commands.commitRegisterSdBulkImport).toHaveBeenCalledWith("scan-token", [
      { file_hash: "h10", answers: [{ line_no: 8, product_code: "0012" }] },
    ]);
    expectExactInvalidations(invalidateSpy.mock.calls, d052InvalidationOracle.sdBulkImport());
  });
});
