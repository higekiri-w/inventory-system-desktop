import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  commands,
  type AppSetting,
  type RestoreJanClearedProduct,
  type RestoreMissingProduct,
} from "@/lib/bindings";
import {
  markReturnedFromFix,
  RESTORE_JAN_CLEARED_PRODUCTS_KEY,
  RESTORE_MISSING_PRODUCTS_KEY,
  RestoreMissingProducts,
} from "./RestoreMissingProducts";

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

// 復元が元JAN を空にした品（TD-1278）
const JAN_CLEARED: RestoreJanClearedProduct = {
  product_code: "4900000000024",
  name: "毛糸 白",
  number: "2402000010016",
  holder_product_code: "K-1",
  holder_name: "毛糸 赤",
};
const janSetting = (entries: RestoreJanClearedProduct[]): AppSetting =>
  ({ key: RESTORE_JAN_CLEARED_PRODUCTS_KEY, value: JSON.stringify(entries) }) as AppSetting;
const productWithJan = (janCode: string | null) =>
  ({ status: "ok", data: { jan_code: janCode } }) as GetProductResult;

const settingsOf = (entries: RestoreMissingProduct[] | string): AppSetting[] => [
  {
    key: RESTORE_MISSING_PRODUCTS_KEY,
    value: typeof entries === "string" ? entries : JSON.stringify(entries),
  } as AppSetting,
];

/** 次の読み直しを失敗させる回数（親の `getSettings` の失敗の代わり） */
let reloadFailures = 0;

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
        if (reloadFailures > 0) {
          reloadFailures -= 1;
          return Promise.resolve({ isError: true });
        }
        const calls = mockUpdateSetting.mock.calls;
        const saved = calls.length > 0 ? calls[calls.length - 1][0] : undefined;
        // 保存した key だけを置き換える（もう 1 つの一覧は変わらない）
        if (saved !== undefined) {
          setSettings((previous) => [
            ...previous.filter((setting) => setting.key !== saved.key),
            saved as AppSetting,
          ]);
        }
        return Promise.resolve({ isError: false });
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
  reloadFailures = 0;
});

describe("RestoreMissingProducts（UI-11b、68 §68.4、Test Plan restore_missing）", () => {
  it("REQ-907: 今の DB に無い行だけを出し、予約ありは番号・元JAN を渡して再登録へ、予約なしは理由を示して再登録を無効にする", async () => {
    const user = userEvent.setup();
    // 登録済みの 1 件は一覧から除く
    mockGetProduct.mockImplementation((code) =>
      Promise.resolve(code === PREPARED_ONLY.product_code ? FOUND : NOT_FOUND),
    );
    renderList(settingsOf([RESERVED, PREPARED_ONLY, UNRESERVED]));

    expect(await screen.findByText("復元の後に直す品（残り 2 件）")).toBeInTheDocument();
    const rows = screen.getAllByRole("listitem");
    expect(rows).toHaveLength(2);
    // 種類 2（控えに無い品）の文（TD-1279）
    expect(rows[0]).toHaveTextContent(
      "毛糸 赤 をもう一度登録してください毛糸 赤 は、戻したバックアップより後に登録した品です。そのため、いまは登録がありません。貼ってあるラベルは、そのまま使えます。",
    );
    // 予約なしは、同じ番号では登録できない理由と直し方を示し、登録し直すボタンを出さない
    expect(rows[1]).toHaveTextContent(
      "ボタン 青 を新しく登録してくださいボタン 青 は、戻したバックアップより後に登録した品です。そのため、いまは登録がありません。この番号の予約が見つからないため、同じ番号では登録できません。商品を新しく登録し、新しい番号のラベルに貼り替えてください。",
    );
    expect(
      screen.queryByRole("button", { name: "ボタン 青 を登録し直す" }),
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "対応したので一覧から外す: ボタン 青" }),
    ).toBeEnabled();
    // 「くわしく見る」は畳んであり、開くとキー・番号と、もう扱わない品を外すボタンが出る
    expect(within(rows[0]).queryByText("2402000010016")).not.toBeInTheDocument();
    await user.click(within(rows[0]).getByRole("button", { name: "くわしく見る" }));
    expect(within(rows[0]).getAllByText("2402000010016")).toHaveLength(2);
    expect(screen.getByRole("button", { name: "対応したので一覧から外す: 毛糸 赤" })).toBeEnabled();
    await user.click(within(rows[1]).getByRole("button", { name: "くわしく見る" }));
    expect(within(rows[1]).getByText("K-9")).toBeInTheDocument();
    expect(within(rows[1]).getByText("2402000030014")).toBeInTheDocument();

    const reregister = screen.getByRole("button", { name: "毛糸 赤 を登録し直す" });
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
      await screen.findByText(/この品が直し終わったかを確かめられませんでした/),
    ).toBeInTheDocument();
    expect(screen.getByText("復元の後に直す品（残り 1 件）")).toBeInTheDocument();
    expect(
      screen.getByText("商品キー 2402000020015 の品 をもう一度登録してください"),
    ).toBeInTheDocument();
    // 照会が済むまで再登録へ進めない
    expect(
      screen.getByRole("button", { name: "商品キー 2402000020015 の品 を登録し直す" }),
    ).toBeDisabled();

    await user.click(screen.getByRole("button", { name: "もう一度確かめる" }));

    await waitFor(() => {
      expect(
        screen.getByRole("button", { name: "商品キー 2402000020015 の品 を登録し直す" }),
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
    // 予約ありの品の「対応したので一覧から外す」は「くわしく見る」の中
    await user.click((await screen.findAllByRole("button", { name: "くわしく見る" }))[0]);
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
    expect(screen.getByText("復元の後に直す品（残り 2 件）")).toBeInTheDocument();
    await waitFor(() => {
      expect(onSavingChange).toHaveBeenLastCalledWith(false);
    });

    // 成功: 選んだ組だけ消える
    await user.click(screen.getByRole("button", { name: "対応したので一覧から外す: 毛糸 赤" }));
    finishSave({ status: "ok", data: null });
    expect(await screen.findByText("復元の後に直す品（残り 1 件）")).toBeInTheDocument();
    expect(screen.queryByText(/毛糸 赤/)).not.toBeInTheDocument();
    expect(screen.queryByText("一覧を保存できませんでした")).not.toBeInTheDocument();

    // 最後の行（予約なし）も外せて、0 件と出す
    await user.click(screen.getByRole("button", { name: "対応したので一覧から外す: ボタン 青" }));
    expect(mockUpdateSetting).toHaveBeenLastCalledWith({
      key: RESTORE_MISSING_PRODUCTS_KEY,
      value: "[]",
    });
    finishSave({ status: "ok", data: null });
    expect(await screen.findByText("復元の後に直す品は 0 件です")).toBeInTheDocument();
  });

  it("REQ-907 / TD-1278・TD-1279: 元JAN を空にした品は理由と直し方を示して商品 CSV の取込みへ進め、JAN を入れ直すと一覧から消える", async () => {
    const user = userEvent.setup();
    // 毛糸 白の JAN はまだ空。控えに無い品 1 件と合わせて、1 つの一覧に 2 件
    mockGetProduct.mockImplementation((code) =>
      Promise.resolve(code === JAN_CLEARED.product_code ? productWithJan(null) : NOT_FOUND),
    );
    const open = renderList([...settingsOf([RESERVED]), janSetting([JAN_CLEARED])]);

    expect(await screen.findByText("復元の後に直す品（残り 2 件）")).toBeInTheDocument();
    const rows = screen.getAllByRole("listitem");
    expect(rows[0]).toHaveTextContent(
      "毛糸 白 の JAN を入れ直してください毛糸 白 の JAN が空になっています。前の JAN の番号は、いま 毛糸 赤 に貼ったラベルの店内コードとして使っています。毛糸 白 の箱にある JAN を、商品 CSV で入れてください。商品 CSV で入れ直すくわしく見る",
    );
    await user.click(within(rows[0]).getByRole("button", { name: "くわしく見る" }));
    expect(rows[0]).toHaveTextContent(
      "番号 2402000010016毛糸 白（商品キー 4900000000024）の JAN から外し、毛糸 赤（商品キー K-1）の店内コードに付けました。",
    );
    await user.click(screen.getByRole("button", { name: "商品 CSV で入れ直す: 毛糸 白" }));
    // 移り先の画面が品名・商品キーと手順を出せるように、品を渡す（TD-1281）
    expect(mockNavigate).toHaveBeenCalledWith({
      to: "/products/import",
      search: { fixJanCode: "4900000000024", fixJanName: "毛糸 白" },
    });
    open.unmount();

    // 商品 CSV で JAN を入れ直した後の訪問: その品は一覧から消える
    mockGetProduct.mockImplementation((code) =>
      Promise.resolve(
        code === JAN_CLEARED.product_code ? productWithJan("4900000000031") : NOT_FOUND,
      ),
    );
    renderList([...settingsOf([RESERVED]), janSetting([JAN_CLEARED])]);
    expect(await screen.findByText("復元の後に直す品（残り 1 件）")).toBeInTheDocument();
    expect(screen.queryByText(/毛糸 白 の JAN/)).not.toBeInTheDocument();
  });

  it("REQ-907 / TD-1281: 元JAN を空にした品も「くわしく見る」から一覧を外せて残数が減り、最後の 1 件を外すと 0 件と出し、再訪では入口を出さない", async () => {
    const user = userEvent.setup();
    // 箱に JAN が無い等で入れ直せない品（JAN は空のまま）
    const OTHER: RestoreJanClearedProduct = {
      ...JAN_CLEARED,
      product_code: "4900000000048",
      name: "毛糸 黒",
    };
    mockGetProduct.mockImplementation((code) =>
      Promise.resolve(code === RESERVED.product_code ? NOT_FOUND : productWithJan(null)),
    );
    mockUpdateSetting.mockResolvedValue({ status: "ok", data: null });
    const open = renderList([...settingsOf([RESERVED]), janSetting([JAN_CLEARED, OTHER])]);

    expect(await screen.findByText("復元の後に直す品（残り 3 件）")).toBeInTheDocument();
    const rows = screen.getAllByRole("listitem");
    await user.click(within(rows[0]).getByRole("button", { name: "くわしく見る" }));
    expect(rows[0]).toHaveTextContent(
      "JAN が無い品や、もう扱わない品は、一覧から外せます。対応したので一覧から外す",
    );
    await user.click(screen.getByRole("button", { name: "対応したので一覧から外す: 毛糸 白" }));
    // 選んだ品だけを、元JAN を空にした品の一覧から除く（控えに無い品の一覧は書かない）
    expect(mockUpdateSetting).toHaveBeenCalledTimes(1);
    expect(mockUpdateSetting).toHaveBeenCalledWith({
      key: RESTORE_JAN_CLEARED_PRODUCTS_KEY,
      value: JSON.stringify([OTHER]),
    });
    expect(await screen.findByText("復元の後に直す品（残り 2 件）")).toBeInTheDocument();
    expect(screen.queryByText(/毛糸 白 の JAN/)).not.toBeInTheDocument();
    expect(screen.getByText("毛糸 黒 の JAN を入れ直してください")).toBeInTheDocument();
    expect(screen.getByText("毛糸 赤 をもう一度登録してください")).toBeInTheDocument();
    open.unmount();

    // 最後の 1 件を外すと 0 件と出す
    mockUpdateSetting.mockClear();
    const last = renderList([janSetting([OTHER])]);
    await user.click(await screen.findByRole("button", { name: "くわしく見る" }));
    await user.click(screen.getByRole("button", { name: "対応したので一覧から外す: 毛糸 黒" }));
    expect(mockUpdateSetting).toHaveBeenCalledWith({
      key: RESTORE_JAN_CLEARED_PRODUCTS_KEY,
      value: "[]",
    });
    expect(await screen.findByText("復元の後に直す品は 0 件です")).toBeInTheDocument();
    last.unmount();

    // 再訪: 入口を出さない
    const again = renderList([janSetting([])]);
    expect(again.container).toBeEmptyDOMElement();
  });

  it("REQ-907: 一覧が空・key なしの再訪では入口を出さず、JSON を読めなければ読取りの失敗を出す", () => {
    const { container, unmount } = renderList([]);
    expect(container).toBeEmptyDOMElement();
    unmount();
    const empty = renderList(settingsOf([]));
    expect(empty.container).toBeEmptyDOMElement();
    empty.unmount();

    const broken = renderList(settingsOf("{broken"));
    expect(screen.getByText("復元の後に直す品の一覧を読めませんでした")).toBeInTheDocument();
    expect(mockGetProduct).not.toHaveBeenCalled();
    broken.unmount();

    // Final round 1 の Codex P2-12: 配列でも、行の形が違えば読取りの失敗にする（描画で落ちない）
    for (const value of [
      "[null]",
      '[{"product_code":"K-1"}]',
      '[{"product_code":1,"instore_code":"2"}]',
    ]) {
      const view = renderList(settingsOf(value));
      expect(screen.getByText("復元の後に直す品の一覧を読めませんでした")).toBeInTheDocument();
      view.unmount();
    }
    expect(mockGetProduct).not.toHaveBeenCalled();
  });

  it("REQ-907: 保存の後の読み直しに失敗したら、読み直せるまで次の変更を止める（古い一覧で書き戻さない）", async () => {
    // Final round 1 の Codex P2-11（68 §68.4）
    const user = userEvent.setup();
    mockUpdateSetting.mockResolvedValue({ status: "ok", data: null });
    reloadFailures = 1;
    renderList(settingsOf([RESERVED, UNRESERVED]));

    await user.click((await screen.findAllByRole("button", { name: "くわしく見る" }))[0]);
    await user.click(
      await screen.findByRole("button", { name: "対応したので一覧から外す: 毛糸 赤" }),
    );

    expect(await screen.findByText("最新の一覧を読めませんでした")).toBeInTheDocument();
    // 画面の一覧は古いまま（外した行が残る）なので、どの行も操作させない
    for (const name of [
      "対応したので一覧から外す: 毛糸 赤",
      "対応したので一覧から外す: ボタン 青",
      "毛糸 赤 を登録し直す",
    ]) {
      expect(screen.getByRole("button", { name })).toBeDisabled();
    }
    expect(mockUpdateSetting).toHaveBeenCalledTimes(1);

    await user.click(screen.getByRole("button", { name: "一覧を読み直す" }));

    expect(await screen.findByText("復元の後に直す品（残り 1 件）")).toBeInTheDocument();
    expect(screen.queryByText("最新の一覧を読めませんでした")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "対応したので一覧から外す: ボタン 青" }));
    // 読み直した一覧から外す（先に外した行を書き戻さない）
    expect(mockUpdateSetting).toHaveBeenLastCalledWith({
      key: RESTORE_MISSING_PRODUCTS_KEY,
      value: "[]",
    });
  });

  it("REQ-907: 最後の 1 品を登録し直して戻った訪問では 0 件と出し、次の再訪では入口を出さない", async () => {
    // Final round 1 の Codex P2-13（68 §68.4「最後の行を登録または対応済みにしたときは未登録0件と表示する」）
    mockGetProduct.mockResolvedValue(FOUND);
    markReturnedFromFix();
    const returned = renderList(settingsOf([RESERVED]));
    expect(await screen.findByText("復元の後に直す品は 0 件です")).toBeInTheDocument();
    returned.unmount();

    const revisit = renderList(settingsOf([RESERVED]));
    await waitFor(() => {
      expect(revisit.container).toBeEmptyDOMElement();
    });
  });
});
