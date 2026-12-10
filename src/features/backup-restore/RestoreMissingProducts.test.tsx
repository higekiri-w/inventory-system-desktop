import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type AppSetting, type RestoreMissingProduct } from "@/lib/bindings";
import { RESTORE_MISSING_PRODUCTS_KEY, RestoreMissingProducts } from "./RestoreMissingProducts";

const mockNavigate = vi.hoisted(() => vi.fn());
vi.mock("@tanstack/react-router", () => ({ useNavigate: () => mockNavigate }));
vi.mock("@/lib/bindings", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/lib/bindings")>();
  return { ...actual, commands: { getProduct: vi.fn(), updateSetting: vi.fn() } };
});
const mockGetProduct = vi.mocked(commands.getProduct);
const mockUpdateSetting = vi.mocked(commands.updateSetting);

type GetProductResult = Awaited<ReturnType<typeof commands.getProduct>>;
const cmdError = (kind: "not_found" | "internal", message: string): GetProductResult => ({
  status: "error",
  error: { kind, message, field: null, error_id: null, stocktake_recovery: null },
});
const NOT_FOUND = cmdError("not_found", "商品が見つかりません");
const FOUND = { status: "ok", data: {} } as GetProductResult;

const RESERVED: RestoreMissingProduct = {
  product_code: "2402000010016",
  instore_code: "2402000010016",
  has_reservation: true,
  name: "毛糸 赤",
  jan_code: "01234565",
};
// 準備だけの予約: 品名・元JAN は取得できない
const PREPARED_ONLY: RestoreMissingProduct = {
  product_code: "2402000020015",
  instore_code: "2402000020015",
  has_reservation: true,
  name: null,
  jan_code: null,
};
const UNRESERVED: RestoreMissingProduct = {
  product_code: "K-9",
  instore_code: "2402000030014",
  has_reservation: false,
  name: "ボタン 青",
  jan_code: null,
};

const settingsOf = (entries: RestoreMissingProduct[] | string): AppSetting[] => [
  {
    key: RESTORE_MISSING_PRODUCTS_KEY,
    value: typeof entries === "string" ? entries : JSON.stringify(entries),
  } as AppSetting,
];

/** 保存に成功したら、保存した値で一覧を読み直す親（BackupRestorePage の settings の query の代わり） */
function Harness({
  initial,
  onSavingChange = () => undefined,
}: {
  initial: AppSetting[];
  onSavingChange?: (saving: boolean) => void;
}) {
  const [settings, setSettings] = useState(initial);
  return (
    <RestoreMissingProducts
      settings={settings}
      locked={false}
      onSavingChange={onSavingChange}
      onSaved={() => {
        const calls = mockUpdateSetting.mock.calls;
        const saved = calls.length > 0 ? calls[calls.length - 1][0] : undefined;
        if (saved !== undefined) setSettings([saved as AppSetting]);
        return Promise.resolve();
      }}
    />
  );
}

function renderList(initial: AppSetting[], onSavingChange?: (saving: boolean) => void) {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={queryClient}>
      <Harness initial={initial} onSavingChange={onSavingChange} />
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  mockNavigate.mockReset();
  mockGetProduct.mockReset();
  mockGetProduct.mockResolvedValue(NOT_FOUND);
  mockUpdateSetting.mockReset();
});

describe("RestoreMissingProducts（UI-11b、68 §68.4、Test Plan restore_missing）", () => {
  it("REQ-907: 今の DB に無い行だけを出し、予約ありは番号・元JAN を渡して再登録へ、予約なしは理由を示して再登録を無効にする", async () => {
    const user = userEvent.setup();
    // 登録済みの 1 件は一覧から除く
    mockGetProduct.mockImplementation((code) =>
      Promise.resolve(code === PREPARED_ONLY.product_code ? FOUND : NOT_FOUND),
    );
    renderList(settingsOf([RESERVED, PREPARED_ONLY, UNRESERVED]));

    expect(await screen.findByText("未登録の品（残り 2 件）")).toBeInTheDocument();
    const rows = screen.getAllByRole("listitem");
    expect(rows).toHaveLength(2);
    expect(within(rows[0]).getByText("毛糸 赤")).toBeInTheDocument();
    expect(within(rows[0]).getAllByText("2402000010016")).toHaveLength(2);
    expect(within(rows[1]).getByText("K-9")).toBeInTheDocument();
    expect(within(rows[1]).getByText("2402000030014")).toBeInTheDocument();
    expect(
      within(rows[1]).getByText(
        "この番号の予約が見つからないため、同じ番号では登録できません。商品を新しく登録し、新しい番号のラベルに貼り替えてください",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "この番号で登録し直す: ボタン 青" })).toBeDisabled();
    // 予約なしの行も「対応したので一覧から外す」は使える
    expect(
      screen.getByRole("button", { name: "対応したので一覧から外す: ボタン 青" }),
    ).toBeEnabled();

    const reregister = screen.getByRole("button", { name: "この番号で登録し直す: 毛糸 赤" });
    await waitFor(() => {
      expect(reregister).toBeEnabled();
    });
    await user.click(reregister);
    // 番号は文字列のまま渡す（先頭の 0 を保つ）
    expect(mockNavigate).toHaveBeenCalledWith({
      to: "/products/new",
      search: {
        reregisterCode: "2402000010016",
        reregisterInstore: "2402000010016",
        reregisterJan: "01234565",
      },
    });
  });

  it("REQ-907: 準備だけの予約は品名なしでキー・番号を出し、照会の失敗は理由を示して再試行でき、登録済みと数えない", async () => {
    const user = userEvent.setup();
    mockGetProduct.mockResolvedValueOnce(cmdError("internal", "DB を読めません"));
    renderList(settingsOf([PREPARED_ONLY]));

    expect(
      await screen.findByText(/この品が登録済みかを確かめられませんでした/),
    ).toBeInTheDocument();
    expect(screen.getByText("未登録の品（残り 1 件）")).toBeInTheDocument();
    expect(screen.getByText("（品名は分かりません）")).toBeInTheDocument();
    // 照会が済むまで再登録へ進めない
    expect(
      screen.getByRole("button", { name: "この番号で登録し直す: 2402000020015" }),
    ).toBeDisabled();

    await user.click(screen.getByRole("button", { name: "もう一度確かめる" }));

    await waitFor(() => {
      expect(
        screen.getByRole("button", { name: "この番号で登録し直す: 2402000020015" }),
      ).toBeEnabled();
    });
    expect(screen.queryByText(/確かめられませんでした/)).not.toBeInTheDocument();
  });

  it("REQ-907: 対応済みの保存中は別の行と復元を待たせ、成功で選んだ組だけ消え、失敗は行を残し、最後の成功の後は 0 件と出す", async () => {
    const user = userEvent.setup();
    const onSavingChange = vi.fn();
    let finishSave: (result: Awaited<ReturnType<typeof commands.updateSetting>>) => void = () =>
      undefined;
    mockUpdateSetting.mockImplementation(
      () =>
        new Promise((resolve) => {
          finishSave = resolve;
        }),
    );
    renderList(settingsOf([RESERVED, UNRESERVED]), onSavingChange);
    const removeFirst = await screen.findByRole("button", {
      name: "対応したので一覧から外す: 毛糸 赤",
    });

    // 保存を保留: 別の行の操作は待ち、親には保存中を伝える（親が復元を待たせる）
    await user.click(removeFirst);
    await waitFor(() => {
      expect(onSavingChange).toHaveBeenLastCalledWith(true);
    });
    expect(
      screen.getByRole("button", { name: "対応したので一覧から外す: ボタン 青" }),
    ).toBeDisabled();
    // 選んだキーと番号の組だけを除いて保存する
    expect(mockUpdateSetting).toHaveBeenCalledWith({
      key: RESTORE_MISSING_PRODUCTS_KEY,
      value: JSON.stringify([UNRESERVED]),
    });

    // 失敗: 元の一覧と残数のまま
    finishSave(cmdError("internal", "保存に失敗しました") as never);
    expect(await screen.findByText("一覧を保存できませんでした")).toBeInTheDocument();
    expect(screen.getByText("未登録の品（残り 2 件）")).toBeInTheDocument();
    await waitFor(() => {
      expect(onSavingChange).toHaveBeenLastCalledWith(false);
    });

    // 成功: 選んだ組だけ消える
    await user.click(screen.getByRole("button", { name: "対応したので一覧から外す: 毛糸 赤" }));
    finishSave({ status: "ok", data: null });
    expect(await screen.findByText("未登録の品（残り 1 件）")).toBeInTheDocument();
    expect(screen.queryByText("毛糸 赤")).not.toBeInTheDocument();
    expect(screen.queryByText("一覧を保存できませんでした")).not.toBeInTheDocument();

    // 最後の行（予約なし）も外せて、0 件と出す
    await user.click(screen.getByRole("button", { name: "対応したので一覧から外す: ボタン 青" }));
    expect(mockUpdateSetting).toHaveBeenLastCalledWith({
      key: RESTORE_MISSING_PRODUCTS_KEY,
      value: "[]",
    });
    finishSave({ status: "ok", data: null });
    expect(await screen.findByText("未登録の品は 0 件です")).toBeInTheDocument();
  });

  it("REQ-907: 一覧が空・key なしの再訪では入口を出さず、JSON を読めなければ読取りの失敗を出す", () => {
    const { container, unmount } = renderList([]);
    expect(container).toBeEmptyDOMElement();
    unmount();
    const empty = renderList(settingsOf([]));
    expect(empty.container).toBeEmptyDOMElement();
    empty.unmount();

    renderList(settingsOf("{broken"));
    expect(screen.getByText("未登録の品の一覧を読めませんでした")).toBeInTheDocument();
    expect(mockGetProduct).not.toHaveBeenCalled();
  });
});
