import { describe, expect, it } from "vitest";
import type {
  DailyReportImportResult,
  DailyReportPreviewData,
  RegisterSdBulkResponse,
} from "@/lib/bindings";
import { CMD_ERROR_KIND, InvokeError } from "@/lib/invoke";
import { canBulkImport } from "./components/SdBulkImport";
import { dailyReportImportReducer } from "./reducer";
import type { DailyReportImportState, DailyReportSdOrigin, DailyReportSdScanView } from "./types";

const preview = {} as DailyReportPreviewData;
const result = {} as DailyReportImportResult;
const error = new InvokeError(
  {
    kind: CMD_ERROR_KIND.INTERNAL,
    message: "取込みに失敗しました",
    field: null,
    error_id: null,
    stocktake_recovery: null,
  },
  { source: "commands", cmd: "commit_daily_report_import" },
);

describe("dailyReportImportReducer REQ-401", () => {
  it("test_daily_report_ui_req401_preview_to_importing_carries_snapshot", () => {
    const state: DailyReportImportState = {
      status: "preview",
      preview,
      previewToken: "token",
      filenames: ["Z001.csv", "Z002.csv", "Z005.csv"],
    };

    const next = dailyReportImportReducer(state, {
      type: "confirm_import",
      additionalImportConfirmed: true,
    });

    expect(next).toEqual({
      status: "importing",
      preview,
      previewToken: "token",
      additionalImportConfirmed: true,
      filenames: ["Z001.csv", "Z002.csv", "Z005.csv"],
    });
  });

  it("test_daily_report_ui_req401_import_failed_recovers_to_preview", () => {
    const state: DailyReportImportState = {
      status: "importing",
      preview,
      previewToken: "token",
      additionalImportConfirmed: false,
      filenames: ["Z001.csv", "Z002.csv", "Z005.csv"],
    };

    const failed = dailyReportImportReducer(state, {
      type: "import_failed",
      error,
      recoverTo: "preview",
    });
    const recovered = dailyReportImportReducer(failed, { type: "dismiss_error" });

    expect(recovered.status).toBe("preview");
    if (recovered.status === "preview") {
      expect(recovered.preview).toBe(preview);
      expect(recovered.previewToken).toBe("token");
    }
  });

  it("test_daily_report_ui_req401_result_rollback_returns_idle", () => {
    const state: DailyReportImportState = {
      status: "result",
      result,
      reportDate: "2026-03-21",
      filenames: ["Z001.CSV", "Z002.CSV", "Z005.CSV"],
    };
    expect(dailyReportImportReducer(state, { type: "rollback_succeeded" })).toEqual({
      status: "idle",
    });
  });

  it("test_daily_report_ui_req401_invalid_actions_keep_current_state", () => {
    const idle: DailyReportImportState = { status: "idle" };
    expect(
      dailyReportImportReducer(idle, {
        type: "confirm_import",
        additionalImportConfirmed: false,
      }),
    ).toBe(idle);

    const previewState: DailyReportImportState = {
      status: "preview",
      preview,
      previewToken: "token",
      filenames: ["Z001.csv", "Z002.csv", "Z005.csv"],
    };
    expect(
      dailyReportImportReducer(previewState, {
        type: "rollback_succeeded",
      }),
    ).toBe(previewState);
  });
});

// UI-07-D15 (4)〜(6)（D-111）: SD から来たことの持ち越しと一覧へ戻る遷移
const scan: DailyReportSdScanView = {
  plu_snapshot: { kind: "unchanged" },
  volume_label: "E:",
  scanned_from: "2026-02-20",
  skipped_unknown_count: 0,
  z004_new_count: 0,
  z004_unreadable_count: 0,
  z004_unresolved: [],
  z004_answers: {},
  bulk_retry: null,
  tidy_failure: null,
  ej: null,
  candidates: [
    {
      candidate_key: "key-a",
      path_date: "2026-03-21",
      report_date: "2026-03-21",
      source_filenames: ["Z001_21 .CSV", "Z002_21 .CSV", "Z005_21 .CSV"],
      settlement_no: 101,
      status: "NotImported",
      unreadable_reason: null,
    },
    {
      candidate_key: "key-b",
      path_date: "2026-03-21",
      report_date: "2026-03-21",
      source_filenames: ["Z001_21A.CSV", "Z002_21A.CSV", "Z005_21A.CSV"],
      settlement_no: 101,
      status: "NotImported",
      unreadable_reason: null,
    },
  ],
};
const origin: DailyReportSdOrigin = { scan, scanToken: "scan-token", candidateKey: "key-a" };
const sdList: DailyReportImportState = { status: "sd_list", scan, scanToken: "scan-token" };

describe("dailyReportImportReducer UI-07-D15 REQ-401", () => {
  it("REQ-401 / UI-07-D15 (5): scanning → sd_list → parsing → preview carries the SD origin", () => {
    const scanning = dailyReportImportReducer({ status: "idle" }, { type: "scan_started" });
    expect(scanning).toEqual({ status: "scanning" });
    const listed = dailyReportImportReducer(scanning, {
      type: "scan_succeeded",
      scan,
      scanToken: "scan-token",
    });
    expect(listed).toEqual(sdList);
    const parsing = dailyReportImportReducer(listed, {
      type: "sd_candidate_selected",
      candidateKey: "key-a",
      filenames: scan.candidates[0].source_filenames,
    });
    expect(parsing).toEqual({
      status: "parsing",
      filenames: scan.candidates[0].source_filenames,
      sdOrigin: origin,
    });
    const previewed = dailyReportImportReducer(parsing, {
      type: "parse_succeeded",
      preview,
      previewToken: "token",
    });
    expect(previewed).toMatchObject({ status: "preview", sdOrigin: origin });
    expect(dailyReportImportReducer(scanning, { type: "scan_failed" })).toEqual({ status: "idle" });
  });

  it("REQ-401 / UI-07-D15 (5): SD parse failure recovers to the same list; manual failure to idle", () => {
    const failed = dailyReportImportReducer(
      { status: "parsing", filenames: [], sdOrigin: origin },
      { type: "parse_failed", error },
    );
    expect(failed).toMatchObject({ status: "error", recoverTo: "sd_list", previousState: sdList });
    expect(dailyReportImportReducer(failed, { type: "dismiss_error" })).toEqual(sdList);

    const manual = dailyReportImportReducer(
      { status: "parsing", filenames: [] },
      { type: "parse_failed", error },
    );
    expect(manual).toMatchObject({ status: "error", recoverTo: "idle" });
    expect(dailyReportImportReducer(manual, { type: "dismiss_error" })).toEqual({ status: "idle" });
  });

  it("REQ-401 / UI-07-D15 (4) / BIZ-08-D5: copy failure keeps the SD origin and reselect returns to the list", () => {
    const importing = dailyReportImportReducer(
      { status: "preview", preview, previewToken: "token", filenames: [], sdOrigin: origin },
      { type: "confirm_import", additionalImportConfirmed: false },
    );
    const failed = dailyReportImportReducer(importing, {
      type: "import_failed",
      error,
      recoverTo: "preview",
    });
    const recovered = dailyReportImportReducer(failed, { type: "dismiss_error" });
    expect(recovered).toMatchObject({ status: "preview", previewToken: "token", sdOrigin: origin });
    expect(dailyReportImportReducer(recovered, { type: "back_to_sd_list" })).toEqual(sdList);

    const manualPreview: DailyReportImportState = {
      status: "preview",
      preview,
      previewToken: "token",
      filenames: [],
    };
    expect(dailyReportImportReducer(manualPreview, { type: "back_to_sd_list" })).toBe(
      manualPreview,
    );
    expect(dailyReportImportReducer(manualPreview, { type: "select_files", filenames: [] })).toBe(
      manualPreview,
    );
  });

  it("REQ-401 / UI-07-D15 (6): result returns to the same list with only the imported row replaced", () => {
    const resultState = dailyReportImportReducer(
      {
        status: "importing",
        preview,
        previewToken: "token",
        additionalImportConfirmed: false,
        filenames: [],
        sdOrigin: origin,
      },
      { type: "import_succeeded", result, reportDate: "2026-03-21" },
    );
    expect(resultState).toMatchObject({ status: "result", sdOrigin: origin });
    const back = dailyReportImportReducer(resultState, { type: "back_to_sd_list" });
    expect(back.status).toBe("sd_list");
    if (back.status === "sd_list") {
      expect(back.scanToken).toBe("scan-token");
      expect(back.scan.candidates.map((candidate) => candidate.status)).toEqual([
        "Imported",
        "NotImported",
      ]);
    }
    expect(dailyReportImportReducer(resultState, { type: "rollback_succeeded" })).toEqual({
      status: "idle",
    });
    const manualResult: DailyReportImportState = {
      status: "result",
      result,
      reportDate: "2026-03-21",
      filenames: [],
    };
    expect(dailyReportImportReducer(manualResult, { type: "back_to_sd_list" })).toBe(manualResult);
  });

  it("REQ-401 U1 / UI-07-D17 (B)（K3）: bulk_succeeded replaces z004_new_count with the recounted value, so a Z004-only scan is no longer importable", () => {
    const z004Only: DailyReportSdScanView = {
      ...scan,
      candidates: scan.candidates.map((candidate) => ({ ...candidate, status: "Imported" })),
      z004_new_count: 2,
    };
    expect(canBulkImport(z004Only)).toBe(true);
    const folded = dailyReportImportReducer(
      dailyReportImportReducer(
        { status: "sd_list", scan: z004Only, scanToken: "scan-token" },
        { type: "bulk_started" },
      ),
      {
        type: "bulk_succeeded",
        response: { items: [], z004_new_count: 0, retry: null, committed_z004_hashes: [] },
      },
    );
    if (folded.status !== "bulk_result") throw new Error("not bulk_result");
    expect(folded.scan.z004_new_count).toBe(0);
    expect(canBulkImport(folded.scan)).toBe(false);
  });

  it("REQ-401 / UI-07-D17（closure round 2 #1）: bulk_succeeded folds the response into the same scan, and the next bulk accumulates", () => {
    const withEj: DailyReportSdScanView = {
      ...scan,
      ej: { new_count: 4, held_count: 0, conflict_count: 0, unreadable_file_count: 1 },
    };
    const bulk = (from: DailyReportImportState, items: RegisterSdBulkResponse["items"]) =>
      dailyReportImportReducer(dailyReportImportReducer(from, { type: "bulk_started" }), {
        type: "bulk_succeeded",
        response: { items, z004_new_count: 0, retry: null, committed_z004_hashes: [] },
      });
    const daily = (key: string): RegisterSdBulkResponse["items"][number]["source"] => ({
      type: "DailyReport",
      candidate_key: key,
      report_date: "2026-03-21",
    });
    const imported = { ...result, type: "ImportedDailyReport" as const };
    const failed = { type: "Failed" as const, kind: "internal" as const, message: "合成の失敗" };

    // 1 回目: key-a だけが入り、EJ は止まった → EJ の数は scan の時のまま（何も入っていない）
    const first = bulk({ status: "sd_list", scan: withEj, scanToken: "scan-token" }, [
      { source: daily("key-a"), outcome: imported },
      { source: daily("key-b"), outcome: failed },
      { source: { type: "Ej" }, outcome: { type: "NotAttempted" } },
    ]);
    if (first.status !== "bulk_result") throw new Error("not bulk_result");
    expect(first.scanToken).toBe("scan-token");
    expect(first.scan.candidates.map((candidate) => candidate.status)).toEqual([
      "Imported",
      "NotImported",
    ]);
    expect(first.scan.ej).toEqual(withEj.ej);

    // 2 回目: key-a は「取込み済み」で飛ばされ、key-b と EJ が入る → key-a の印は残り、EJ は結果の数（新しい控えは 0）
    const second = bulk(first, [
      { source: daily("key-a"), outcome: { type: "Skipped", message: "取込み済みです" } },
      { source: daily("key-b"), outcome: imported },
      {
        source: { type: "Ej" },
        outcome: {
          type: "ImportedEj",
          inserted_count: 4,
          already_count: 0,
          conflict_count: 2,
          conflicts: [],
          held_count: 1,
          unreadable_files: ["EJ260320.TXT", "EJ260321.TXT"],
          gaps: [],
        },
      },
    ]);
    if (second.status !== "bulk_result") throw new Error("not bulk_result");
    expect(second.scan.candidates.map((candidate) => candidate.status)).toEqual([
      "Imported",
      "Imported",
    ]);
    expect(second.scan.ej).toEqual({
      new_count: 0,
      held_count: 1,
      conflict_count: 2,
      unreadable_file_count: 2,
    });
    // 個別の preview へは畳んだ scan のまま進む
    expect(
      dailyReportImportReducer(second, {
        type: "sd_candidate_selected",
        candidateKey: "key-b",
        filenames: [],
      }),
    ).toMatchObject({ status: "parsing", sdOrigin: { scan: second.scan } });
  });
});

// sd_unresolved（55 UI-07-D17、37 §37.10）: 確定した Z004 は答える対象から外し、読取りが見つからない応答は一覧（読み直し）へ戻す
describe("sd_unresolved REQ-401 reducer", () => {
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
  const withFiles: DailyReportSdScanView = {
    ...scan,
    z004_unresolved: [
      { file_hash: "h10", sd_relative_path: "a", settlement_date: "2026-03-10", rows },
      { file_hash: "h11", sd_relative_path: "b", settlement_date: "2026-03-11", rows },
    ],
    z004_answers: {
      h10: { 8: { kind: "undecidable" } },
      h11: { 8: { kind: "product", productCode: "RED" } },
    },
  };

  it("sd_unresolved REQ-401: pressing again does not ask again for the committed file", () => {
    const folded = dailyReportImportReducer(
      { status: "bulk_importing", scan: withFiles, scanToken: "scan-token" },
      {
        type: "bulk_succeeded",
        response: {
          items: [],
          z004_new_count: 1,
          retry: "press_again",
          committed_z004_hashes: ["h10"],
        },
      },
    );
    if (folded.status !== "bulk_result") throw new Error("not bulk_result");
    expect(folded.scan.z004_unresolved.map((file) => file.file_hash)).toEqual(["h11"]);
    expect(folded.scan.z004_answers).toEqual({
      h11: { 8: { kind: "product", productCode: "RED" } },
    });
  });

  it("sd_unresolved REQ-401 (Final P2-3): reread stays after a daily report's own confirmation until a new scan succeeds", () => {
    // 日報が 1 件ずつの確認になり、続く Z004 が候補の変化で止まった（reread）
    const response = {
      items: [
        {
          source: {
            type: "DailyReport" as const,
            candidate_key: "key-a",
            report_date: "2026-03-21",
          },
          outcome: { type: "NeedsIndividualConfirmation" as const },
        },
        {
          source: {
            type: "Z004" as const,
            sd_relative_path: "b",
            settlement_date: "2026-03-11",
          },
          outcome: {
            type: "Failed" as const,
            kind: "import_error" as const,
            message: "商品の登録が読み込みの後に変わりました。",
          },
        },
      ],
      z004_new_count: 2,
      retry: "reread" as const,
      committed_z004_hashes: [],
    };
    let state: DailyReportImportState = dailyReportImportReducer(
      { status: "bulk_importing", scan: withFiles, scanToken: "scan-token" },
      { type: "bulk_succeeded", response },
    );
    // 日報の「確認する」→ preview → 一覧へ戻る
    state = dailyReportImportReducer(state, {
      type: "sd_candidate_selected",
      candidateKey: "key-a",
      filenames: [],
    });
    state = dailyReportImportReducer(state, {
      type: "parse_succeeded",
      preview: {} as never,
      previewToken: "preview-token",
    });
    state = dailyReportImportReducer(state, { type: "back_to_sd_list" });
    if (state.status !== "sd_list") throw new Error(state.status);
    expect(state.scanToken).toBe("scan-token");
    expect(state.scan.bulk_retry).toBe("reread");

    // 新しい読取りが成功すると消える
    state = dailyReportImportReducer(state, { type: "scan_started" });
    state = dailyReportImportReducer(state, {
      type: "scan_succeeded",
      scan: { ...scan, bulk_retry: null },
      scanToken: "new-token",
    });
    if (state.status !== "sd_list") throw new Error(state.status);
    expect(state.scan.bulk_retry).toBeNull();
  });

  it("sd_unresolved REQ-401: choosing in one file does not touch the other file", () => {
    const next = dailyReportImportReducer(
      { status: "sd_list", scan: { ...withFiles, z004_answers: {} }, scanToken: "scan-token" },
      { type: "sd_answer", fileHash: "h11", lineNo: 8, choice: { kind: "undecidable" } },
    );
    if (next.status !== "sd_list") throw new Error("not sd_list");
    expect(next.scan.z004_answers).toEqual({ h11: { 8: { kind: "undecidable" } } });
  });

  it("sd_unresolved REQ-401: a missing scan after restart goes back to the list where the SD is read again", () => {
    const error = new InvokeError(
      {
        kind: "import_error",
        message: "SD を読んでから時間がたちました。もう一度 SD を読んでください。",
        field: null,
        error_id: null,
        stocktake_recovery: null,
      },
      { source: "commands", cmd: "commit_register_sd_bulk_import" },
    );
    const next = dailyReportImportReducer(
      { status: "bulk_importing", scan: withFiles, scanToken: "scan-token" },
      { type: "bulk_failed", error },
    );
    expect(next).toMatchObject({ status: "error", recoverTo: "sd_list" });
  });
});
