// UI-07-D17（(A) の分）: 「まとめて取り込む」の押せる条件・結果の文・EJ の名指し・手で選ぶ EJ
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactNode } from "react";
import { describe, expect, it, vi } from "vitest";
import type {
  CountRecoveryTarget,
  DailyReportSdCandidateStatus,
  DailyReportSdScan,
  EjImportResult,
  ImportResult,
  RegisterSdBulkResponse,
} from "@/lib/bindings";
import { canBulkImport, SdBulkImport, SdEjSummaryLine, SdZ004SummaryLine } from "./SdBulkImport";

vi.mock("@tanstack/react-router", () => ({
  Link: ({ children }: { children: ReactNode }) => <a href="/reports/daily">{children}</a>,
}));

function makeScan(
  statuses: DailyReportSdCandidateStatus[],
  ej: DailyReportSdScan["ej"],
): DailyReportSdScan {
  return {
    volume_label: "E:",
    scanned_from: "2026-02-20",
    candidates: statuses.map((status, index) => ({
      candidate_key: `k${String(index)}`,
      path_date: "2026-03-21",
      report_date: "2026-03-21",
      source_filenames: ["Z001_21 .CSV"],
      settlement_no: index + 1,
      status,
      unreadable_reason: null,
    })),
    skipped_unknown_count: 0,
    z004_new_count: 0,
    z004_unreadable_count: 0,
    z004_unresolved: [],
    tidy_failure: null,
    ej,
  };
}

const ZERO = { new_count: 0, held_count: 0, conflict_count: 0, unreadable_file_count: 0 };

function makeEj(overrides: Partial<EjImportResult> = {}): EjImportResult {
  return {
    inserted_count: 0,
    already_count: 0,
    conflict_count: 0,
    conflicts: [],
    held_count: 0,
    unreadable_files: [],
    gaps: [],
    ...overrides,
  };
}

const NO_MANUAL = { result: null, error: null, pending: false };

function renderBulk(
  scan: DailyReportSdScan,
  response: RegisterSdBulkResponse | null = null,
  options: {
    manual?: { result: EjImportResult | null; error: string | null; pending: boolean };
  } = {},
) {
  const onBulkImport = vi.fn();
  const onChooseEjFiles = vi.fn();
  const onConfirmCandidate = vi.fn();
  const view = render(
    <SdBulkImport
      scan={scan}
      answers={{}}
      onAnswer={vi.fn()}
      busy={false}
      importing={false}
      response={response}
      retry={response?.retry ?? null}
      ejManual={options.manual ?? NO_MANUAL}
      onBulkImport={onBulkImport}
      onChooseEjFiles={onChooseEjFiles}
      onConfirmCandidate={onConfirmCandidate}
    />,
  );
  return { ...view, onBulkImport, onChooseEjFiles, onConfirmCandidate };
}

function ejResponse(result: EjImportResult): RegisterSdBulkResponse {
  return {
    z004_new_count: 0,
    retry: null,
    committed_z004_hashes: [],
    items: [{ source: { type: "Ej" }, outcome: { type: "ImportedEj", ...result } }],
  };
}

describe("SdBulkImport (UI-07-D17)", () => {
  it.each([
    ["NotImported が 1 件", ["NotImported", "Imported"], ZERO, true],
    ["新しい控え 1", ["Imported"], { ...ZERO, new_count: 1 }, true],
    ["保留 1", ["Imported"], { ...ZERO, held_count: 1 }, true],
    ["食い違い 1", ["Imported"], { ...ZERO, conflict_count: 1 }, true],
    ["読めない file 1", ["Imported"], { ...ZERO, unreadable_file_count: 1 }, true],
    ["全部 0", ["Imported", "Incomplete"], ZERO, false],
    ["EJ が無い", ["Imported"], null, false],
  ] as const)(
    "U1 REQ-401: %s のときの「まとめて取り込む」の押せる・押せない",
    async (_label, statuses, ej, enabled) => {
      const { onBulkImport } = renderBulk(makeScan([...statuses], ej));
      const button = screen.getByRole("button", { name: "まとめて取り込む" });
      if (enabled) {
        expect(button).toBeEnabled();
        await userEvent.click(button);
        expect(onBulkImport).toHaveBeenCalledTimes(1);
      } else {
        expect(button).toBeDisabled();
      }
    },
  );

  it("U1 REQ-401（closure round 2 #1）: 止まった結果の後は、畳んだ scan に残りが無くても「まとめて取り込む」を押し直せる", () => {
    // 日報は全部入り、EJ だけが止まった（scan の EJ の数は 0 のまま）
    const failedEj: RegisterSdBulkResponse = {
      z004_new_count: 0,
      retry: "press_again",
      committed_z004_hashes: [],
      items: [
        {
          source: { type: "Ej" },
          outcome: { type: "Failed", kind: "internal", message: "保存できませんでした" },
        },
      ],
    };
    const view = renderBulk(makeScan(["Imported"], ZERO), failedEj);
    expect(screen.getByText(/途中で止まりました。/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "まとめて取り込む" })).toBeEnabled();
    view.unmount();
    // 止まっていなければ、残りの無い scan は押せない
    renderBulk(makeScan(["Imported"], ZERO), ejResponse(makeEj()));
    expect(screen.getByRole("button", { name: "まとめて取り込む" })).toBeDisabled();
  });

  it("U3 REQ-401: 5 種の outcome を label と icon で出し、止まったときは上に文を出す", () => {
    const daily = (key: string) => ({
      type: "DailyReport" as const,
      candidate_key: key,
      report_date: "2026-03-21",
    });
    renderBulk(makeScan(["NotImported"], null), {
      z004_new_count: 0,
      retry: "press_again",
      committed_z004_hashes: [],
      items: [
        {
          source: daily("a"),
          outcome: {
            type: "ImportedDailyReport",
            daily_report_import_id: 1,
            status: "completed",
            report_date: "2026-03-21",
            gross_amount: 12000,
            net_amount: 11000,
            warning_count: 0,
          },
        },
        { source: daily("b"), outcome: { type: "Skipped", message: "取込み済みです" } },
        { source: daily("c"), outcome: { type: "NeedsIndividualConfirmation" } },
        {
          source: daily("d"),
          outcome: { type: "Failed", kind: "internal", message: "写しを保存できませんでした" },
        },
        { source: daily("e"), outcome: { type: "NotAttempted" } },
      ],
    });
    const list = screen.getByRole("list", { name: "まとめて取り込んだ結果" });
    const rows = within(list).getAllByRole("listitem");
    const labels = [
      "取り込みました",
      "取り込みませんでした",
      "1 件ずつ確かめてください",
      "ここで止まりました",
      "取り込んでいません",
    ];
    labels.forEach((label, index) => {
      const row = rows[index];
      expect(within(row).getByText(label)).toBeInTheDocument();
      // 色だけで示さない: label の横に icon
      expect(within(row).getByText(label).querySelector("svg")).not.toBeNull();
    });
    expect(within(rows[0]).getByText(/総売上/)).toBeInTheDocument();
    expect(within(rows[1]).getByText("取込み済みです")).toBeInTheDocument();
    expect(within(rows[3]).getByText("写しを保存できませんでした")).toBeInTheDocument();
    expect(
      screen.getByText(
        "途中で止まりました。取り込めた分は残っています。原因を直してから、もう一度「まとめて取り込む」を押してください。",
      ),
    ).toBeInTheDocument();
  });

  it("U4・U5 REQ-401: EJ の欠け・読めない file・食い違いを名指し、0 件の行は出さず、保留は注意にしない", () => {
    renderBulk(
      makeScan(["Imported"], { ...ZERO, held_count: 1 }),
      ejResponse(
        makeEj({
          inserted_count: 3,
          held_count: 1,
          conflict_count: 2,
          conflicts: [
            { machine_prefix: "0001", record_no: "000110", saved: true },
            { machine_prefix: "0001", record_no: "000111", saved: false },
          ],
          unreadable_files: ["EJ260320_0002.TXT"],
          gaps: [
            { machine_prefix: "0001", from_no: "000102", to_no: "000103" },
            { machine_prefix: "0001", from_no: "000105", to_no: "000105" },
          ],
        }),
      ),
    );
    expect(screen.getByText("控え 3 件を取り込みました")).toBeInTheDocument();
    expect(screen.getByText("記録 000102〜000103 の控えがありません")).toBeInTheDocument();
    expect(screen.getByText("記録 000105 の控えがありません")).toBeInTheDocument();
    expect(screen.getByText(/読めないファイル EJ260320_0002\.TXT/)).toBeInTheDocument();
    expect(screen.getByText(/記録 000110: .*前の控えを残しました/)).toBeInTheDocument();
    expect(screen.getByText(/記録 000111: .*保存していません/)).toBeInTheDocument();
    const held = screen.getByText(/最後の控え 1 件は/);
    expect(held.querySelector("svg")).toBeNull();
    expect(held).not.toHaveAttribute("role", "alert");
    expect(held.closest('[role="alert"]')).toBeNull();
    expect(held.className).not.toMatch(/warning|destructive/);
  });

  it("U4 REQ-401: 件数が 0 の項目は行を出さない", () => {
    renderBulk(makeScan(["Imported"], { ...ZERO, new_count: 1 }), ejResponse(makeEj()));
    expect(screen.getByText("新しい控えはありませんでした")).toBeInTheDocument();
    expect(screen.queryByText(/控えがありません/)).not.toBeInTheDocument();
    expect(screen.queryByText(/読めないファイル/)).not.toBeInTheDocument();
    expect(screen.queryByText(/食い違/)).not.toBeInTheDocument();
    expect(screen.queryByText(/最後の控え/)).not.toBeInTheDocument();
    expect(screen.queryByText(/ほか/)).not.toBeInTheDocument();
  });

  it.each([
    [
      "欠けがある",
      makeEj({ gaps: [{ machine_prefix: "0001", from_no: "000104", to_no: "000105" }] }),
      true,
    ],
    ["読めない file 1 本・欠け 0", makeEj({ unreadable_files: ["EJ260320_0002.TXT"] }), true],
    ["どちらも 0", makeEj({ inserted_count: 1 }), false],
  ])(
    "U6 REQ-401: %s のときの「EJ のファイルを選んで取り込む」の有無",
    async (_label, ej, shown) => {
      const { onChooseEjFiles } = renderBulk(makeScan(["Imported"], ZERO), ejResponse(ej));
      const name = "EJ のファイルを選んで取り込む";
      if (shown) {
        await userEvent.click(screen.getByRole("button", { name }));
        expect(onChooseEjFiles).toHaveBeenCalledTimes(1);
      } else {
        expect(screen.queryByRole("button", { name })).toBeNull();
      }
    },
  );

  it("U6 REQ-401（Final round 1 #3）: 手で選んだ結果に読めない file があれば、欠けが 0 でも選び直すボタンを残す", () => {
    renderBulk(
      makeScan(["Imported"], ZERO),
      ejResponse(
        makeEj({ gaps: [{ machine_prefix: "0001", from_no: "000104", to_no: "000105" }] }),
      ),
      {
        manual: {
          result: makeEj({ inserted_count: 2, unreadable_files: ["EJ260320_0003.TXT"] }),
          error: null,
          pending: false,
        },
      },
    );
    expect(screen.queryByText(/控えがありません/)).not.toBeInTheDocument();
    expect(screen.getByText(/読めないファイル EJ260320_0003\.TXT/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "EJ のファイルを選んで取り込む" })).toBeEnabled();
  });

  it("U6 REQ-401（Final round 1 #4）: 再試行の error は、前に成功した結果と別に出す", () => {
    renderBulk(
      makeScan(["Imported"], ZERO),
      ejResponse(
        makeEj({ gaps: [{ machine_prefix: "0001", from_no: "000104", to_no: "000106" }] }),
      ),
      {
        manual: {
          result: makeEj({
            inserted_count: 2,
            gaps: [{ machine_prefix: "0001", from_no: "000106", to_no: "000106" }],
          }),
          error: "EJ のファイルの選択または読み取りに失敗しました",
          pending: false,
        },
      },
    );
    expect(screen.getByText("選んだファイルから控え 2 件を取り込みました")).toBeInTheDocument();
    expect(screen.getByText("記録 000106 の控えがありません")).toBeInTheDocument();
    expect(screen.queryByText("記録 000104〜000106 の控えがありません")).not.toBeInTheDocument();
    expect(screen.getByRole("alert")).toHaveTextContent(
      "EJ のファイルの選択または読み取りに失敗しました",
    );
  });

  it("REQ-401 / UI-07-D17（Final round 1 #2）: 「1 件ずつ確かめてください」の行の「確認する」で、その束の個別の確認へ進む", async () => {
    const { onConfirmCandidate } = renderBulk(makeScan(["NotImported"], null), {
      z004_new_count: 0,
      retry: null,
      committed_z004_hashes: [],
      items: [
        {
          source: { type: "DailyReport", candidate_key: "k-confirm", report_date: "2026-03-21" },
          outcome: { type: "NeedsIndividualConfirmation" },
        },
        {
          source: { type: "DailyReport", candidate_key: "k-skip", report_date: "2026-03-22" },
          outcome: { type: "Skipped", message: "取込み済みです" },
        },
      ],
    });
    const rows = within(screen.getByRole("list", { name: "まとめて取り込んだ結果" })).getAllByRole(
      "listitem",
    );
    expect(within(rows[1]).queryByRole("button", { name: "確認する" })).toBeNull();
    expect(within(rows[0]).queryByText(/読み直し/)).toBeNull();
    await userEvent.click(within(rows[0]).getByRole("button", { name: "確認する" }));
    expect(onConfirmCandidate).toHaveBeenCalledWith("k-confirm");
  });

  it("U6 REQ-401: 手で選んだ EJ の結果をその場に出し、欠けはその結果の値にする", () => {
    renderBulk(
      makeScan(["Imported"], ZERO),
      ejResponse(
        makeEj({ gaps: [{ machine_prefix: "0001", from_no: "000104", to_no: "000105" }] }),
      ),
      { manual: { result: makeEj({ inserted_count: 2 }), error: null, pending: false } },
    );
    expect(screen.getByText("選んだファイルから控え 2 件を取り込みました")).toBeInTheDocument();
    expect(screen.queryByText(/控えがありません/)).not.toBeInTheDocument();
  });
});

describe("SdEjSummaryLine (UI-07-D17)", () => {
  it("REQ-401: 新しい控えの数と、読めない file・食い違い・保留を添え、EJ が無ければ出さない", () => {
    const { rerender, container } = render(
      <SdEjSummaryLine
        summary={{ new_count: 3, held_count: 1, conflict_count: 2, unreadable_file_count: 1 }}
      />,
    );
    expect(screen.getByText("レシートの控え（EJ）: 新しい控え 3 件")).toBeInTheDocument();
    expect(screen.getByText("読めない EJ のファイルが 1 本あります")).toBeInTheDocument();
    expect(
      screen.getByText("同じ番号で中身の違う控えが 2 件あり、取り込みません"),
    ).toBeInTheDocument();
    expect(screen.getByText(/最後の控え 1 件は/)).toBeInTheDocument();
    rerender(<SdEjSummaryLine summary={ZERO} />);
    expect(screen.getByText("レシートの控え（EJ）: 新しい控えはありません")).toBeInTheDocument();
    rerender(<SdEjSummaryLine summary={null} />);
    expect(container).toBeEmptyDOMElement();
  });
});

// UI-07-D17 の (B) の分（packet 2026-11-26-z004-sd-bulk-b の Test Plan U1〜U4）
function makeZ004(overrides: Partial<ImportResult> = {}): ImportResult {
  return {
    csv_import_id: 7,
    status: "completed",
    total_items: 2,
    total_amount: 3000,
    skipped_count: 0,
    settlement_gaps: [],
    settlement_date_after_today: false,
    recheck_targets: [],
    ...overrides,
  };
}

function z004Source(settlementDate: string | null, path = "XZ\\2026\\03\\Z004_21 .CSV") {
  return { type: "Z004" as const, sd_relative_path: path, settlement_date: settlementDate };
}

const RECHECK: CountRecoveryTarget = {
  product_code: "P1-SYN",
  product_name: "合成の糸",
  stock_unit: "pcs",
  stock: 8,
  stock_range_low: 8,
  stock_range_high: 10,
  stocktake_item_id: null,
  stocktake_id: null,
  action: "count_now",
  block_reason: null,
  recount_reasons: ["undetermined_settlement"],
};

describe("SdBulkImport の Z004 (UI-07-D17 (B))", () => {
  it.each([
    ["z004_new_count 1", 1, 0, true],
    ["z004_unreadable_count 1", 0, 1, true],
    ["全部 0", 0, 0, false],
  ] as const)(
    "U1 REQ-401: Z004 だけの scan で %s のときの押せる・押せない",
    (_label, fresh, unreadable, enabled) => {
      const scan = {
        ...makeScan(["Imported"], null),
        z004_new_count: fresh,
        z004_unreadable_count: unreadable,
        z004_unresolved: [],
      };
      expect(canBulkImport(scan)).toBe(enabled);
    },
  );

  it("U2 REQ-401: Z004 の行は精算日と SD の中の相対パス（精算日が無ければ相対パスだけ）で名指し、部分成功は label を分けて取り込まなかった行を出す", () => {
    const response: RegisterSdBulkResponse = {
      z004_new_count: 0,
      retry: null,
      committed_z004_hashes: [],
      items: [
        {
          source: z004Source(null, "XZ\\2026\\03\\Z004_22 .CSV"),
          outcome: {
            type: "Skipped",
            message:
              "読めないファイルでした。SD を差し直してもう一度読むか、「商品別CSV取込み（Z004）」のタブで PC の写しを選んでください",
          },
        },
        { source: z004Source("2026-03-20"), outcome: { type: "ImportedZ004", ...makeZ004() } },
        {
          source: z004Source("2026-03-21"),
          outcome: {
            type: "ImportedZ004",
            ...makeZ004({ status: "completed_partial", skipped_count: 1 }),
          },
        },
      ],
    };
    renderBulk(makeScan(["Imported"], null), response);
    const rows = within(screen.getByRole("list", { name: "まとめて取り込んだ結果" })).getAllByRole(
      "listitem",
    );
    expect(rows[0]).toHaveTextContent("商品別の売上（Z004） XZ\\2026\\03\\Z004_22 .CSV");
    expect(rows[0]).toHaveTextContent("取り込みませんでした");
    expect(rows[0]).toHaveTextContent(
      "「商品別CSV取込み（Z004）」のタブで PC の写しを選んでください",
    );
    expect(rows[1]).toHaveTextContent("商品別の売上（Z004） 2026-03-20");
    expect(within(rows[1]).getByText("取り込みました")).toBeInTheDocument();
    expect(rows[1]).toHaveTextContent("2 件 / 合計 ¥3,000");
    expect(rows[1]).not.toHaveTextContent("取り込まなかった行");
    expect(rows[2]).toHaveTextContent("一部を取り込みました");
    expect(within(rows[2]).queryByText("取り込みました")).toBeNull();
    expect(rows[2]).toHaveTextContent("取り込まなかった行が 1 件あります");
    expect(
      within(rows[2]).getByRole("link", { name: "取り込まなかった行を見る" }),
    ).toBeInTheDocument();
  });

  it("U3 REQ-401: Z004 の結果に 32 の知らせと要再確認の一覧を出し、無ければ出さない", () => {
    const response: RegisterSdBulkResponse = {
      z004_new_count: 0,
      retry: null,
      committed_z004_hashes: [],
      items: [
        {
          source: z004Source("2026-03-21"),
          outcome: {
            type: "ImportedZ004",
            ...makeZ004({
              settlement_gaps: [{ from: 3, to: 4 }],
              settlement_date_after_today: true,
              recheck_targets: [RECHECK],
            }),
          },
        },
        { source: z004Source("2026-03-22"), outcome: { type: "ImportedZ004", ...makeZ004() } },
      ],
    };
    renderBulk(makeScan(["Imported"], null), response);
    const rows = within(screen.getByRole("list", { name: "まとめて取り込んだ結果" })).getAllByRole(
      "listitem",
    );
    expect(rows[0]).toHaveTextContent("精算 3〜4 が取り込まれていません");
    expect(rows[0]).toHaveTextContent("レジと PC の日付がずれている可能性があります");
    const recheck = within(rows[0]).getByRole("region", { name: "数え直しが必要な商品" });
    expect(recheck).toHaveTextContent("合成の糸");
    expect(within(recheck).getByText("棚卸しの画面で入れ直す")).toBeInTheDocument();
    const last = rows[rows.length - 1];
    expect(last).toHaveTextContent("2026-03-22");
    expect(last).not.toHaveTextContent("が取り込まれていません");
    expect(within(last).queryByRole("region", { name: "数え直しが必要な商品" })).toBeNull();
  });
});

describe("SdZ004SummaryLine (UI-07-D17 (B))", () => {
  it("U1 REQ-401（TD-997）: 取り込める Z004 の本数を EJ の行と同じ形で出し、0 本は「新しい売上はありません」", () => {
    const view = render(<SdZ004SummaryLine newCount={3} unreadableCount={0} />);
    expect(screen.getByText("商品別の売上（Z004）: 取り込める売上 3 本")).toBeInTheDocument();
    view.unmount();
    render(<SdZ004SummaryLine newCount={0} unreadableCount={0} />);
    expect(screen.getByText("商品別の売上（Z004）: 新しい売上はありません")).toBeInTheDocument();
    expect(screen.queryByText(/読めない商品別の売上/)).toBeNull();
  });

  it("U4 REQ-401: 読めない Z004 の数を一覧の下に出し、0 は出さない", () => {
    render(<SdZ004SummaryLine newCount={0} unreadableCount={2} />);
    expect(
      screen.getByText("読めない商品別の売上（Z004）のファイルが 2 本あります"),
    ).toBeInTheDocument();
  });
});

// sd_unresolved（55 UI-07-D17、45 §45.6c）: 選ぶ行は file ごとに分け、やり直し方は BIZ の値で選ぶ（文字列で分けない）
describe("sd_unresolved REQ-401 SdBulkImport", () => {
  const candidate = (code: string) => ({
    product_code: code,
    name: `合成 ${code}`,
    instore_code: null,
  });
  const unresolvedFile = (hash: string, date: string) => ({
    file_hash: hash,
    sd_relative_path: `XZ\\2026\\03\\Z004_${date.slice(8)} .CSV`,
    settlement_date: date,
    rows: [
      {
        line_no: 8,
        normalized_jan: "4900000091011",
        quantity: 1,
        amount: 500,
        candidates: [candidate("RED"), candidate("BLUE")],
      },
    ],
  });
  const scanWithFiles: DailyReportSdScan = {
    ...makeScan(["Imported"], null),
    z004_new_count: 2,
    z004_unresolved: [unresolvedFile("h10", "2026-03-10"), unresolvedFile("h11", "2026-03-11")],
  };
  function renderSd(
    scan: DailyReportSdScan,
    answers: Record<string, Record<number, { kind: "undecidable" }>>,
    response: RegisterSdBulkResponse | null = null,
    retry: RegisterSdBulkResponse["retry"] = response?.retry ?? null,
  ) {
    const onAnswer = vi.fn();
    render(
      <SdBulkImport
        scan={scan}
        answers={answers}
        onAnswer={onAnswer}
        busy={false}
        importing={false}
        response={response}
        retry={retry}
        ejManual={NO_MANUAL}
        onBulkImport={vi.fn()}
        onChooseEjFiles={vi.fn()}
        onConfirmCandidate={vi.fn()}
      />,
    );
    return { onAnswer, button: screen.getByRole("button", { name: "まとめて取り込む" }) };
  }
  const failed = (retry: RegisterSdBulkResponse["retry"]): RegisterSdBulkResponse => ({
    z004_new_count: 1,
    retry,
    committed_z004_hashes: ["h10"],
    items: [
      {
        source: {
          type: "Z004",
          sd_relative_path: "XZ\\2026\\03\\Z004_11 .CSV",
          settlement_date: "2026-03-11",
        },
        outcome: { type: "Failed", kind: "import_error", message: "同じ文" },
      },
    ],
  });
  const PRESS_AGAIN = /途中で止まりました。/;
  const REREAD = /「SD から読む」でもう一度読んでください/;

  it("sd_unresolved REQ-401: rows are grouped per file and answers name the file hash", async () => {
    const { onAnswer, button } = renderSd(scanWithFiles, {});
    const first = screen.getByRole("region", { name: /2026-03-10/ });
    const second = screen.getByRole("region", { name: /2026-03-11/ });
    await userEvent.click(within(second).getByRole("radio", { name: /合成 BLUE/ }));
    expect(onAnswer).toHaveBeenCalledWith("h11", 8, { kind: "product", productCode: "BLUE" });
    expect(
      within(first)
        .getAllByRole("radio")
        .every((radio) => !(radio as HTMLInputElement).checked),
    ).toBe(true);
    expect(button).toBeDisabled();
  });

  it.each([
    ["different suffixes", "XZ\\2026\\03\\Z004_20 .CSV", "XZ\\2026\\03\\Z004_20A.CSV"],
    [
      "the same name in different month folders",
      "XZ\\2026\\03\\Z004_20 .CSV",
      "XZ\\2026\\02\\Z004_20 .CSV",
    ],
  ])(
    "sd_unresolved REQ-401 / SPEC-STK-CNT-D4: two settlements on the same day with %s get different headings and result rows by SD relative path",
    (_label, firstPath, secondPath) => {
      const sameDay = (hash: string, path: string) => ({
        ...unresolvedFile(hash, "2026-03-20"),
        sd_relative_path: path,
      });
      const scan: DailyReportSdScan = {
        ...scanWithFiles,
        z004_unresolved: [sameDay("h10", firstPath), sameDay("h11", secondPath)],
      };
      const failedAt = (path: string) => ({
        source: { type: "Z004" as const, sd_relative_path: path, settlement_date: "2026-03-20" },
        outcome: { type: "Skipped" as const, message: "同じ文" },
      });
      renderSd(
        scan,
        {},
        {
          z004_new_count: 2,
          retry: null,
          committed_z004_hashes: [],
          items: [failedAt(firstPath), failedAt(secondPath)],
        },
      );
      const headings = screen
        .getAllByRole("region")
        .map((region) => region.getAttribute("aria-label") ?? "")
        .filter((label) => label.startsWith("商品別の売上（Z004）"));
      expect(headings).toEqual([
        `商品別の売上（Z004） 2026-03-20（${firstPath}）: どの品の売上かを選んでください`,
        `商品別の売上（Z004） 2026-03-20（${secondPath}）: どの品の売上かを選んでください`,
      ]);
      const rows = within(
        screen.getByRole("list", { name: "まとめて取り込んだ結果" }),
      ).getAllByRole("listitem");
      expect(rows[0]).toHaveTextContent(`商品別の売上（Z004） 2026-03-20（${firstPath}）`);
      expect(rows[1]).toHaveTextContent(`商品別の売上（Z004） 2026-03-20（${secondPath}）`);
    },
  );

  it("sd_unresolved REQ-401: the bulk button waits until every file is answered", () => {
    const { button } = renderSd(scanWithFiles, { h10: { 8: { kind: "undecidable" } } });
    expect(button).toBeDisabled();
  });

  it("sd_unresolved REQ-401: answering every file enables the bulk button", () => {
    const { button } = renderSd(scanWithFiles, {
      h10: { 8: { kind: "undecidable" } },
      h11: { 8: { kind: "undecidable" } },
    });
    expect(button).toBeEnabled();
  });

  it("sd_unresolved REQ-401: the same message with reread asks for reading the SD again and blocks pressing again", () => {
    // 残りのある scan（reread でなければ押せる）で、reread だけが押せなくする
    const { button } = renderSd(makeScan(["NotImported"], null), {}, failed("reread"));
    expect(screen.getByText(REREAD)).toBeInTheDocument();
    expect(screen.queryByText(PRESS_AGAIN)).toBeNull();
    expect(button).toBeDisabled();
  });

  it("sd_unresolved REQ-401: after coming back from a daily report's own confirmation, reread still asks for reading the SD again", () => {
    // 結果の応答は無いが、scan の表示が reread を保つ（日報の「確認する」から一覧へ戻った）
    const { button } = renderSd(makeScan(["NotImported"], null), {}, null, "reread");
    expect(screen.getByText(REREAD)).toBeInTheDocument();
    expect(button).toBeDisabled();
  });

  it("sd_unresolved REQ-401: an unknown way to retry does not allow pressing again", () => {
    const { button } = renderSd(
      makeScan(["NotImported"], null),
      {},
      failed("later" as RegisterSdBulkResponse["retry"]),
    );
    expect(button).toBeDisabled();
  });

  it("sd_unresolved REQ-401 (Final P2-4): a changed candidate shows its cause on the row and only the reread guidance", () => {
    renderSd(
      makeScan(["Imported"], null),
      {},
      {
        ...failed("reread"),
        items: [
          {
            source: {
              type: "Z004",
              sd_relative_path: "XZ\\2026\\03\\Z004_11 .CSV",
              settlement_date: "2026-03-11",
            },
            // CMD が PreviewChanged の原因だけを渡す（1 件ずつの取込みの直し方を付けない）
            outcome: {
              type: "Failed",
              kind: "import_error",
              message: "商品の登録が読み込みの後に変わりました。",
            },
          },
        ],
      },
    );
    expect(screen.getByText("商品の登録が読み込みの後に変わりました。")).toBeInTheDocument();
    expect(screen.getByText(REREAD)).toBeInTheDocument();
    expect(screen.queryByText(/ファイルを選び直してください/)).toBeNull();
  });

  it("sd_unresolved REQ-401: the same message with press_again asks for pressing again", () => {
    const { button } = renderSd(makeScan(["Imported"], null), {}, failed("press_again"));
    expect(screen.getByText(PRESS_AGAIN)).toBeInTheDocument();
    expect(screen.queryByText(REREAD)).toBeNull();
    expect(button).toBeEnabled();
  });

  it("sd_unresolved REQ-401: a whole rejection says nothing was imported and asks for reading the SD again", () => {
    renderSd(
      makeScan(["Imported"], null),
      {},
      {
        z004_new_count: 1,
        retry: "reread",
        committed_z004_hashes: [],
        items: [],
      },
    );
    expect(
      screen.getByText(/何も取り込んでいません。「SD から読む」でもう一度読んでください/),
    ).toBeInTheDocument();
  });
});
