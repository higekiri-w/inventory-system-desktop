import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { toast } from "sonner";
import { commands } from "@/lib/bindings";
import type { BackupInspection, CmdErrorKind, RestoreMissingProduct } from "@/lib/bindings";
import { queryKeys } from "@/lib/query-keys";
import { open } from "@tauri-apps/plugin-dialog";
import {
  clearRestoreSuccessPending,
  consumeRestoreResult,
  consumeRestoreSuccessPending,
} from "@/lib/restore-success-notification";
import { productListSelection } from "@/features/products/paper/useRowSelection";
import { BackupRestorePage } from "./BackupRestorePage";
import {
  RESTORE_MISSING_PRODUCTS_KEY,
  RESTORE_SALES_REIMPORT_SINCE_KEY,
} from "./RestoreMissingProducts";
import {
  holdAutoBackupCheckForRestore,
  resetAutoBackupCheckForTests,
  useAutoBackupCheck,
} from "./useAutoBackupCheck";

const mockNavigate = vi.fn();

vi.mock("@tanstack/react-router", () => ({
  useNavigate: () => mockNavigate,
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: vi.fn(),
}));

vi.mock("sonner", () => ({
  toast: { success: vi.fn(), error: vi.fn() },
}));

vi.mock("@/lib/bindings", () => ({
  commands: {
    getSettings: vi.fn(),
    updateSetting: vi.fn(),
    createBackup: vi.fn(),
    checkAutoBackup: vi.fn(),
    listBackups: vi.fn(),
    getEffectiveBackupDir: vi.fn(),
    restoreBackup: vi.fn(),
    inspectBackup: vi.fn(),
    checkOffsiteBackup: vi.fn(),
    getOffsiteBackupStatus: vi.fn(),
    prepareOffsiteMedium: vi.fn(),
    resetOffsiteState: vi.fn(),
    stopOffsiteBackup: vi.fn(),
    checkBackupDirChoice: vi.fn(),
    getProduct: vi.fn(),
  },
}));

const mockGetSettings = vi.mocked(commands.getSettings);
const mockUpdateSetting = vi.mocked(commands.updateSetting);
const mockCreateBackup = vi.mocked(commands.createBackup);
const mockCheckAutoBackup = vi.mocked(commands.checkAutoBackup);
const mockListBackups = vi.mocked(commands.listBackups);
const mockGetEffectiveBackupDir = vi.mocked(commands.getEffectiveBackupDir);
const mockRestoreBackup = vi.mocked(commands.restoreBackup);
// 43 §43.9: 復元の成功の結果（控えの採番表からの再開なし・欠落品なし）
const RESTORED = {
  used_backup_allocation: false,
  backup_created_at: "2026-04-13 15:00:00",
  missing_products: [],
  jan_cleared_products: [],
};
const mockInspectBackup = vi.mocked(commands.inspectBackup);
const mockCheckOffsite = vi.mocked(commands.checkOffsiteBackup);
const mockGetOffsiteStatus = vi.mocked(commands.getOffsiteBackupStatus);
const mockCheckBackupDirChoice = vi.mocked(commands.checkBackupDirChoice);
const mockGetProduct = vi.mocked(commands.getProduct);
const mockOpen = vi.mocked(open);
const mockToastSuccess = vi.mocked(toast.success);

function ok<T>(data: T) {
  return { status: "ok" as const, data };
}

function cmdError(message: string, kind: CmdErrorKind = "internal", errorId: string | null = null) {
  return {
    status: "error" as const,
    error: { kind, message, field: null, error_id: errorId, stocktake_recovery: null },
  };
}

function renderWithClient(ui: ReactNode) {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false, gcTime: Number.POSITIVE_INFINITY } },
  });
  const clearSpy = vi.spyOn(queryClient, "clear");
  return {
    queryClient,
    clearSpy,
    ...render(ui, {
      wrapper: ({ children }) => (
        <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>
      ),
    }),
  };
}

// UI-11b-D13: 確認の timer は共通レイアウトの hook が持つ。page 単体では timer が無く
// 停止の assertion が自明に通るため、hook を mount する wrapper と page を一緒に描く。
function PageWithAutoBackupCheck() {
  useAutoBackupCheck();
  return <BackupRestorePage />;
}

type CheckResult = Awaited<ReturnType<typeof commands.checkAutoBackup>>;

function deferred<T>() {
  let resolve: (value: T) => void = () => undefined;
  const promise = new Promise<T>((settle) => {
    resolve = settle;
  });
  return { promise, resolve };
}

function listInvalidateCount(spy: { mock: { calls: unknown[][] } }): number {
  return spy.mock.calls.filter(
    ([filters]) =>
      JSON.stringify((filters as { queryKey?: unknown } | undefined)?.queryKey) ===
      JSON.stringify(queryKeys.backupRestore.list()),
  ).length;
}

// 設計の例（§68.9）と無関係の値にし、表示が mock から来たことを確かめる
function makeInspection(overrides: Partial<BackupInspection> = {}): BackupInspection {
  return {
    file_name: "inventory_backup_20260703_210000.db",
    created_at: "2026-07-03 21:00:00",
    size_bytes: 12_400_000,
    schema_version: 9,
    app_max_version: 9,
    newer_than_app: false,
    quick_check_ok: true,
    product_count: 37,
    last_operation_at: "2026-07-03T20:47:00",
    ...overrides,
  };
}

function mockDefaultCommands() {
  mockGetSettings.mockResolvedValue(
    ok([
      { key: "backup_enabled", value: "1", updated_at: "2026-07-06T00:00:00" },
      { key: "backup_time", value: "23:00", updated_at: "2026-07-06T00:00:00" },
      { key: "backup_path", value: "/tmp/backups", updated_at: "2026-07-06T00:00:00" },
      { key: "backup_retention_days", value: "3", updated_at: "2026-07-06T00:00:00" },
    ]),
  );
  mockListBackups.mockResolvedValue(
    ok([
      {
        file_name: "inventory_backup_20260703_210000.db",
        file_path: "/tmp/backups/inventory_backup_20260703_210000.db",
        size_bytes: 12_400_000,
        created_at: "2026-07-03 21:00:00",
      },
    ]),
  );
  mockCreateBackup.mockResolvedValue(
    ok({
      file_name: "inventory_backup_20260706_100000.db",
      file_path: "/tmp/backups/inventory_backup_20260706_100000.db",
      size_bytes: 10_000_000,
    }),
  );
  mockUpdateSetting.mockResolvedValue(ok(null));
  mockCheckAutoBackup.mockResolvedValue(ok(false));
  mockGetEffectiveBackupDir.mockResolvedValue(ok("/tmp/backups"));
  mockRestoreBackup.mockResolvedValue(ok(RESTORED));
  mockInspectBackup.mockResolvedValue(ok(makeInspection()));
  mockOpen.mockResolvedValue(null);
  mockCheckOffsite.mockResolvedValue(ok({ kind: "not_prepared" as const }));
  mockGetOffsiteStatus.mockResolvedValue(
    ok({
      prepared: false,
      last_success_at: null,
      last_success_label: null,
      days_since_last_success: null,
      stale: false,
      attached: [],
      last_failure_kind: null,
      local_backup_old: false,
    }),
  );
  mockCheckBackupDirChoice.mockResolvedValue(ok(null));
}

async function openRestoreDetail(user: ReturnType<typeof userEvent.setup>) {
  await screen.findByRole("heading", { name: "バックアップ・復元" });
  const backupDate = await screen.findByText("7月3日 21:00");
  const row = backupDate.closest("tr");
  expect(row).not.toBeNull();
  if (!row) throw new Error("backup row not found");
  await user.click(within(row).getByRole("button", { name: "この控えに戻す" }));
  // UI-11b-D15: 詳細は控えの確かめの解決の後に出る
  // SC20 / DSR-08: 既存文言・roleを保ってwarning variantへ移行する。
  expect(
    (await screen.findByText("復元すると今の記録は戻せません")).closest('[data-slot="alert"]'),
  ).toHaveAttribute("data-variant", "warning");
  expect(
    screen.getByText("復元すると今の記録は戻せません").closest('[data-slot="alert"]'),
  ).toHaveAttribute("role", "alert");
  expect(
    screen.getByText("この時点の状態に戻ります。この控えより後に記録した内容は消えます"),
  ).toBeInTheDocument();
}

async function startRestoreConfirmation(user: ReturnType<typeof userEvent.setup>) {
  await openRestoreDetail(user);
  await user.click(screen.getByRole("button", { name: "復元の確認へ進む" }));
}

beforeEach(() => {
  vi.useRealTimers();
  mockNavigate.mockReset();
  mockGetSettings.mockReset();
  mockUpdateSetting.mockReset();
  mockCreateBackup.mockReset();
  mockCheckAutoBackup.mockReset();
  mockListBackups.mockReset();
  mockGetEffectiveBackupDir.mockReset();
  mockRestoreBackup.mockReset();
  mockOpen.mockReset();
  mockToastSuccess.mockReset();
  mockInspectBackup.mockReset();
  mockGetProduct.mockReset();
  mockDefaultCommands();
  clearRestoreSuccessPending();
  resetAutoBackupCheckForTests();
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe("DSR-20 D-D", () => {
  it("T9: 復元確認の中止 button はキャンセル文言を使う", async () => {
    const user = userEvent.setup();
    renderWithClient(<BackupRestorePage />);

    await startRestoreConfirmation(user);
    const dialog = screen.getByRole("alertdialog");
    expect(within(dialog).getByRole("button", { name: "キャンセル" })).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "やめる" })).not.toBeInTheDocument();
  });
});

describe("BackupRestorePage (UI-11b / QR-05 / REQ-901)", () => {
  it("QR-05 REQ-901 shows break-glass only when pre-restore backup fails", async () => {
    const user = userEvent.setup();
    mockCreateBackup.mockResolvedValueOnce(cmdError("保存先にバックアップを作成できませんでした"));

    renderWithClient(<BackupRestorePage />);
    await startRestoreConfirmation(user);

    expect(mockRestoreBackup).not.toHaveBeenCalled();
    expect(screen.getByText("復元前のバックアップを作成できませんでした")).toBeInTheDocument();

    const proceed = screen.getByRole("button", { name: "最終確認へ進む" });
    expect(proceed).toBeDisabled();

    await user.click(
      screen.getByRole("checkbox", { name: "今の状態は保存できませんが、復元を続けます" }),
    );
    expect(proceed).toBeEnabled();

    await user.click(proceed);
    expect(screen.getByRole("alertdialog", { name: "元に戻せません" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "7月3日 21:00 の控えに戻す" })).toBeEnabled();
  });

  it("QR-05 REQ-901 treats recovered restore failure as retryable", async () => {
    const user = userEvent.setup();
    mockRestoreBackup.mockResolvedValueOnce(cmdError("復元対象のファイルを読み込めませんでした"));
    productListSelection.set(["P51"]);

    renderWithClient(<BackupRestorePage />);
    await startRestoreConfirmation(user);
    await user.click(screen.getByRole("button", { name: "7月3日 21:00 の控えに戻す" }));

    expect(
      await screen.findByText(
        "バックアップの復元に失敗しました。現在のデータには戻しています。もう一度お試しください。",
      ),
    ).toBeInTheDocument();
    // 50 §50.6: DB を戻していないので、商品一覧の印刷する品の選択は消さない
    expect(productListSelection.get()).toEqual(["P51"]);
    productListSelection.set([]);
    expect(screen.getByRole("button", { name: "今すぐバックアップを作成" })).toBeEnabled();
    expect(screen.queryByText("アプリを閉じて、もう一度開いてください")).not.toBeInTheDocument();
  });

  it("QR-05 REQ-901 branches restore failures by CmdError kind", async () => {
    const user = userEvent.setup();
    mockRestoreBackup.mockResolvedValueOnce({
      status: "error",
      error: {
        kind: "restore_failed_unrecoverable",
        message: "message text is intentionally unrelated",
        field: null,
        error_id: null,
        stocktake_recovery: null,
      },
    });

    renderWithClient(<BackupRestorePage />);
    await startRestoreConfirmation(user);
    await user.click(screen.getByRole("button", { name: "7月3日 21:00 の控えに戻す" }));

    expect(await screen.findByText("再起動が必要です")).toBeInTheDocument();
  });

  it("QR-05 REQ-901 shows non-assertive guidance for durability unknown", async () => {
    const user = userEvent.setup();
    mockRestoreBackup.mockResolvedValueOnce({
      status: "error",
      error: {
        kind: "restore_durability_unknown",
        message: "durability state unknown",
        field: null,
        error_id: null,
        stocktake_recovery: null,
      },
    });

    renderWithClient(<BackupRestorePage />);
    await startRestoreConfirmation(user);
    await user.click(screen.getByRole("button", { name: "7月3日 21:00 の控えに戻す" }));

    expect(await screen.findByText("復元結果を確認できませんでした")).toBeInTheDocument();
    expect(screen.getByText("復元が完了したか確定できませんでした。")).toBeInTheDocument();
    expect(screen.queryByText(/現在のデータには戻しています/)).not.toBeInTheDocument();
  });

  it.each([
    [
      "restore_failed_recovered",
      "バックアップの復元に失敗しました。現在のデータには戻しています。もう一度お試しください。",
    ],
    ["restore_failed_unrecoverable", "再起動が必要です"],
    ["restore_durability_unknown", "復元結果を確認できませんでした"],
  ] as const)(
    "REQ-700 68 §68.7 shows error_id for %s as a separate element",
    async (kind, text) => {
      const user = userEvent.setup();
      mockRestoreBackup.mockResolvedValueOnce(
        cmdError("synthetic restore detail", kind, "E-20260726-153021-a1b2"),
      );

      renderWithClient(<BackupRestorePage />);
      await startRestoreConfirmation(user);
      await user.click(screen.getByRole("button", { name: "7月3日 21:00 の控えに戻す" }));

      expect(await screen.findByText(text)).toBeInTheDocument();
      expect(screen.getByText("（エラーID: E-20260726-153021-a1b2）")).toBeInTheDocument();
      if (kind === "restore_failed_recovered") {
        // §68.7: restore_failed_recovered の後は復元の card が未選択（再試行は選び直して確かめから）
        expect(
          screen.getByText("一覧から戻したい控えを選ぶと、内容と確認手順を表示します。"),
        ).toBeInTheDocument();
        expect(screen.queryByRole("button", { name: "復元の確認へ進む" })).not.toBeInTheDocument();
      }
    },
  );

  it("QR-05 REQ-901 shows restart guidance and disables operations on double failure", async () => {
    const user = userEvent.setup();
    mockRestoreBackup.mockResolvedValueOnce(
      cmdError(
        "バックアップの復元に失敗し、DB接続の復旧もできませんでした。アプリを再起動してください",
        "restore_failed_unrecoverable",
      ),
    );

    renderWithClient(<BackupRestorePage />);
    await startRestoreConfirmation(user);
    await user.click(screen.getByRole("button", { name: "7月3日 21:00 の控えに戻す" }));

    expect(await screen.findByText("再起動が必要です")).toBeInTheDocument();
    expect(screen.getByText("アプリを閉じて、もう一度開いてください")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "今すぐバックアップを作成" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "保存先を選ぶ" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "この控えに戻す" })).toBeDisabled();
  });

  // SPEC-COLOR-EMPHASIS-RT-1 / D-CE2（main wiring）: 常に危険・失敗のまま残る Alert に、
  // 部品が描く三角 icon が 1 つだけ出る（site の明示の icon と二重にならない）。
  it("D-CE2: the fatal restore alert is the soft destructive alert with exactly one icon", async () => {
    const user = userEvent.setup();
    mockRestoreBackup.mockResolvedValueOnce(
      cmdError("synthetic fatal restore failure", "restore_failed_unrecoverable"),
    );

    renderWithClient(<BackupRestorePage />);
    await startRestoreConfirmation(user);
    await user.click(screen.getByRole("button", { name: "7月3日 21:00 の控えに戻す" }));

    const alert = (await screen.findByText("再起動が必要です")).closest('[data-slot="alert"]');
    expect(alert).toHaveAttribute("data-variant", "destructive");
    expect(alert).toHaveClass("bg-destructive-soft", "border-destructive");
    expect(alert?.querySelectorAll("svg")).toHaveLength(1);
  });

  it.each([
    ["restore_failed_unrecoverable", "再起動が必要です"],
    ["restore_durability_unknown", "復元結果を確認できませんでした"],
  ] as const)(
    "QR-05 REQ-901 stops auto backup checks after double failure (%s)",
    async (kind, title) => {
      vi.useFakeTimers({ shouldAdvanceTime: true });
      const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
      mockCheckAutoBackup.mockResolvedValue(ok(false));
      mockRestoreBackup.mockResolvedValueOnce(cmdError("synthetic fatal restore failure", kind));

      renderWithClient(<PageWithAutoBackupCheck />);
      await startRestoreConfirmation(user);
      await user.click(screen.getByRole("button", { name: "7月3日 21:00 の控えに戻す" }));

      expect(await screen.findByText(title)).toBeInTheDocument();
      const callsAtFatal = mockCheckAutoBackup.mock.calls.length;

      await vi.advanceTimersByTimeAsync(60_000);

      expect(mockCheckAutoBackup).toHaveBeenCalledTimes(callsAtFatal);
    },
  );

  it.each([
    ["成功", () => mockRestoreBackup.mockResolvedValueOnce(ok(RESTORED))],
    [
      "restore_failed_recovered",
      () =>
        mockRestoreBackup.mockResolvedValueOnce(
          cmdError("synthetic recovered failure", "restore_failed_recovered"),
        ),
    ],
    ["IPC の例外", () => mockRestoreBackup.mockRejectedValueOnce(new Error("synthetic ipc"))],
  ] as const)(
    "REQ-901 / UI-11b-D13: fatal でない結果の後は再開する（%s）",
    async (_label, arrangeRestore) => {
      vi.useFakeTimers({ shouldAdvanceTime: true });
      const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
      arrangeRestore();

      renderWithClient(<PageWithAutoBackupCheck />);
      await startRestoreConfirmation(user);
      await user.click(screen.getByRole("button", { name: "7月3日 21:00 の控えに戻す" }));
      await waitFor(() => {
        expect(mockRestoreBackup).toHaveBeenCalledTimes(1);
      });
      await waitFor(() => {
        expect(screen.getByRole("button", { name: "この控えに戻す" })).toBeEnabled();
      });
      const callsAfterRestore = mockCheckAutoBackup.mock.calls.length;

      await vi.advanceTimersByTimeAsync(60_000);

      expect(mockCheckAutoBackup).toHaveBeenCalledTimes(callsAfterRestore + 1);
    },
  );

  it("QR-05 REQ-901 clears query cache and navigates home after restore success", async () => {
    const user = userEvent.setup();
    const { clearSpy } = renderWithClient(<BackupRestorePage />);
    productListSelection.set(["P51"]);

    await startRestoreConfirmation(user);
    await user.click(screen.getByRole("button", { name: "7月3日 21:00 の控えに戻す" }));

    await waitFor(() => {
      expect(clearSpy).toHaveBeenCalled();
    });
    expect(mockNavigate).toHaveBeenCalledWith({ to: "/" });
    // 68 UI-11b-D4・50 §50.6: DB 全体が入れ替わるので、商品一覧の印刷する品の選択も消す
    expect(productListSelection.get()).toEqual([]);
    // primary path (navigate 成功) は home Alert に一本化し、toast との二重通知にしない。
    expect(mockToastSuccess).not.toHaveBeenCalled();
  });

  it("test_ui11b_d11_sets_restore_success_pending_flag_before_navigate", async () => {
    const user = userEvent.setup();
    renderWithClient(<BackupRestorePage />);

    await startRestoreConfirmation(user);
    await user.click(screen.getByRole("button", { name: "7月3日 21:00 の控えに戻す" }));

    await waitFor(() => {
      expect(mockNavigate).toHaveBeenCalledWith({ to: "/" });
    });
    // producer が flag を set 済みであることを consumer 相当の consume で確認する
    // (このテストの consume 自体が flag を消費するため、本 assertion が最終確認)。
    expect(consumeRestoreSuccessPending()).toBe(true);
    // 43 §43.9 の結果（控えの採番表からの再開・欠落品）も、ホームの案内へ同じ一回きりの形で渡す
    expect(consumeRestoreResult()).toEqual(RESTORED);
    expect(consumeRestoreResult()).toBeNull();
  });

  it("test_ui11b_d11_clears_restore_success_pending_flag_when_navigate_rejects", async () => {
    const user = userEvent.setup();
    mockNavigate.mockRejectedValueOnce(new Error("synthetic navigate rejection"));
    renderWithClient(<BackupRestorePage />);

    await startRestoreConfirmation(user);
    await user.click(screen.getByRole("button", { name: "7月3日 21:00 の控えに戻す" }));

    await waitFor(() => {
      expect(mockNavigate).toHaveBeenCalledWith({ to: "/" });
    });
    // navigate reject 後は次回到達での誤表示を防ぐため flag が消去されている。
    expect(consumeRestoreSuccessPending()).toBe(false);
    // home Alert を出せない reject fallback として、成功 feedback の toast が発火する
    // （無通知への劣化を防ぐ。coordinator 裁定 2026-08-03、要裁定 #2 是正）。
    expect(mockToastSuccess).toHaveBeenCalledWith("バックアップから復元しました");
  });

  it("test_ui11b_req907_shows_backup_time_and_peel_guidance_on_restore_page_when_navigate_rejects", async () => {
    // REQ-907 / 68 §68.7 `restore_succeeded`（Final round 1 の Codex P2-15）: 控えの採番表から再開した復元で
    // ホームへの遷移が失敗しても、控えの日時と剥がす案内を復元画面で出す（ホームの案内は 1 回だけの flag で、消すと出ない）
    const user = userEvent.setup();
    mockRestoreBackup.mockResolvedValueOnce(
      ok({ ...RESTORED, used_backup_allocation: true, backup_created_at: "2026-12-01 09:30:00" }),
    );
    mockNavigate.mockRejectedValueOnce(new Error("synthetic navigate rejection"));
    renderWithClient(<BackupRestorePage />);

    await startRestoreConfirmation(user);
    await user.click(screen.getByRole("button", { name: "7月3日 21:00 の控えに戻す" }));

    expect(
      await screen.findByText(
        /戻した控えは 2026-12-01 09:30:00 のものです。それより後に発行したラベルは以前からある商品も含めて剥がしてください/,
      ),
    ).toBeInTheDocument();
    expect(screen.queryByText(/バックアップの復元に失敗しました/)).not.toBeInTheDocument();
    expect(consumeRestoreSuccessPending()).toBe(false);
  });

  it("QR-05 REQ-901 shows created backup file path after manual backup", async () => {
    const user = userEvent.setup();

    renderWithClient(<BackupRestorePage />);
    await screen.findByRole("heading", { name: "バックアップ・復元" });

    await user.click(screen.getByRole("button", { name: "今すぐバックアップを作成" }));

    expect(await screen.findByText("バックアップを作成しました")).toBeInTheDocument();
    expect(
      screen.getByText("保存先: /tmp/backups/inventory_backup_20260706_100000.db"),
    ).toBeInTheDocument();
  });

  it("QR-05 REQ-901 updates backup_path only from directory picker", async () => {
    const user = userEvent.setup();
    mockOpen.mockResolvedValueOnce(null).mockResolvedValueOnce("/tmp/new-backups");

    renderWithClient(<BackupRestorePage />);
    await screen.findByRole("heading", { name: "バックアップ・復元" });

    expect(screen.queryByRole("textbox", { name: "現在の保存先" })).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "保存先を選ぶ" }));
    expect(mockUpdateSetting).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: "保存先を選ぶ" }));
    await waitFor(() => {
      expect(mockUpdateSetting).toHaveBeenCalledWith({
        key: "backup_path",
        value: "/tmp/new-backups",
      });
    });
    expect(mockOpen).toHaveBeenCalledWith({ directory: true, multiple: false });
  });

  it("REQ-901 / MNT-01-D3: 保存日数に 0 を入れて離れると、保存されず理由がその場に出る", async () => {
    const user = userEvent.setup();
    mockUpdateSetting.mockResolvedValueOnce({
      status: "error",
      error: {
        kind: "validation",
        message: "保存日数は 1 以上の整数で入れてください",
        field: null,
        error_id: null,
        stocktake_recovery: null,
      },
    });

    renderWithClient(<BackupRestorePage />);
    const field = await screen.findByLabelText("保存日数");
    await user.clear(field);
    await user.type(field, "0");
    await user.tab();

    expect(await screen.findByText("保存日数は 1 以上の整数で入れてください")).toBeInTheDocument();
    expect(mockUpdateSetting).toHaveBeenCalledWith({ key: "backup_retention_days", value: "0" });
    expect(mockToastSuccess).not.toHaveBeenCalled();
    expect(screen.queryByText("設定を保存しました")).not.toBeInTheDocument();
    // 入れた値は欄に残し、その場で直せるようにする（time の欄と同じ作り）
    expect(field).toHaveValue(0);
  });

  it("REQ-901 / MNT-01-D3: 保存日数に 7 を入れて離れると保存される", async () => {
    const user = userEvent.setup();

    renderWithClient(<BackupRestorePage />);
    const field = await screen.findByLabelText("保存日数");
    await user.clear(field);
    await user.type(field, "7");
    await user.tab();

    await waitFor(() => {
      expect(mockUpdateSetting).toHaveBeenCalledWith({ key: "backup_retention_days", value: "7" });
    });
    expect(await screen.findByText("設定を保存しました")).toBeInTheDocument();
  });

  it("QR-05 REQ-901 shows effective backup dir returned by backend", async () => {
    renderWithClient(<BackupRestorePage />);
    await screen.findByRole("heading", { name: "バックアップ・復元" });

    expect(await screen.findByText("/tmp/backups")).toBeInTheDocument();
  });

  it("QR-05 REQ-901 shows fallback note when backup_path is unset", async () => {
    mockGetSettings.mockResolvedValue(
      ok([
        { key: "backup_enabled", value: "1", updated_at: "2026-07-06T00:00:00" },
        { key: "backup_time", value: "23:00", updated_at: "2026-07-06T00:00:00" },
        { key: "backup_path", value: "", updated_at: "2026-07-06T00:00:00" },
        { key: "backup_retention_days", value: "3", updated_at: "2026-07-06T00:00:00" },
      ]),
    );
    mockGetEffectiveBackupDir.mockResolvedValue(ok("/home/user/.local/share/app/backups"));

    renderWithClient(<BackupRestorePage />);
    await screen.findByRole("heading", { name: "バックアップ・復元" });

    expect(await screen.findByText("/home/user/.local/share/app/backups")).toBeInTheDocument();
    expect(
      screen.getByText("保存先が未設定のためアプリ既定フォルダに保存されます"),
    ).toBeInTheDocument();
  });

  it("QR-05 REQ-901 hides effective backup dir row when the fetch fails", async () => {
    mockGetEffectiveBackupDir.mockResolvedValue(cmdError("実効保存先を取得できませんでした"));

    renderWithClient(<BackupRestorePage />);
    await screen.findByRole("heading", { name: "バックアップ・復元" });
    await screen.findByRole("button", { name: "保存先を選ぶ" });

    expect(screen.queryByText("現在の保存先")).not.toBeInTheDocument();
    expect(
      screen.queryByText("保存先が未設定のためアプリ既定フォルダに保存されます"),
    ).not.toBeInTheDocument();
    // 他機能（手動バックアップ）は取得失敗の影響を受けない
    expect(screen.getByRole("button", { name: "今すぐバックアップを作成" })).toBeEnabled();
  });
});

describe("復元の前の控えの確かめ (REQ-901 / UI-11b-D15)", () => {
  it("REQ-901 / UI-11b-D15: 戻せる控えの詳細に確かめの結果を出し、同じ path を確かめと復元に渡す", async () => {
    const user = userEvent.setup();
    renderWithClient(<BackupRestorePage />);

    await startRestoreConfirmation(user);
    expect(screen.getByText("この控えは戻せます")).toBeInTheDocument();
    expect(screen.getByText("商品の数: 37 件")).toBeInTheDocument();
    expect(screen.getByText("最後の記録: 7月3日 20:47")).toBeInTheDocument();
    expect(mockInspectBackup).toHaveBeenCalledWith({
      backup_path: "/tmp/backups/inventory_backup_20260703_210000.db",
    });

    await user.click(screen.getByRole("button", { name: "7月3日 21:00 の控えに戻す" }));
    await waitFor(() => {
      expect(mockRestoreBackup).toHaveBeenCalledWith({
        backup_path: "/tmp/backups/inventory_backup_20260703_210000.db",
      });
    });
  });

  it("REQ-901 / UI-11b-D15: 商品の数 0 は「0 件」と出し、取れない値の行は出さない", async () => {
    const user = userEvent.setup();
    mockInspectBackup.mockResolvedValue(
      ok(makeInspection({ product_count: 0, last_operation_at: null })),
    );
    renderWithClient(<BackupRestorePage />);

    await openRestoreDetail(user);
    expect(screen.getByText("この控えは戻せます")).toBeInTheDocument();
    expect(screen.getByText("商品の数: 0 件")).toBeInTheDocument();
    expect(screen.queryByText(/^最後の記録:/)).not.toBeInTheDocument();
  });

  it("REQ-901 / UI-11b-D15: 商品の数が取れない控えは商品の数の行を出さない", async () => {
    const user = userEvent.setup();
    mockInspectBackup.mockResolvedValue(ok(makeInspection({ product_count: null })));
    renderWithClient(<BackupRestorePage />);

    await openRestoreDetail(user);
    expect(screen.queryByText(/^商品の数:/)).not.toBeInTheDocument();
    expect(screen.getByText("最後の記録: 7月3日 20:47")).toBeInTheDocument();
  });

  it("REQ-901 / UI-11b-D13 / §68.7: 成功の後の処理が throw しても release は 1 回（別の復元の停止を外さない）で、失敗と表示しない", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    const { clearSpy } = renderWithClient(<PageWithAutoBackupCheck />);
    clearSpy.mockImplementation(() => {
      throw new Error("synthetic clear failure");
    });

    await startRestoreConfirmation(user);
    // 前の画面で始めた別の復元がまだ実行中（復元の理由を 1 つ持つ）
    holdAutoBackupCheckForRestore();
    await user.click(screen.getByRole("button", { name: "7月3日 21:00 の控えに戻す" }));
    await waitFor(() => {
      expect(clearSpy).toHaveBeenCalled();
    });
    await waitFor(() => {
      expect(screen.getByRole("button", { name: "この控えに戻す" })).toBeEnabled();
    });
    const callsAfterRestore = mockCheckAutoBackup.mock.calls.length;
    // §68.7: CMD の Ok の後の失敗は復元の失敗・元に戻した、と表示しない。成功の feedback を出す
    expect(screen.queryByText(/バックアップの復元に失敗しました/)).not.toBeInTheDocument();
    expect(mockToastSuccess).toHaveBeenCalledWith("バックアップから復元しました");
    expect(consumeRestoreSuccessPending()).toBe(false);

    await vi.advanceTimersByTimeAsync(120_000);

    // release が 1 回だけ: 2 回なら別の復元の理由まで外れて確認が走る
    expect(mockCheckAutoBackup).toHaveBeenCalledTimes(callsAfterRestore);
  });

  it("REQ-901 / UI-11b-D15: 確かめの間（確認の待ちと inspectBackup の解決まで）は文言を出し、操作を押せない", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    const pendingCheck = deferred<CheckResult>();
    const pendingInspect = deferred<Awaited<ReturnType<typeof commands.inspectBackup>>>();
    mockCheckAutoBackup.mockReturnValueOnce(pendingCheck.promise);
    mockInspectBackup.mockReturnValueOnce(pendingInspect.promise);

    const { queryClient } = renderWithClient(<PageWithAutoBackupCheck />);
    const invalidateSpy = vi.spyOn(queryClient, "invalidateQueries");
    try {
      await screen.findByText("7月3日 21:00");
      await vi.advanceTimersByTimeAsync(60_000);
      expect(mockCheckAutoBackup).toHaveBeenCalledTimes(1);

      await user.click(screen.getByRole("button", { name: "この控えに戻す" }));
      expect(screen.getByText("控えを確かめています")).toBeInTheDocument();
      expect(mockInspectBackup).not.toHaveBeenCalled();
      expect(screen.getByRole("button", { name: "閉じる" })).toBeDisabled();
      expect(screen.getByRole("button", { name: "今すぐバックアップを作成" })).toBeDisabled();
      expect(screen.getByRole("button", { name: "この控えに戻す" })).toBeDisabled();

      const listInvalidatesBefore = listInvalidateCount(invalidateSpy);
      pendingCheck.resolve(ok(true));
      await waitFor(() => {
        expect(mockInspectBackup).toHaveBeenCalledTimes(1);
      });
      expect(mockToastSuccess).not.toHaveBeenCalled();
      expect(listInvalidateCount(invalidateSpy)).toBe(listInvalidatesBefore);

      // inspectBackup の未解決の間も続く
      expect(screen.getByText("控えを確かめています")).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "閉じる" })).toBeDisabled();
      expect(screen.getByRole("button", { name: "今すぐバックアップを作成" })).toBeDisabled();
      await user.click(screen.getByRole("button", { name: "今すぐバックアップを作成" }));
      expect(mockCreateBackup).not.toHaveBeenCalled();
      expect(mockInspectBackup).toHaveBeenCalledTimes(1);

      pendingInspect.resolve(ok(makeInspection()));
      expect(await screen.findByText("この控えは戻せます")).toBeInTheDocument();
      expect(screen.queryByText("控えを確かめています")).not.toBeInTheDocument();
      expect(screen.getByRole("button", { name: "閉じる" })).toBeEnabled();
    } finally {
      pendingCheck.resolve(ok(false));
      pendingInspect.resolve(ok(makeInspection()));
      await vi.advanceTimersByTimeAsync(0);
    }
  });
});

it("SC3 / QR-05 / D-CE3: latest backup is an emphasis badge filled with warning-emphasis", async () => {
  renderWithClient(<BackupRestorePage />);
  const latest = await screen.findByText("最新");
  expect(latest).toHaveClass("border-warning", "bg-warning-emphasis", "text-primary-foreground");
  expect(latest).not.toHaveClass("bg-primary");
  expect(latest).not.toHaveAttribute("data-tone");
});

it("⑮ SC4: 確定済みの操作説明を全文表示する", () => {
  renderWithClient(<BackupRestorePage />);
  expect(
    screen.getByText(
      "アプリのデータ全体をまとめて保存し、必要なときに元に戻すためのページです。自動バックアップの時刻を設定したり、今すぐ手動でバックアップを作成したり、保存先を選んだりできます。過去のバックアップから復元すると現在の記録は元に戻せませんが、復元の前には自動で今の状態のバックアップが作られます。",
    ),
  ).toBeInTheDocument();
});

describe("控えを選んで確かめる の file 名の表示 (REQ-901 / UI-11b-D15・§68.9)", () => {
  it("REQ-901 / §68.9: 作成日時が取れない file は日時を作り出さず file 名を出す", async () => {
    const user = userEvent.setup();
    mockDefaultCommands();
    mockOpen.mockResolvedValueOnce("/media/usb/inventory.db");
    mockInspectBackup.mockResolvedValue(
      ok(makeInspection({ file_name: "inventory.db", created_at: null })),
    );
    renderWithClient(<BackupRestorePage />);

    await user.click(await screen.findByRole("button", { name: "控えを選んで確かめる" }));
    expect(await screen.findByText("inventory.db の控え")).toBeInTheDocument();
    expect(mockInspectBackup).toHaveBeenCalledWith({ backup_path: "/media/usb/inventory.db" });

    await user.click(screen.getByRole("button", { name: "復元の確認へ進む" }));
    const dialog = await screen.findByRole("alertdialog", { name: "元に戻せません" });
    expect(
      within(dialog).getByText(
        "inventory.db の控えに戻します。この控えより後に記録した内容は消えます。",
      ),
    ).toBeInTheDocument();
    expect(
      within(dialog).getByRole("button", { name: "inventory.db の控えに戻す" }),
    ).toBeInTheDocument();
    expect(document.body.textContent).not.toMatch(/Invalid Date|1月1日 0:00|1月1日 00:00/);
  });
});

describe("復元の後に直す品の対応済みの保存と再訪 (REQ-907 / UI-11b、68 §68.4、Test Plan restore_missing)", () => {
  // 行の形は 43 §43.9（復元の前の値の 1 組 `previous` を持つ）
  const PREVIOUS: NonNullable<RestoreMissingProduct["previous"]> = {
    name: "毛糸 赤",
    jan_code: null,
    department_name: "毛糸",
    supplier_name: null,
    selling_price: 500,
    cost_price_centi: 300,
    tax_rate: "10",
    stock_unit: "pcs",
    stock_quantity: 0,
    stock_range: null,
    maker_code: null,
    pos_stock_sync: true,
    is_discontinued: false,
  };
  const RED: RestoreMissingProduct = {
    product_code: "2402000010016",
    instore_code: "2402000010016",
    has_reservation: true,
    previous: PREVIOUS,
  };
  const BLUE: RestoreMissingProduct = {
    ...RED,
    product_code: "2402000020015",
    instore_code: "2402000020015",
    previous: { ...PREVIOUS, name: "毛糸 青" },
  };

  function settingsWith(entries: RestoreMissingProduct[]) {
    return ok([
      { key: "backup_enabled", value: "1", updated_at: "2026-07-06T00:00:00" },
      { key: "backup_path", value: "/tmp/backups", updated_at: "2026-07-06T00:00:00" },
      {
        key: RESTORE_MISSING_PRODUCTS_KEY,
        value: JSON.stringify(entries),
        updated_at: "2026-07-06T00:00:00",
      },
    ]);
  }

  it("REQ-907 / 68 §68.4: 対応済みの保存が保留の間は別の行の操作と復元を待たせ、保存が済むと選んだ行だけ消えて再び進める", async () => {
    const user = userEvent.setup();
    let stored = [RED, BLUE];
    mockGetSettings.mockImplementation(() => Promise.resolve(settingsWith(stored)));
    mockGetProduct.mockResolvedValue(cmdError("商品が見つかりません", "not_found"));
    const save = deferred<Awaited<ReturnType<typeof commands.updateSetting>>>();
    mockUpdateSetting.mockReturnValueOnce(save.promise);

    renderWithClient(<BackupRestorePage />);
    // 復元の card を「復元の確認へ進む」まで進めておく
    await openRestoreDetail(user);
    const proceed = screen.getByRole("button", { name: "復元の確認へ進む" });
    const selectBackup = screen.getByRole("button", { name: "この控えに戻す" });
    const reregisterOther = screen.getByRole("button", { name: "毛糸 青 を登録し直す" });
    await waitFor(() => {
      expect(reregisterOther).toBeEnabled();
    });

    // 予約ありの品の「対応したので一覧から外す」は「くわしく見る」の中（TD-1279）
    for (const details of screen.getAllByRole("button", { name: "くわしく見る" })) {
      await user.click(details);
    }
    await user.click(screen.getByRole("button", { name: "対応したので一覧から外す: 毛糸 赤" }));

    // 保存が保留の間: 復元へ進む 2 つの入口と、別の行の操作を押せない
    await waitFor(() => {
      expect(proceed).toBeDisabled();
    });
    expect(selectBackup).toBeDisabled();
    expect(reregisterOther).toBeDisabled();
    expect(
      screen.getByRole("button", { name: "対応したので一覧から外す: 毛糸 青" }),
    ).toBeDisabled();
    mockInspectBackup.mockClear();
    await user.click(proceed);
    await user.click(selectBackup);
    expect(mockCreateBackup).not.toHaveBeenCalled();
    expect(mockInspectBackup).not.toHaveBeenCalled();
    expect(mockRestoreBackup).not.toHaveBeenCalled();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(mockUpdateSetting).toHaveBeenCalledTimes(1);
    expect(mockUpdateSetting).toHaveBeenCalledWith({
      key: RESTORE_MISSING_PRODUCTS_KEY,
      value: JSON.stringify([BLUE]),
    });

    // 保存が済む: 選んだ行だけ消え、復元へ進める
    stored = [BLUE];
    save.resolve(ok(null));
    expect(await screen.findByText("復元の後に直す品（残り 1 件）")).toBeInTheDocument();
    expect(screen.queryByText(/毛糸 赤/)).not.toBeInTheDocument();
    await waitFor(() => {
      expect(proceed).toBeEnabled();
    });
    await user.click(proceed);
    expect(await screen.findByRole("alertdialog")).toBeInTheDocument();
    expect(mockCreateBackup).toHaveBeenCalledTimes(1);
  });

  async function leaveWhileRemovingRed() {
    const user = userEvent.setup();
    const save = deferred<Awaited<ReturnType<typeof commands.updateSetting>>>();
    mockUpdateSetting.mockReturnValueOnce(save.promise);
    mockGetProduct.mockResolvedValue(cmdError("商品が見つかりません", "not_found"));
    mockGetSettings.mockResolvedValueOnce(settingsWith([RED, BLUE]));
    const { queryClient, rerender } = renderWithClient(<BackupRestorePage />);
    await user.click((await screen.findAllByRole("button", { name: "くわしく見る" }))[0]);
    await user.click(screen.getByRole("button", { name: "対応したので一覧から外す: 毛糸 赤" }));
    expect(mockUpdateSetting).toHaveBeenCalledWith({
      key: RESTORE_MISSING_PRODUCTS_KEY,
      value: JSON.stringify([BLUE]),
    });
    rerender(null);
    return { queryClient, rerender, save, user };
  }

  it.each(["保存中", "読直し失敗後"])(
    "REQ-907 / 68 §68.4: 赤を外す%sは青の再照会も止め、一覧の読直し成功で再開する",
    async (phase) => {
      const { rerender, save, user } = await leaveWhileRemovingRed();
      const lookupFailed = cmdError("青の照会に失敗しました");
      const notFound = cmdError("商品が見つかりません", "not_found");
      mockGetProduct.mockImplementation((code) =>
        Promise.resolve(code === BLUE.product_code ? lookupFailed : notFound),
      );
      mockGetSettings
        .mockResolvedValueOnce(settingsWith([RED, BLUE]))
        .mockResolvedValueOnce(cmdError("一覧を取得できません"))
        .mockResolvedValueOnce(settingsWith([BLUE]));
      rerender(<BackupRestorePage />);
      const retry = await screen.findByRole("button", { name: "もう一度確かめる" });
      if (phase === "読直し失敗後") {
        save.resolve(ok(null));
        await screen.findByText("最新の一覧を読めませんでした");
      }
      expect(retry).toBeDisabled();
      const calls = mockGetProduct.mock.calls.length;
      await user.click(retry);
      expect(mockGetProduct).toHaveBeenCalledTimes(calls);
      expect(mockUpdateSetting).toHaveBeenCalledTimes(1);
      if (phase === "保存中") {
        save.resolve(ok(null));
        await screen.findByText("最新の一覧を読めませんでした");
      }
      await user.click(screen.getByRole("button", { name: "一覧を読み直す" }));
      await screen.findByText("復元の後に直す品（残り 1 件）");
      const enabled = screen.getByRole("button", { name: "もう一度確かめる" });
      expect(enabled).toBeEnabled();
      mockGetProduct.mockResolvedValue(notFound);
      await user.click(enabled);
      expect(await screen.findByRole("button", { name: "毛糸 青 を登録し直す" })).toBeEnabled();
      expect(mockGetProduct).toHaveBeenLastCalledWith(BLUE.product_code);
    },
  );

  async function removeLastBlue(user: ReturnType<typeof userEvent.setup>) {
    expect(screen.queryByText(/毛糸 赤/)).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "対応したので一覧から外す: 毛糸 青" }));
    expect(mockUpdateSetting).toHaveBeenLastCalledWith({
      key: RESTORE_MISSING_PRODUCTS_KEY,
      value: "[]",
    });
    expect(await screen.findByText("復元の後に直す品は 0 件です")).toBeInTheDocument();
  }

  it("REQ-907 / 68 §68.4: 赤の保存中に再訪して設定が読めても、保存と読み直しが済むまで青の操作と復元を待たせる", async () => {
    const { queryClient, rerender, save, user } = await leaveWhileRemovingRed();
    const reload = deferred<Awaited<ReturnType<typeof commands.getSettings>>>();
    mockGetSettings
      .mockResolvedValueOnce(settingsWith([RED, BLUE]))
      .mockReturnValueOnce(reload.promise)
      .mockResolvedValueOnce(settingsWith([BLUE]))
      .mockResolvedValueOnce(settingsWith([]));
    rerender(<BackupRestorePage />);
    await waitFor(() => {
      expect(mockGetSettings).toHaveBeenCalledTimes(2);
      expect(queryClient.isFetching({ queryKey: queryKeys.backupRestore.settings() })).toBe(0);
    });
    await user.click(screen.getAllByRole("button", { name: "くわしく見る" })[1]);
    const removeBlue = screen.getByRole("button", { name: "対応したので一覧から外す: 毛糸 青" });
    const restore = screen.getByRole("button", { name: "この控えに戻す" });
    expect(removeBlue).toBeDisabled();
    expect(screen.getByRole("button", { name: "毛糸 青 を登録し直す" })).toBeDisabled();
    expect(restore).toBeDisabled();
    expect(screen.getByRole("button", { name: "控えを選んで確かめる" })).toBeDisabled();
    await user.click(removeBlue);
    await user.click(restore);
    expect(mockUpdateSetting).toHaveBeenCalledTimes(1);
    expect(mockInspectBackup).not.toHaveBeenCalled();

    save.resolve(ok(null));
    await waitFor(() => {
      expect(mockGetSettings).toHaveBeenCalledTimes(3);
    });
    expect(removeBlue).toBeDisabled();
    expect(restore).toBeDisabled();
    reload.resolve(cmdError("設定を読めません"));
    expect(await screen.findByText("最新の一覧を読めませんでした")).toBeInTheDocument();
    expect(await screen.findByText(/一覧は保存できました/)).toBeInTheDocument();
    expect(removeBlue).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "一覧を読み直す" }));
    expect(await screen.findByText("復元の後に直す品（残り 1 件）")).toBeInTheDocument();
    expect(restore).toBeEnabled();
    await removeLastBlue(user);
    rerender(null);
    rerender(<BackupRestorePage />);
    expect(screen.queryByText("復元の後に直す品は 0 件です")).not.toBeInTheDocument();
  });

  it("REQ-907 / 68 §68.4: 赤の保存中にキャッシュが消えて再訪したとき、保存前に始めた読取りの遅い応答を使わない", async () => {
    const { queryClient, rerender, save, user } = await leaveWhileRemovingRed();
    queryClient.removeQueries({ queryKey: queryKeys.backupRestore.settings() });
    const beforeSave = deferred<Awaited<ReturnType<typeof commands.getSettings>>>();
    mockGetSettings
      .mockReturnValueOnce(beforeSave.promise)
      .mockResolvedValueOnce(settingsWith([BLUE]))
      .mockResolvedValueOnce(settingsWith([]));
    rerender(<BackupRestorePage />);
    expect(mockGetSettings).toHaveBeenCalledTimes(2);
    save.resolve(ok(null));
    expect(await screen.findByText("復元の後に直す品（残り 1 件）")).toBeInTheDocument();
    beforeSave.resolve(settingsWith([RED, BLUE]));
    await user.click(screen.getByRole("button", { name: "くわしく見る" }));
    await removeLastBlue(user);
  });

  it("REQ-907 / 68 §68.4: 赤の保存中に再訪して保存が失敗したら、2 件を残して理由を示し再試行できる", async () => {
    const { rerender, save, user } = await leaveWhileRemovingRed();
    mockGetSettings
      .mockResolvedValueOnce(settingsWith([RED, BLUE]))
      .mockResolvedValueOnce(settingsWith([BLUE]));
    rerender(<BackupRestorePage />);
    await user.click(screen.getAllByRole("button", { name: "くわしく見る" })[0]);
    save.resolve(cmdError("設定を書き込めません"));
    expect(await screen.findByText("一覧を保存できませんでした")).toBeInTheDocument();
    expect(screen.getByText(/設定を書き込めません/)).toBeInTheDocument();
    expect(screen.getByText("復元の後に直す品（残り 2 件）")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "この控えに戻す" })).toBeEnabled();
    await user.click(screen.getByRole("button", { name: "対応したので一覧から外す: 毛糸 赤" }));
    expect(mockUpdateSetting).toHaveBeenCalledTimes(2);
    expect(mockUpdateSetting).toHaveBeenLastCalledWith({
      key: RESTORE_MISSING_PRODUCTS_KEY,
      value: JSON.stringify([BLUE]),
    });
    expect(await screen.findByText("復元の後に直す品（残り 1 件）")).toBeInTheDocument();
    expect(screen.queryByText("一覧を保存できませんでした")).not.toBeInTheDocument();
  });

  it("REQ-907 / 68 §68.4: 画面を離れたまま赤の保存が済んでも設定を読み直す", async () => {
    const { queryClient, save } = await leaveWhileRemovingRed();
    const updated = settingsWith([BLUE]);
    mockGetSettings.mockResolvedValueOnce(updated);
    save.resolve(ok(null));
    await waitFor(() => {
      expect(queryClient.getQueryData(queryKeys.backupRestore.settings())).toEqual(updated.data);
    });
  });

  it("REQ-907 / 68 §68.4: 赤を外した後の読み直しが再訪しても失敗する間は、青を外して赤を書き戻せない", async () => {
    const user = userEvent.setup();
    mockGetProduct.mockResolvedValue(cmdError("商品が見つかりません", "not_found"));
    mockGetSettings
      .mockResolvedValueOnce(settingsWith([RED, BLUE]))
      .mockResolvedValue(cmdError("設定を読めません"));
    const { queryClient, rerender } = renderWithClient(<BackupRestorePage />);
    await user.click((await screen.findAllByRole("button", { name: "くわしく見る" }))[0]);
    await user.click(screen.getByRole("button", { name: "対応したので一覧から外す: 毛糸 赤" }));
    expect(await screen.findByText("最新の一覧を読めませんでした")).toBeInTheDocument();
    const blueOnly = { key: RESTORE_MISSING_PRODUCTS_KEY, value: JSON.stringify([BLUE]) };
    expect(mockUpdateSetting).toHaveBeenCalledWith(blueOnly);

    // 画面を離れて戻っても、アプリの QueryClient は同じ。
    rerender(null);
    rerender(<BackupRestorePage />);
    await waitFor(() => {
      expect(mockGetSettings).toHaveBeenCalledTimes(3);
      expect(queryClient.isFetching({ queryKey: queryKeys.backupRestore.settings() })).toBe(0);
    });
    await user.click(screen.getAllByRole("button", { name: "くわしく見る" })[1]);
    const removeBlue = screen.getByRole("button", { name: "対応したので一覧から外す: 毛糸 青" });
    await user.click(removeBlue);
    expect(mockUpdateSetting.mock.calls).toEqual([[blueOnly]]);
    expect(removeBlue).toBeDisabled();

    mockGetSettings.mockResolvedValueOnce(settingsWith([BLUE])).mockResolvedValue(settingsWith([]));
    await user.click(screen.getByRole("button", { name: "一覧を読み直す" }));
    expect(await screen.findByText("復元の後に直す品（残り 1 件）")).toBeInTheDocument();
    await removeLastBlue(user);
  });

  it("REQ-907 / 68 §68.4: 直後の再訪でも設定を読み直し、返事を待つ間は前の一覧を保存できない", async () => {
    const user = userEvent.setup();
    const next = deferred<Awaited<ReturnType<typeof commands.getSettings>>>();
    mockGetProduct.mockResolvedValue(cmdError("商品が見つかりません", "not_found"));
    mockGetSettings
      .mockResolvedValueOnce(settingsWith([RED, BLUE]))
      .mockReturnValueOnce(next.promise);
    const { queryClient, rerender } = renderWithClient(<BackupRestorePage />);
    expect(await screen.findByText("復元の後に直す品（残り 2 件）")).toBeInTheDocument();
    rerender(null);
    queryClient.setQueryDefaults(queryKeys.backupRestore.settings(), { staleTime: 60_000 });
    rerender(<BackupRestorePage />);
    expect(mockGetSettings).toHaveBeenCalledTimes(2);
    await user.click(screen.getAllByRole("button", { name: "くわしく見る" })[1]);
    const removeBlue = screen.getByRole("button", { name: "対応したので一覧から外す: 毛糸 青" });
    expect(removeBlue).toBeDisabled();
    next.resolve(settingsWith([BLUE]));
    expect(await screen.findByText("復元の後に直す品（残り 1 件）")).toBeInTheDocument();
    expect(removeBlue).toBeEnabled();
  });

  it("REQ-901 / UI-11b-D17（sales_reimport）: 設定の取得全体の失敗では売上の取込みの項目を出さず、取得の失敗と再読込を出し、読めると項目が出る", async () => {
    const user = userEvent.setup();
    // 正常な印も届かない（68 §68.11 の初期読込失敗）
    mockGetSettings.mockResolvedValueOnce(cmdError("設定を読めません"));
    renderWithClient(<BackupRestorePage />);

    expect(await screen.findByText("バックアップ情報を取得できませんでした")).toBeInTheDocument();
    expect(screen.queryByText(/売上を取り込んでください/)).not.toBeInTheDocument();
    expect(screen.queryByText(/復元の後に直す品/)).not.toBeInTheDocument();

    mockGetSettings.mockResolvedValue(
      ok([
        {
          key: RESTORE_SALES_REIMPORT_SINCE_KEY,
          value: "2026-12-01 21:00:00",
          updated_at: "2026-12-11T00:00:00",
        },
      ]),
    );
    await user.click(screen.getByRole("button", { name: "再読込" }));
    expect(
      await screen.findByText("控えを取った日（12月1日）より後の日の売上を取り込んでください"),
    ).toBeInTheDocument();
    expect(screen.getByText("復元の後に直す品（残り 0 件）")).toBeInTheDocument();
  });
});
