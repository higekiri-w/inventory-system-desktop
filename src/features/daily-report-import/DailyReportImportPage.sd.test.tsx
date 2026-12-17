// REQ-401 / UI-07-D15（D-111）: SD から読む画面。固定の文は 55 UI-07-D15・37 §37.9・45 §45.6b・§45.7 から写す
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactNode } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  commands,
  type CmdError,
  type DailyReportPreviewData,
  type DailyReportSdCandidate,
  type DailyReportSdScan,
  type PluRegisterSnapshotRefresh,
  type RegisterSdBulkItemDto,
} from "@/lib/bindings";
import { open } from "@tauri-apps/plugin-dialog";
import { d052InvalidationOracle, expectExactInvalidations } from "@/test/invalidation-oracle";
import { DailyReportImportPage } from "./DailyReportImportPage";

vi.mock("@tanstack/react-router", () => ({
  useBlocker: vi.fn(),
  Link: ({ children, to }: { children: ReactNode; to: string }) => <a href={to}>{children}</a>,
}));

vi.mock("sonner", () => ({
  toast: { error: vi.fn(), success: vi.fn() },
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("@tauri-apps/plugin-fs", () => ({ readFile: vi.fn() }));

vi.mock("@/lib/bindings", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/lib/bindings")>();
  return {
    ...actual,
    commands: {
      scanRegisterSd: vi.fn(),
      parseAndValidateDailyReportFromSd: vi.fn(),
      parseAndValidateDailyReport: vi.fn(),
      commitDailyReportImport: vi.fn(),
      rollbackDailyReportImport: vi.fn(),
      commitRegisterSdBulkImport: vi.fn(),
      importEjFiles: vi.fn(),
    },
  };
});

const mockOpen = vi.mocked(open);
const mockScan = vi.mocked(commands.scanRegisterSd);
const mockFromSd = vi.mocked(commands.parseAndValidateDailyReportFromSd);
const mockCommit = vi.mocked(commands.commitDailyReportImport);
const mockBulk = vi.mocked(commands.commitRegisterSdBulkImport);

// UI-07-D15 (2)（D-149 の (b) の版）
const READ_DONE = "読み終わりました。SD はレジに戻してください（次の精算に要ります）。";
const SCANNING = "SD を読んでいます…終わるまで SD を抜かないでください";
// UI-07-D15 (7)（D-149、closure 748 の P3-B で SdWrite に「同じ表示が続くときは」を足した）
const TIDY_FAILURE_TEXT = {
  SdWrite:
    "取り込んだ分を SD の中で片付けられませんでした。SD の横のつまみが「LOCK」の側になっていないか確かめ、SD を差し直してから、もう一度「SD から読む」を押してください。同じ表示が続くときは、管理者に伝えてください。片付けができなくても、取込みとレジの精算には差し支えありません。",
  PcCopy:
    "取り込んだ分の控えを PC に保存できなかったため、SD の中の片付けをしませんでした。PC の空き容量が足りているか確かめてから、もう一度「SD から読む」を押してください。同じ表示が続くときは、管理者に伝えてください。取込みとレジの精算には差し支えありません。",
  Other:
    "取り込んだ分を SD の中で片付けられませんでした。もう一度「SD から読む」を押しても同じ表示なら、管理者に伝えてください。取込みとレジの精算には差し支えありません。",
} as const;

function candidate(
  key: string,
  status: DailyReportSdCandidate["status"],
  day = "21",
  settlementNo: number | null = 101,
): DailyReportSdCandidate {
  return {
    candidate_key: key,
    path_date: `2026-03-${day}`,
    report_date: `2026-03-${day}`,
    source_filenames: [`Z001_${key}.CSV`, `Z002_${key}.CSV`, `Z005_${key}.CSV`],
    settlement_no: settlementNo,
    status,
    unreadable_reason: null,
  };
}

function makeScan(
  candidates: DailyReportSdCandidate[],
  skipped = 0,
  tidyFailure: DailyReportSdScan["tidy_failure"] = null,
): DailyReportSdScan {
  return {
    volume_label: "E:",
    scanned_from: "2026-02-20",
    candidates,
    skipped_unknown_count: skipped,
    z004_new_count: 0,
    z004_unreadable_count: 0,
    z004_unresolved: [],
    tidy_failure: tidyFailure,
    ej: null,
  };
}

function makePreview(): DailyReportPreviewData {
  return {
    file_info: {
      report_date: "2026-03-21",
      bundle_hash: "a".repeat(64),
      source_files: [
        { source: "Z001", filename: "Z001_A.CSV", file_hash: "1".repeat(64), size_bytes: 10 },
        { source: "Z002", filename: "Z002_A.CSV", file_hash: "2".repeat(64), size_bytes: 10 },
        { source: "Z005", filename: "Z005_A.CSV", file_hash: "3".repeat(64), size_bytes: 10 },
      ],
    },
    totals: { gross_amount: 12000, net_amount: 11000 },
    payment_summary: [],
    department_summary: [],
    warnings: [],
    duplicate_check: { status: "NoDuplicate", same_date_imports: [] },
    preview_created_at: "2026-03-21T10:00:00",
  };
}

function cmdError(kind: CmdError["kind"], message: string): { status: "error"; error: CmdError } {
  return {
    status: "error",
    error: { kind, message, field: null, error_id: null, stocktake_recovery: null },
  };
}

function renderPage() {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  return render(
    <QueryClientProvider client={queryClient}>
      <DailyReportImportPage />
    </QueryClientProvider>,
  );
}

async function scanWith(scan: DailyReportSdScan) {
  mockScan.mockResolvedValueOnce({
    status: "ok",
    data: { scan, scan_token: "scan-token", plu_snapshot: { kind: "unchanged" } },
  });
  const user = userEvent.setup();
  renderPage();
  await user.click(screen.getByRole("button", { name: "SD から読む" }));
  await screen.findByText(READ_DONE);
  return user;
}

function row(name: string) {
  const list = screen.getByRole("list", { name: "SD の精算の一覧" });
  const item = within(list)
    .getAllByRole("listitem")
    .find((element) => (element.textContent ?? "").includes(name));
  if (!item) throw new Error(`row not found: ${name}`);
  return item;
}

beforeEach(() => {
  vi.clearAllMocks();
  mockFromSd.mockResolvedValue({
    status: "ok",
    data: { preview_data: makePreview(), preview_token: "preview-token" },
  });
});

describe("DailyReportImportPage SD UI-07-D15 REQ-401", () => {
  it("REQ-401 / UI-07-D15 (3): five states show a Japanese label and an icon, only NotImported has 確認する", async () => {
    await scanWith(
      makeScan([
        candidate("A", "NotImported"),
        candidate("B", "Imported"),
        candidate("C", "SameSettlementImported"),
        candidate("D", "Incomplete"),
        candidate("E", "Unreadable"),
      ]),
    );
    const expected: [string, string][] = [
      ["A", "取り込めます"],
      ["B", "取込み済み"],
      ["C", "同じ精算を取込み済み"],
      ["D", "ファイルがそろっていません"],
      ["E", "読めません"],
    ];
    for (const [key, label] of expected) {
      const item = row(`Z001_${key}.CSV`);
      const badge = within(item).getByText(label);
      expect(badge.querySelector("svg")).not.toBeNull();
      expect(within(item).queryAllByRole("button", { name: "確認する" })).toHaveLength(
        key === "A" ? 1 : 0,
      );
    }
    expect(screen.queryByText("新しい日報はありません")).not.toBeInTheDocument();
  });

  it("REQ-401 / UI-07-D15 (2): shows do-not-remove text while scanning", async () => {
    let resolveScan: (value: Awaited<ReturnType<typeof commands.scanRegisterSd>>) => void = () =>
      undefined;
    mockScan.mockReturnValueOnce(
      new Promise((resolve) => {
        resolveScan = resolve;
      }),
    );
    const user = userEvent.setup();
    renderPage();
    await user.click(screen.getByRole("button", { name: "SD から読む" }));
    const scanning = await screen.findByRole("button", { name: SCANNING });
    expect(scanning).toBeDisabled();
    expect(screen.queryByText(/いつもの取込み/)).not.toBeInTheDocument();
    resolveScan({
      status: "ok",
      data: { scan: makeScan([]), scan_token: "scan-token", plu_snapshot: { kind: "unchanged" } },
    });
    expect(await screen.findByText(READ_DONE)).toBeInTheDocument();
    expect(screen.queryByText(/いつもの取込み/)).not.toBeInTheDocument();
  });

  it.each(["SdWrite", "PcCopy", "Other"] as const)(
    "REQ-401 / UI-07-D15 (7): shows tidy failure text per kind (%s)",
    async (kind) => {
      await scanWith(makeScan([candidate("A", "Imported")], 0, kind));
      const text = screen.getByText(TIDY_FAILURE_TEXT[kind]);
      expect(text.closest('[role="status"]')).not.toBeNull();
      for (const other of Object.values(TIDY_FAILURE_TEXT)) {
        if (other !== TIDY_FAILURE_TEXT[kind]) {
          expect(screen.queryByText(other)).not.toBeInTheDocument();
        }
      }
      // 一覧は出る（片付けの失敗は読取りを止めない）
      expect(row("A")).toHaveTextContent("取込み済み");
    },
  );

  it("REQ-401 / UI-07-D15 (7): shows nothing when tidy_failure is null", async () => {
    await scanWith(makeScan([candidate("A", "Imported")]));
    expect(screen.queryByText(/片付け/)).not.toBeInTheDocument();
  });

  it("REQ-907 / UI-07-D15 (8) / D-183: 照合の結果ごとに、照合した締めの行か古い SD の知らせだけを出し、読み直すと今の結果の行になる", async () => {
    // 55 UI-07-D15 (8) の文（設計正本から独立に写す）
    const SKIPPED_OLDER =
      "この SD では、レジの登録状況（PLU の書出しに使う）を読みませんでした。この SD の精算回数が、前にレジの登録状況を読んだときより小さいためです。前に使った古い SD を読んだのでなければ、管理者に伝えてください。取込みとレジの精算には差し支えありません。";
    const REFRESHED =
      "レジの登録状況（PLU の書出しに使う）を、2026-03-21 17:30 の精算（精算 130）で読みました。";
    const CURRENT =
      "レジの登録状況（PLU の書出しに使う）は、2026-03-21 17:30 の精算（精算 130）で読んであります。";
    const REFRESHED_NO_TIME =
      "レジの登録状況（PLU の書出しに使う）を、精算 131 の締めで読みました。";
    const CURRENT_NO_TIME =
      "レジの登録状況（PLU の書出しに使う）は、精算 131 の締めで読んであります。";
    const ALL = [SKIPPED_OLDER, REFRESHED, CURRENT, REFRESHED_NO_TIME, CURRENT_NO_TIME];
    const settled = { settlement_no: 130, settled_at: "2026-03-21T17:30" };
    const noTime = { settlement_no: 131, settled_at: null };
    // (照合の結果, 出る文 = null は行が出ない)
    const cases: [PluRegisterSnapshotRefresh, string | null][] = [
      [{ kind: "refreshed", ...settled }, REFRESHED],
      [{ kind: "already_current", ...settled }, CURRENT],
      [{ kind: "unchanged" }, null],
      [{ kind: "skipped_older" }, SKIPPED_OLDER],
      [{ kind: "refreshed", ...noTime }, REFRESHED_NO_TIME],
      [{ kind: "already_current", ...noTime }, CURRENT_NO_TIME],
      [{ kind: "unchanged" }, null],
    ];
    const user = userEvent.setup();
    renderPage();

    for (const [plu_snapshot, expected] of cases) {
      mockScan.mockResolvedValueOnce({
        status: "ok",
        data: {
          scan: makeScan([candidate("A", "Imported")]),
          scan_token: "scan-token",
          plu_snapshot,
        },
      });
      await user.click(screen.getByRole("button", { name: "SD から読む" }));
      await waitFor(() => {
        for (const text of ALL) {
          if (text === expected) {
            expect(screen.getByText(text)).toBeInTheDocument();
          } else {
            expect(screen.queryByText(text)).not.toBeInTheDocument();
          }
        }
      });
      if (expected !== null) {
        // 読み終わった文の下の role="status" の 1 行。古い SD の知らせだけが (7) と同じ注意の形（icon つき）
        const line = screen.getByText(expected).closest('[role="status"]');
        expect(line).not.toBeNull();
        expect(line?.querySelector("svg") !== null).toBe(expected === SKIPPED_OLDER);
      }
      // 日報の一覧は照合の結果に関わらず出る
      expect(screen.getByText(READ_DONE)).toBeInTheDocument();
      expect(row("A")).toHaveTextContent("取込み済み");
    }
  });

  it("REQ-401 / UI-07-D15 (3) / UI-07-D19 O3 / TD-592: only a same-settlement row names 精算 {n}, the fix and the records link", async () => {
    const GUIDE = "取り込み直すときは、前の取込みを取り消してから読み直してください。";
    await scanWith(
      makeScan([
        candidate("A", "NotImported", "21", 102),
        candidate("B", "Imported", "21", 103),
        candidate("C", "SameSettlementImported", "21", 101),
        candidate("D", "SameSettlementImported", "20", null),
      ]),
    );
    const same = row("Z001_C.CSV");
    expect(within(same).getByText("精算 101")).toBeInTheDocument();
    expect(within(same).getByText(GUIDE)).toBeInTheDocument();
    expect(within(same).getByRole("link", { name: "日報の取込みの記録を開く" })).toHaveAttribute(
      "href",
      "/csv-import/daily-reports",
    );
    // null は「精算」の文を出さない（案内と link は出す）
    const withoutNo = row("Z001_D.CSV");
    expect(within(withoutNo).queryByText(/精算 /)).not.toBeInTheDocument();
    expect(within(withoutNo).getByText(GUIDE)).toBeInTheDocument();
    expect(
      within(withoutNo).getByRole("link", { name: "日報の取込みの記録を開く" }),
    ).toBeInTheDocument();
    for (const key of ["A", "B"]) {
      const item = row(`Z001_${key}.CSV`);
      expect(within(item).queryByText(/精算 /)).not.toBeInTheDocument();
      expect(within(item).queryByText(GUIDE)).not.toBeInTheDocument();
      expect(within(item).queryByRole("link")).not.toBeInTheDocument();
    }
  });

  it("REQ-401 / UI-07-D15 (3): an unreadable row with a reason shows the reason text, one without shows none", async () => {
    // 37 §37.9 手順 5 から転記した文
    const REASON =
      "Z002の金額列を変換できません。この日の日報は読めません。管理者に知らせてください。";
    await scanWith(
      makeScan([
        { ...candidate("A", "Unreadable"), unreadable_reason: REASON },
        candidate("B", "Unreadable"),
      ]),
    );
    expect(within(row("Z001_A.CSV")).getByText(REASON)).toBeInTheDocument();
    expect(within(row("Z001_B.CSV")).queryByText(REASON)).not.toBeInTheDocument();
  });

  it("REQ-401 / UI-07-D15 (2)(3): read-done text and the summary text follow the state counts", async () => {
    await scanWith(makeScan([candidate("A", "Incomplete"), candidate("B", "Unreadable")]));
    expect(
      screen.getByText(
        "取り込める精算はありません。取り込めない精算が 2 件あります（「ファイルがそろっていません」「読めません」の行）。",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByText("新しい日報はありません")).not.toBeInTheDocument();
  });

  it.each([
    ["no candidates", makeScan([])],
    [
      "only imported",
      makeScan([candidate("A", "Imported"), candidate("B", "SameSettlementImported")]),
    ],
  ])("REQ-401 / UI-07-D15 (3)(c): %s shows 新しい日報はありません", async (_label, scan) => {
    await scanWith(scan);
    expect(screen.getByText("新しい日報はありません")).toBeInTheDocument();
    expect(screen.getByText(READ_DONE)).toBeInTheDocument();
  });

  it("U1 REQ-401 / UI-07-D17（TD-997）: 日報が取込み済みで Z004 だけが新しいとき、一覧の下に取り込める本数が出て「まとめて取り込む」が押せる", async () => {
    await scanWith({ ...makeScan([candidate("A", "Imported")]), z004_new_count: 1 });
    expect(screen.getByText("新しい日報はありません")).toBeInTheDocument();
    expect(screen.getByText("商品別の売上（Z004）: 取り込める売上 1 本")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "まとめて取り込む" })).toBeEnabled();
  });

  it("REQ-401 / UI-07-D15 (3)(a): an importable row hides the summary text even with an unreadable row", async () => {
    await scanWith(makeScan([candidate("A", "NotImported"), candidate("B", "Unreadable")]));
    expect(screen.queryByText(/取り込める精算はありません/)).not.toBeInTheDocument();
    expect(screen.queryByText("新しい日報はありません")).not.toBeInTheDocument();
  });

  it.each([
    [3, true],
    [0, false],
  ])(
    "REQ-401 / UI-07-D15 (3): skipped_unknown_count %d shows the note: %s",
    async (count, shown) => {
      await scanWith(makeScan([candidate("A", "NotImported")], count));
      expect(screen.queryByText("読まなかったファイル 3 件") !== null).toBe(shown);
      expect(screen.queryByText(/読まなかったファイル/) !== null).toBe(shown);
    },
  );

  it("REQ-401 / UI-07-D15 (1): SD not found shows the fixed text and 場所を選ぶ, which scans the chosen folder", async () => {
    mockScan.mockResolvedValueOnce(
      cmdError(
        "import_error",
        "SD が見つかりません。レジの SD をこの PC に差してから、もう一度読んでください。",
      ),
    );
    const user = userEvent.setup();
    renderPage();
    expect(screen.queryByRole("button", { name: "場所を選ぶ" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "SD から読む" }));
    expect(
      await screen.findByText(
        "SD が見つかりません。レジの SD をこの PC に差してから、もう一度読んでください。",
      ),
    ).toBeInTheDocument();

    mockOpen.mockResolvedValueOnce("D:\\SDの写し\\CASIO");
    mockScan.mockResolvedValueOnce({
      status: "ok",
      data: {
        scan: makeScan([candidate("A", "NotImported")]),
        scan_token: "scan-token",
        plu_snapshot: { kind: "unchanged" },
      },
    });
    await user.click(screen.getByRole("button", { name: "場所を選ぶ" }));
    await screen.findByText(READ_DONE);
    expect(mockOpen).toHaveBeenCalledWith({ directory: true });
    expect(mockScan).toHaveBeenLastCalledWith("D:\\SDの写し\\CASIO");
  });

  it("REQ-401 / UI-07-D15 (4): ファイルを選び直す on an SD preview returns to the same list", async () => {
    const user = await scanWith(makeScan([candidate("A", "NotImported")]));
    await user.click(within(row("Z001_A.CSV")).getByRole("button", { name: "確認する" }));
    await screen.findByText("取込み内容");
    expect(mockFromSd).toHaveBeenCalledWith("scan-token", "A");

    await user.click(screen.getByRole("button", { name: "ファイルを選び直す" }));

    expect(await screen.findByText(READ_DONE)).toBeInTheDocument();
    expect(within(row("Z001_A.CSV")).getByText("取り込めます")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "SD から読む" })).toBeInTheDocument();
    expect(mockOpen).not.toHaveBeenCalled();
    expect(mockScan).toHaveBeenCalledTimes(1);
  });

  it.each([
    ["import_error", "SD を読んでから時間がたちました。もう一度 SD を読んでください。"],
    ["validation", "この精算は取り込めません"],
  ] as const)(
    "REQ-401 / UI-07-D15 (5): SD parse failure (%s) shows the message and 戻る returns to the list",
    async (kind, message) => {
      mockFromSd.mockResolvedValueOnce(cmdError(kind, message));
      const user = await scanWith(makeScan([candidate("A", "NotImported")]));
      await user.click(within(row("Z001_A.CSV")).getByRole("button", { name: "確認する" }));
      expect(await screen.findByText(message)).toBeInTheDocument();

      await user.click(screen.getByRole("button", { name: "戻る" }));
      expect(await screen.findByText(READ_DONE)).toBeInTheDocument();

      mockScan.mockResolvedValueOnce({
        status: "ok",
        data: {
          scan: makeScan([candidate("A", "NotImported")]),
          scan_token: "scan-token-2",
          plu_snapshot: { kind: "unchanged" },
        },
      });
      await user.click(screen.getByRole("button", { name: "SD から読む" }));
      await waitFor(() => {
        expect(mockScan).toHaveBeenCalledTimes(2);
      });
    },
  );

  it("REQ-401 / UI-07-D15 (4) / BIZ-08-D5: after a copy failure, 戻る then ファイルを選び直す returns to the list", async () => {
    mockCommit.mockResolvedValueOnce(
      cmdError(
        "internal",
        "SD から読んだファイルの写しを PC に保存できなかったため、取り込みませんでした。PC の空き容量を確かめて、もう一度取り込んでください。",
      ),
    );
    const user = await scanWith(makeScan([candidate("A", "NotImported")]));
    await user.click(within(row("Z001_A.CSV")).getByRole("button", { name: "確認する" }));
    await screen.findByText("取込み内容");
    await user.click(screen.getByRole("button", { name: "取り込む" }));
    expect(
      await screen.findByText(
        /SD から読んだファイルの写しを PC に保存できなかったため、取り込みませんでした。/,
      ),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "戻る" }));
    await screen.findByText("取込み内容");
    await user.click(screen.getByRole("button", { name: "ファイルを選び直す" }));

    expect(await screen.findByText(READ_DONE)).toBeInTheDocument();
    expect(within(row("Z001_A.CSV")).getByText("取り込めます")).toBeInTheDocument();
    expect(mockOpen).not.toHaveBeenCalled();
  });

  it("REQ-401 / UI-07-D16 (a)(c): choosing an undeterminable file on the SD list keeps the scanned list", async () => {
    const user = await scanWith(makeScan([candidate("A", "NotImported")]));
    mockOpen.mockResolvedValueOnce(["C:\\a\\notes.CSV"]);
    await user.click(screen.getByRole("button", { name: "ファイルを選んで取り込む" }));

    expect(
      await screen.findByText("Z001・Z002・Z005 のどれかの名前のファイルを選んでください。"),
    ).toBeInTheDocument();
    expect(screen.getByText(READ_DONE)).toBeInTheDocument();
    expect(within(row("Z001_A.CSV")).getByText("取り込めます")).toBeInTheDocument();
  });

  it("REQ-401 / UI-07-D15 (5) / UI-07-D16 (c): a selection text on the SD list is not carried into the SD preview", async () => {
    const user = await scanWith(makeScan([candidate("A", "NotImported")]));
    mockOpen.mockResolvedValueOnce(["C:\\a\\notes.CSV"]);
    await user.click(screen.getByRole("button", { name: "ファイルを選んで取り込む" }));
    const unknown = "Z001・Z002・Z005 のどれかの名前のファイルを選んでください。";
    expect(await screen.findByText(unknown)).toBeInTheDocument();

    await user.click(within(row("Z001_A.CSV")).getByRole("button", { name: "確認する" }));
    await screen.findByText("取込み内容");
    expect(screen.queryByText(unknown)).not.toBeInTheDocument();
  });

  it("REQ-401 / UI-07-D15 (6): while a rollback is pending, SD の一覧へ戻る is disabled", async () => {
    mockCommit.mockResolvedValueOnce({
      status: "ok",
      data: {
        daily_report_import_id: 7,
        status: "completed",
        report_date: "2026-03-21",
        gross_amount: 12000,
        net_amount: 11000,
        warning_count: 0,
      },
    });
    vi.mocked(commands.rollbackDailyReportImport).mockReturnValueOnce(new Promise(() => undefined));
    const user = await scanWith(makeScan([candidate("A", "NotImported")]));
    await user.click(within(row("Z001_A.CSV")).getByRole("button", { name: "確認する" }));
    await screen.findByText("取込み内容");
    await user.click(screen.getByRole("button", { name: "取り込む" }));
    await screen.findByText("日報取込み完了");
    expect(screen.getByRole("button", { name: "SD の一覧へ戻る" })).toBeEnabled();

    await user.click(screen.getByRole("button", { name: "取り消す" }));
    await user.click(
      within(await screen.findByRole("alertdialog")).getByRole("button", { name: "取り消す" }),
    );

    expect(await screen.findByText("取り消し中…")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "SD の一覧へ戻る" })).toBeDisabled();
    expect(screen.getByText("日報取込み完了")).toBeInTheDocument();
  });

  it("REQ-401 / UI-07-D15 (6): after importing A, SD の一覧へ戻る shows A imported and B still importable without rescanning", async () => {
    mockCommit.mockResolvedValueOnce({
      status: "ok",
      data: {
        daily_report_import_id: 7,
        status: "completed",
        report_date: "2026-03-21",
        gross_amount: 12000,
        net_amount: 11000,
        warning_count: 0,
      },
    });
    const user = await scanWith(
      makeScan([candidate("A", "NotImported"), candidate("B", "NotImported", "20")]),
    );
    await user.click(within(row("Z001_A.CSV")).getByRole("button", { name: "確認する" }));
    await screen.findByText("取込み内容");
    await user.click(screen.getByRole("button", { name: "取り込む" }));
    await screen.findByText("日報取込み完了");

    await user.click(screen.getByRole("button", { name: "SD の一覧へ戻る" }));

    expect(await screen.findByText(READ_DONE)).toBeInTheDocument();
    const a = row("Z001_A.CSV");
    expect(within(a).getByText("取込み済み")).toBeInTheDocument();
    expect(within(a).queryByRole("button", { name: "確認する" })).not.toBeInTheDocument();
    const b = row("Z001_B.CSV");
    expect(within(b).getByText("取り込めます")).toBeInTheDocument();

    await user.click(within(b).getByRole("button", { name: "確認する" }));
    await waitFor(() => {
      expect(mockFromSd).toHaveBeenLastCalledWith("scan-token", "B");
    });
    expect(mockScan).toHaveBeenCalledTimes(1);
  });
  it("U2・U3 REQ-401 / UI-07-D17（Final round 1 #8）: 「まとめて取り込む」の配線（待ちの間のボタンと親タブ、結果の後は一覧なし、応答の後の invalidate）", async () => {
    let resolveBulk!: (
      value: Awaited<ReturnType<typeof commands.commitRegisterSdBulkImport>>,
    ) => void;
    mockBulk.mockReturnValueOnce(
      new Promise((resolve) => {
        resolveBulk = resolve;
      }),
    );
    mockScan.mockResolvedValueOnce({
      status: "ok",
      data: {
        scan: makeScan([candidate("A", "NotImported"), candidate("B", "NotImported", "22")]),
        scan_token: "scan-token",
        plu_snapshot: { kind: "unchanged" },
      },
    });
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
    });
    const invalidateSpy = vi.spyOn(queryClient, "invalidateQueries");
    const onBlockingChange = vi.fn();
    const user = userEvent.setup();
    render(
      <QueryClientProvider client={queryClient}>
        <DailyReportImportPage onBlockingChange={onBlockingChange} />
      </QueryClientProvider>,
    );
    await user.click(screen.getByRole("button", { name: "SD から読む" }));
    await screen.findByText(READ_DONE);
    // SD の読取りの成功の invalidate（D-052-C17）は読取りの分。以下は一括の分だけを見る
    await waitFor(() => {
      expectExactInvalidations(invalidateSpy.mock.calls, d052InvalidationOracle.registerSdScan());
    });
    invalidateSpy.mockClear();
    expect(screen.getByRole("list", { name: "SD の精算の一覧" })).toBeInTheDocument();
    const bulk = screen.getByRole("button", { name: "まとめて取り込む" });
    expect(bulk).toBeEnabled();
    expect(onBlockingChange).toHaveBeenLastCalledWith(false);

    await user.click(bulk);
    expect(mockBulk).toHaveBeenCalledWith("scan-token", []);
    expect(await screen.findByRole("button", { name: "取り込んでいます…" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "SD から読む" })).toBeDisabled();
    expect(onBlockingChange).toHaveBeenLastCalledWith(true);
    expect(invalidateSpy).not.toHaveBeenCalled();

    resolveBulk({
      status: "ok",
      data: {
        z004_new_count: 0,
        retry: "press_again",
        committed_z004_hashes: [],
        items: [
          {
            source: { type: "DailyReport", candidate_key: "A", report_date: "2026-03-21" },
            outcome: {
              type: "ImportedDailyReport",
              daily_report_import_id: 9,
              status: "completed",
              report_date: "2026-03-21",
              gross_amount: 12000,
              net_amount: 11000,
              warning_count: 0,
            },
          },
          {
            source: { type: "DailyReport", candidate_key: "B", report_date: "2026-03-22" },
            outcome: { type: "Failed", kind: "internal", message: "写しを保存できませんでした" },
          },
        ],
      },
    });
    expect(await screen.findByRole("list", { name: "まとめて取り込んだ結果" })).toBeInTheDocument();
    expect(screen.queryByRole("list", { name: "SD の精算の一覧" })).not.toBeInTheDocument();
    await waitFor(() => {
      expect(onBlockingChange).toHaveBeenLastCalledWith(false);
    });
    expect(screen.getByRole("button", { name: "まとめて取り込む" })).toBeEnabled();
    // REQ-908 I2・REQ-401 U5: 一括の成功は C26（C10 の 3 key + 控えの prefix + C8 の重ならない key。UI_TECH_STACK §2.5）を
    // 1 回ずつ（hook が別に csvImportCommit を呼ぶと同じ key が 2 度出て一致しない）
    expectExactInvalidations(invalidateSpy.mock.calls, d052InvalidationOracle.sdBulkImport());
  });

  const IMPORTED_A: RegisterSdBulkItemDto = {
    source: { type: "DailyReport", candidate_key: "A", report_date: "2026-03-21" },
    outcome: {
      type: "ImportedDailyReport",
      daily_report_import_id: 9,
      status: "completed",
      report_date: "2026-03-21",
      gross_amount: 12000,
      net_amount: 11000,
      warning_count: 0,
    },
  };
  const NEEDS_B: RegisterSdBulkItemDto = {
    source: { type: "DailyReport", candidate_key: "B", report_date: "2026-03-21" },
    outcome: { type: "NeedsIndividualConfirmation" },
  };
  const ejItem = (insertedCount: number): RegisterSdBulkItemDto => ({
    source: { type: "Ej" },
    outcome: {
      type: "ImportedEj",
      inserted_count: insertedCount,
      already_count: 0,
      conflict_count: 0,
      conflicts: [],
      held_count: 0,
      unreadable_files: [],
      gaps: [],
    },
  });
  const EJ_NEW_3 = { new_count: 3, held_count: 0, conflict_count: 0, unreadable_file_count: 0 };
  const ejLine = () => screen.getByLabelText("レシートの控え（EJ）");

  it("REQ-401 / UI-07-D17（Final round 1 #2）: 「1 件ずつ確かめてください」の「確認する」は、SD を読み直さずに保持中の scan_token とその行の candidate_key で個別の preview へ進む", async () => {
    mockBulk.mockResolvedValueOnce({
      status: "ok",
      data: {
        z004_new_count: 0,
        retry: null,
        committed_z004_hashes: [],
        items: [IMPORTED_A, NEEDS_B, ejItem(3)],
      },
    });
    const user = await scanWith({
      ...makeScan([candidate("A", "NotImported"), candidate("B", "NotImported", "21", null)]),
      ej: EJ_NEW_3,
    });
    expect(ejLine()).toHaveTextContent("新しい控え 3 件");
    await user.click(screen.getByRole("button", { name: "まとめて取り込む" }));
    const results = await screen.findByRole("list", { name: "まとめて取り込んだ結果" });
    await user.click(within(results).getByRole("button", { name: "確認する" }));
    await waitFor(() => {
      expect(mockFromSd).toHaveBeenCalledWith("scan-token", "B");
    });
    expect(mockScan).toHaveBeenCalledTimes(1);
    await screen.findByText("取込み内容");
    // preview から一覧へ戻ると、一括で入った A は取込み済み（読み直さない）
    await user.click(screen.getByRole("button", { name: "ファイルを選び直す" }));
    expect(within(row("Z001_A.CSV")).getByText("取込み済み")).toBeInTheDocument();
    expect(within(row("Z001_B.CSV")).getByText("取り込めます")).toBeInTheDocument();
    // closure round 2 #1 (a): 一括で入った控えを、戻った一覧が scan の時の「新しい控え 3 件」のまま出さない
    expect(ejLine()).toHaveTextContent("新しい控えはありません");
    expect(ejLine()).not.toHaveTextContent(/新しい控え \d/);
  });

  it("REQ-401 / UI-07-D17（Final round 1 #2、closure round 2 #1 (b)）: 同じ scan で一括を 2 回押した後に戻った一覧でも、1 回目に入った束は取込み済み", async () => {
    mockBulk
      .mockResolvedValueOnce({
        status: "ok",
        data: {
          z004_new_count: 0,
          retry: null,
          committed_z004_hashes: [],
          items: [IMPORTED_A, NEEDS_B, ejItem(3)],
        },
      })
      .mockResolvedValueOnce({
        status: "ok",
        data: {
          z004_new_count: 0,
          retry: null,
          committed_z004_hashes: [],
          items: [
            { source: IMPORTED_A.source, outcome: { type: "Skipped", message: "取込み済みです" } },
            NEEDS_B,
            ejItem(0),
          ],
        },
      });
    const user = await scanWith({
      ...makeScan([candidate("A", "NotImported"), candidate("B", "NotImported", "21", null)]),
      ej: EJ_NEW_3,
    });
    await user.click(screen.getByRole("button", { name: "まとめて取り込む" }));
    await screen.findByText("控え 3 件を取り込みました");
    // 残り（B）があるので、同じ scan でもう一度押せる
    await user.click(screen.getByRole("button", { name: "まとめて取り込む" }));
    const results = await screen.findByRole("list", { name: "まとめて取り込んだ結果" });
    await within(results).findByText("取込み済みです");
    expect(mockBulk).toHaveBeenCalledTimes(2);
    expect(mockBulk).toHaveBeenLastCalledWith("scan-token", []);

    await user.click(within(results).getByRole("button", { name: "確認する" }));
    await screen.findByText("取込み内容");
    await user.click(screen.getByRole("button", { name: "ファイルを選び直す" }));
    const a = row("Z001_A.CSV");
    expect(within(a).getByText("取込み済み")).toBeInTheDocument();
    expect(within(a).queryByRole("button", { name: "確認する" })).not.toBeInTheDocument();
    expect(within(row("Z001_B.CSV")).getByText("取り込めます")).toBeInTheDocument();
    expect(ejLine()).toHaveTextContent("新しい控えはありません");
    expect(mockScan).toHaveBeenCalledTimes(1);
  });

  it("U1 REQ-401 / UI-07-D17（closure round 2 #1）: 日報も控えも全部入った後は、同じ scan の「まとめて取り込む」を押せない", async () => {
    mockBulk.mockResolvedValueOnce({
      status: "ok",
      data: {
        z004_new_count: 0,
        retry: null,
        committed_z004_hashes: [],
        items: [IMPORTED_A, ejItem(3)],
      },
    });
    const user = await scanWith({ ...makeScan([candidate("A", "NotImported")]), ej: EJ_NEW_3 });
    const bulk = screen.getByRole("button", { name: "まとめて取り込む" });
    expect(bulk).toBeEnabled();
    await user.click(bulk);
    await screen.findByText("控え 3 件を取り込みました");
    expect(screen.getByRole("button", { name: "まとめて取り込む" })).toBeDisabled();
  });
});
