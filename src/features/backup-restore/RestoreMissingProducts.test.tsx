import { QueryClient, QueryClientProvider, useQuery } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  commands,
  type AppSetting,
  type RestoreJanClearedProduct,
  type RestoreMissingProduct,
  type RestorePreviousProduct,
} from "@/lib/bindings";
import { queryKeys } from "@/lib/query-keys";
import {
  previousSchema,
  validPreviousStockRange,
  markReturnedFromFix,
  RESTORE_JAN_CLEARED_PRODUCTS_KEY,
  RESTORE_MISSING_PRODUCTS_KEY,
  RESTORE_SALES_REIMPORT_SINCE_KEY,
  RestoreMissingProducts,
  useRestoreListRemoval,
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
it("REQ-907 / 43 §43.9: stock_range が欠けたときはその欄の読取りエラーを返す", () => {
  const previous: Partial<RestorePreviousProduct> = previousOf("合成の品");
  delete previous.stock_range;
  expect(validPreviousStockRange(previous.stock_range, 0)).toBe(false);
  const parsed = previousSchema.safeParse(previous);
  expect(parsed.error?.issues.map((issue) => issue.path)).toContainEqual(["stock_range"]);
});

const NOT_FOUND = cmdError("not_found", "商品が見つかりません");
const FOUND = { status: "ok", data: {} } as GetProductResult;

// 復元の前の値の 1 組（43 §43.9）。既定の値の品
const previousOf = (name: string): RestorePreviousProduct => ({
  name,
  jan_code: null,
  department_name: "ヘア雑貨",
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
});
// 既定と違う値を全部の欄に持つ 1 組（要再確認・廃番）
const FULL_PREVIOUS: RestorePreviousProduct = {
  name: "毛糸 緑",
  jan_code: "01234565",
  department_name: "毛糸",
  supplier_name: "合成の取引先",
  selling_price: 1200,
  cost_price_centi: 8333,
  tax_rate: "8",
  stock_unit: "ball",
  stock_quantity: 9,
  stock_range: { low: 7, high: 12 },
  maker_code: "MK-1",
  pos_stock_sync: false,
  is_discontinued: true,
};
const RESERVED: RestoreMissingProduct = {
  product_code: "2402000010016",
  instore_code: "2402000010016",
  has_reservation: true,
  previous: { ...previousOf("毛糸 赤"), jan_code: "01234565" },
};
// 準備だけの予約: 復元の前の値の 1 組が無い
const PREPARED_ONLY: RestoreMissingProduct = {
  product_code: "2402000020015",
  instore_code: "2402000020015",
  has_reservation: true,
  previous: null,
};
const UNRESERVED: RestoreMissingProduct = {
  product_code: "K-9",
  instore_code: "2402000030014",
  has_reservation: false,
  previous: previousOf("ボタン 青"),
};

/** 行から欄を 1 つずつ除いた行（入れ子の object の中の欄も）。欄の名は型から作った行から来る（43 §43.9 の行の形の決まり） */
function rowsWithoutOneField(row: unknown): { field: string; row: unknown }[] {
  if (typeof row !== "object" || row === null) return [];
  return Object.entries(row).flatMap(([key, child]) => {
    const rest = Object.fromEntries(Object.entries(row).filter(([other]) => other !== key));
    return [
      { field: key, row: rest },
      ...rowsWithoutOneField(child).map((inner) => ({
        field: `${key}.${inner.field}`,
        row: { ...row, [key]: inner.row },
      })),
    ];
  });
}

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

const sinceSetting = (value: string): AppSetting =>
  ({ key: RESTORE_SALES_REIMPORT_SINCE_KEY, value }) as AppSetting;
const SINCE = sinceSetting("2026-12-01 21:00:00");
const READ_FAILURE = "復元の後に直す品の一覧を読めませんでした";

const settingsOf = (entries: RestoreMissingProduct[] | string): AppSetting[] => [
  {
    key: RESTORE_MISSING_PRODUCTS_KEY,
    value: typeof entries === "string" ? entries : JSON.stringify(entries),
  } as AppSetting,
];

/** 次の読み直しを失敗させる回数（親の `getSettings` の失敗の代わり） */
let reloadFailures = 0;

/** 保存に成功したら、保存した値で一覧を読み直す親（BackupRestorePage の settings の query の代わり） */
function Harness({ initial }: { initial: AppSetting[] }) {
  const removal = useRestoreListRemoval();
  const settingsQuery = useQuery({
    queryKey: queryKeys.backupRestore.settings(),
    initialData: initial,
    refetchOnMount: false,
    queryFn: ({ client, queryKey }) => {
      if (reloadFailures > 0) {
        reloadFailures -= 1;
        throw new Error("設定を読めません");
      }
      // 保存した key だけを置き換える（もう 1 つの一覧は変わらない）
      const previous = client.getQueryData<AppSetting[]>(queryKey) ?? initial;
      const saved = mockUpdateSetting.mock.lastCall?.[0];
      if (!saved) return previous;
      return [...previous.filter((setting) => setting.key !== saved.key), saved as AppSetting];
    },
  });
  return (
    <RestoreMissingProducts
      settingsQuery={settingsQuery}
      removal={removal}
      locked={removal.isPending}
    />
  );
}

function renderList(initial: AppSetting[]) {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={queryClient}>
      <Harness initial={initial} />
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
  it("REQ-907: 今の DB に無い行だけを出し、予約ありは商品キーと店内コードの組だけを渡して再登録へ、予約なしは登録済みかを先に確かめる文を示して再登録を出さない", async () => {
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
      "毛糸 赤 をもう一度登録してください毛糸 赤 は、戻したバックアップに入っていない品です。そのため、いまは登録がありません。貼ってあるラベルは、そのまま使えます。",
    );
    // 予約なしは、登録済みかを先に確かめさせ、番号が変わる・自動では消えないと言い切らない（TD-1291、UI-11b-D18 の限界）
    expect(rows[1]).toHaveTextContent(
      "ボタン 青 が登録済みか確かめ、まだなら登録してくださいボタン 青 は、戻したバックアップに入っていない品です。この番号の予約が見つからないため、同じ番号を指定しては登録できません。商品一覧で ボタン 青 を探してください。無ければ、商品登録の画面で登録してください。登録した品の番号が前の番号と違うときは、ラベルを貼り替えてください。",
    );
    for (const text of [
      "いまは登録がありません",
      "新しい番号のラベルに貼り替えてください",
      "この項目は自動では消えません",
      "前は廃番でした",
    ]) {
      expect(rows[1]).not.toHaveTextContent(text);
    }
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
    // 番号は文字列のまま渡す（先頭の 0 を保つ）。欄の値は渡さない（移り先が保存した一覧の行を読む。51 UI-01b-D27）
    expect(mockNavigate).toHaveBeenCalledWith({
      to: "/products/new",
      search: { reregisterCode: "2402000010016", reregisterInstore: "2402000010016" },
    });
  });

  it("REQ-907 / TD-1299: 予約ありで復元の前の値の無い行（準備だけの予約を含む）は、登録していた品と断定しない見出しとわけを出し、照会の失敗は理由を示して再試行でき、登録済みと数えない", async () => {
    const user = userEvent.setup();
    mockGetProduct.mockResolvedValueOnce(cmdError("internal", "DB を読めません"));
    renderList(settingsOf([PREPARED_ONLY]));

    expect(
      await screen.findByText(/この品が直し終わったかを確かめられませんでした/),
    ).toBeInTheDocument();
    expect(screen.getByText("復元の後に直す品（残り 1 件）")).toBeInTheDocument();
    // 見出しとわけの 4 文（68 §68.4、TD-1299）。登録していた品とは限らないので、断定する文は出さない
    const row = screen.getByRole("listitem");
    expect(row).toHaveTextContent(
      "商品キー 2402000020015 の品 を登録するか確かめてくださいこの番号の予約が残っています。復元の前に登録していた品か、商品 CSV で番号を準備しただけの品です。必要な品なら登録してください。要らなければ、一覧から外せます。貼ってあるラベルは、そのまま使えます。",
    );
    for (const text of [
      "をもう一度登録してください",
      "戻したバックアップに入っていない品です",
      "いまは登録がありません",
    ]) {
      expect(row).not.toHaveTextContent(text);
    }
    // ボタンと「くわしく見る」の外す操作は、予約ありの品と同じ
    await user.click(within(row).getByRole("button", { name: "くわしく見る" }));
    expect(row).toHaveTextContent(
      "商品キー 2402000020015 ／ 店内コード 2402000020015もう扱わない品は、一覧から外せます。対応したので一覧から外す",
    );
    expect(
      screen.getByRole("button", {
        name: "対応したので一覧から外す: 商品キー 2402000020015 の品",
      }),
    ).toBeEnabled();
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
    let finishSave: (result: Awaited<ReturnType<typeof commands.updateSetting>>) => void = () =>
      undefined;
    mockUpdateSetting.mockImplementation(
      () =>
        new Promise((resolve) => {
          finishSave = resolve;
        }),
    );
    renderList(settingsOf([RESERVED, UNRESERVED]));
    // 予約ありの品の「対応したので一覧から外す」は「くわしく見る」の中
    await user.click((await screen.findAllByRole("button", { name: "くわしく見る" }))[0]);
    const removeFirst = await screen.findByRole("button", {
      name: "対応したので一覧から外す: 毛糸 赤",
    });

    // 保存を保留: 親が保存中と判定し、別の行と二重の保存を止める
    await user.click(removeFirst);
    await waitFor(() => {
      expect(removeFirst).toBeDisabled();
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
      expect(removeFirst).toBeEnabled();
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
      expect(screen.getByText(READ_FAILURE)).toBeInTheDocument();
      view.unmount();
    }
    expect(mockGetProduct).not.toHaveBeenCalled();
  });

  it("REQ-907 / 43 §43.9（行の形の決まり）: 2 つの一覧のどちらも、欄が 1 つ欠けた行・広げる前の形・範囲の値の並びが違う行は読取りの失敗にし、値が null の欄と両端が等しい範囲は読める", async () => {
    const full: RestoreMissingProduct = { ...UNRESERVED, previous: FULL_PREVIOUS };
    const withPrevious = (change: Partial<RestorePreviousProduct>) => ({
      ...full,
      previous: { ...FULL_PREVIOUS, ...change },
    });
    // 欄は型から作った行から 1 つずつ除く（行・previous・stock_range の中。試験に欄の名を並べない）
    const missingField = rowsWithoutOneField(full);
    expect(missingField.length).toBeGreaterThanOrEqual(19);
    const broken: { label: string; settings: AppSetting[] }[] = [
      ...missingField.map(({ field, row }) => ({
        label: `控えに無い品: ${field} の欄が欠ける`,
        settings: settingsOf(JSON.stringify([row])),
      })),
      ...rowsWithoutOneField(JAN_CLEARED).map(({ field, row }) => ({
        label: `JAN を入れ直す品: ${field} の欄が欠ける`,
        settings: [janSetting([row as RestoreJanClearedProduct])],
      })),
      {
        label: "広げる前の形（行の直下に name・jan_code、previous なし）",
        settings: settingsOf(
          JSON.stringify([
            {
              product_code: "K-9",
              instore_code: "2402000030014",
              has_reservation: false,
              name: "ボタン 青",
              jan_code: null,
            },
          ]),
        ),
      },
      {
        label: "範囲の low が high より大きい",
        settings: settingsOf([withPrevious({ stock_range: { low: 12, high: 7 } })]),
      },
      {
        label: "在庫数が範囲の外",
        settings: settingsOf([withPrevious({ stock_quantity: 13 })]),
      },
    ];
    for (const { label, settings } of broken) {
      const view = renderList(settings);
      expect(screen.getByText(READ_FAILURE), label).toBeInTheDocument();
      // 並びの違う範囲を「12〜7 個」と出さない
      expect(view.container, label).not.toHaveTextContent("12〜7");
      expect(screen.queryByRole("listitem"), label).not.toBeInTheDocument();
      view.unmount();
    }
    expect(mockGetProduct).not.toHaveBeenCalled();

    // 対照: 値が null の欄（欄はある）と、両端が等しい範囲は読める
    const readable = renderList([
      ...settingsOf([
        full,
        { ...PREPARED_ONLY },
        {
          ...UNRESERVED,
          product_code: "K-10",
          previous: {
            ...FULL_PREVIOUS,
            jan_code: null,
            supplier_name: null,
            maker_code: null,
            stock_quantity: 5,
            stock_range: { low: 5, high: 5 },
          },
        },
      ]),
      janSetting([{ ...JAN_CLEARED, holder_name: null }]),
    ]);
    expect(await screen.findByText("復元の後に直す品（残り 4 件）")).toBeInTheDocument();
    expect(screen.queryByText(READ_FAILURE)).not.toBeInTheDocument();
    readable.unmount();
  });

  it("REQ-907 / TD-1300: 予約なしで復元の前の値の無い行は、わけの 1 つ目を出さず、「くわしく見る」に商品キー・店内コードだけを出す", async () => {
    const user = userEvent.setup();
    renderList(settingsOf([{ ...UNRESERVED, previous: null }]));

    const row = await screen.findByRole("listitem");
    // 登録していた品とは限らないので「戻したバックアップに入っていない品です」を出さない。見出しとわけの 2 つ目からは出る
    expect(row).toHaveTextContent(
      "商品キー K-9 の品 が登録済みか確かめ、まだなら登録してくださいこの番号の予約が見つからないため、同じ番号を指定しては登録できません。商品一覧で 商品キー K-9 の品 を探してください。無ければ、商品登録の画面で登録してください。登録した品の番号が前の番号と違うときは、ラベルを貼り替えてください。対応したので一覧から外すくわしく見る",
    );
    expect(row).not.toHaveTextContent("戻したバックアップに入っていない品です");
    expect(row).not.toHaveTextContent("前は廃番でした");
    await user.click(within(row).getByRole("button", { name: "くわしく見る" }));
    expect(row).toHaveTextContent(/くわしく見る商品キー K-9 ／ 店内コード 2402000030014$/);
    expect(row).not.toHaveTextContent("復元の前の内容です");
  });

  it("REQ-907 / TD-1288・TD-1291・TD-1292: 予約なしで復元の前の値のある行は「くわしく見る」に値の全部を登録の画面の欄の名前で出し、前は廃番だった品は予約の有無を問わず知らせる", async () => {
    const user = userEvent.setup();
    renderList(
      settingsOf([
        { ...RESERVED, previous: { ...previousOf("毛糸 赤"), is_discontinued: true } },
        { ...UNRESERVED, previous: FULL_PREVIOUS },
        {
          ...UNRESERVED,
          product_code: "K-10",
          // `m` の品の在庫数は cm（130 → 初期在庫 1.3）。原価は円
          previous: { ...previousOf("合成 布"), stock_unit: "m", stock_quantity: 130 },
        },
      ]),
    );

    const rows = await screen.findAllByRole("listitem");
    // 予約あり: わけの文の後に「前は廃番でした。」、「くわしく見る」の中は外す文の前に登録の後の扱い
    expect(rows[0]).toHaveTextContent(
      "貼ってあるラベルは、そのまま使えます。前は廃番でした。毛糸 赤 を登録し直す",
    );
    await user.click(within(rows[0]).getByRole("button", { name: "くわしく見る" }));
    expect(rows[0]).toHaveTextContent(
      "商品キー 2402000010016 ／ 店内コード 2402000010016登録すると、表示中の品（廃番でない品）になります。廃番に戻すときは、登録の後に商品の修正の画面で「廃番にする」を押してください。もう扱わない品は、一覧から外せます。対応したので一覧から外す",
    );

    // 予約なし: 登録の画面へ移るボタンは無く、ボタンは「対応したので一覧から外す」
    expect(rows[1]).toHaveTextContent(
      "ラベルを貼り替えてください。前は廃番でした。対応したので一覧から外すくわしく見る",
    );
    expect(screen.queryByRole("button", { name: "毛糸 緑 を登録し直す" })).not.toBeInTheDocument();
    await user.click(within(rows[1]).getByRole("button", { name: "くわしく見る" }));
    expect(rows[1]).toHaveTextContent(
      "商品キー K-9 ／ 店内コード 2402000030014" +
        "復元の前の内容です。商品登録の画面で入れるときに使ってください。" +
        "商品名毛糸 緑JANコード01234565メーカー品番MK-1部門毛糸取引先合成の取引先" +
        "売価1200原価83.33税率8%数量単位玉" +
        "初期在庫9（復元の前も要再確認でした（7〜12 玉））" +
        "POS販売で在庫を減らす減らさない廃番だったか前は廃番でした" +
        "初期在庫は、復元の直前の在庫数です。棚の数と違えば、棚の数を入れてください。" +
        "登録が済んで、この項目が残っていたら、「対応したので一覧から外す」で外してください。" +
        "登録すると、表示中の品（廃番でない品）になります。廃番に戻すときは、登録の後に商品の修正の画面で「廃番にする」を押してください。",
    );

    // 無い値の出し方と、`m` の品・要再確認でない品・廃番でなかった品
    expect(rows[2]).not.toHaveTextContent("前は廃番でした。");
    await user.click(within(rows[2]).getByRole("button", { name: "くわしく見る" }));
    expect(rows[2]).toHaveTextContent(
      "商品名合成 布JANコードなしメーカー品番なし部門ヘア雑貨取引先取引先なし" +
        "売価500原価3税率10%数量単位m" +
        "初期在庫1.3POS販売で在庫を減らす減らす廃番だったか廃番ではありませんでした" +
        "初期在庫は、復元の直前の在庫数です。",
    );
    expect(rows[2]).not.toHaveTextContent("要再確認");
    expect(rows[2]).not.toHaveTextContent("登録すると、表示中の品");
  });

  it("REQ-907 / TD-1291（UI-11b-D18 の限界）: 予約なしの行は、前のキーで商品が見つかれば項目を出さず数えず、見つからなければ同じ品名の商品が別のキーに在っても残り、外すと残数が 1 減る", async () => {
    const user = userEvent.setup();
    mockUpdateSetting.mockResolvedValue({ status: "ok", data: null });
    // 前のキーが見つかる（例: 元JAN の無い品に前と同じ番号が付いた）
    mockGetProduct.mockImplementation((code) =>
      Promise.resolve(code === UNRESERVED.product_code ? FOUND : NOT_FOUND),
    );
    const found = renderList(settingsOf([RESERVED, UNRESERVED]));
    expect(await screen.findByText("復元の後に直す品（残り 1 件）")).toBeInTheDocument();
    expect(screen.queryByText(/ボタン 青/)).not.toBeInTheDocument();
    found.unmount();

    // 見つからない（違う商品キーが付いた。同じ品名の商品が別のキー K-NEW に在る）
    mockGetProduct.mockImplementation((code) =>
      Promise.resolve(code === "K-NEW" ? FOUND : NOT_FOUND),
    );
    renderList(settingsOf([RESERVED, UNRESERVED]));
    expect(await screen.findByText("復元の後に直す品（残り 2 件）")).toBeInTheDocument();
    expect(mockGetProduct).not.toHaveBeenCalledWith("K-NEW");
    await user.click(screen.getByRole("button", { name: "対応したので一覧から外す: ボタン 青" }));
    expect(mockUpdateSetting).toHaveBeenCalledWith({
      key: RESTORE_MISSING_PRODUCTS_KEY,
      value: JSON.stringify([RESERVED]),
    });
    expect(await screen.findByText("復元の後に直す品（残り 1 件）")).toBeInTheDocument();
    expect(screen.queryByText(/ボタン 青/)).not.toBeInTheDocument();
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

  it("REQ-901 / UI-11b-D17（sales_reimport）: 印が空文字でなければ品の項目より前に売上の取込みの項目を出し、残り N 件に数えず、search なしで取込みの画面へ移る", async () => {
    const user = userEvent.setup();
    const open = renderList([...settingsOf([RESERVED]), SINCE]);

    expect(await screen.findByText("復元の後に直す品（残り 1 件）")).toBeInTheDocument();
    const rows = screen.getAllByRole("listitem");
    expect(rows).toHaveLength(2);
    // 見出し・わけ・ボタン・畳んだ「くわしく見る」（68 §68.4）
    expect(rows[0]).toHaveTextContent(
      /^控えを取った日（12月1日）より後の日の売上を取り込んでください戻したバックアップは 12月1日 21:00 のものです。それより後に取り込んだ売上は、戻したときに消えました。まだ取り込み直していなければ、レジの売上データをもう一度取り込んでください。売上データ取込みを開くくわしく見る$/,
    );
    expect(rows[1]).toHaveTextContent("毛糸 赤 をもう一度登録してください");
    await user.click(within(rows[0]).getByRole("button", { name: "くわしく見る" }));
    expect(rows[0]).toHaveTextContent(
      "取り込み終わったら、一覧から外してください。この項目は自動では消えません。対応したので一覧から外す",
    );
    await user.click(screen.getByRole("button", { name: "売上データ取込みを開く" }));
    expect(mockNavigate).toHaveBeenCalledWith({ to: "/csv-import" });
    open.unmount();

    // 品が 0 件でも、この項目がある間は一覧が出る
    const only = renderList([...settingsOf([]), SINCE]);
    expect(await screen.findByText("復元の後に直す品（残り 0 件）")).toBeInTheDocument();
    expect(screen.getAllByRole("listitem")).toHaveLength(1);
    only.unmount();

    // key なし・空文字は出さない
    for (const settings of [
      settingsOf([RESERVED]),
      [...settingsOf([RESERVED]), sinceSetting("")],
    ]) {
      const view = renderList(settings);
      expect(await screen.findByText("復元の後に直す品（残り 1 件）")).toBeInTheDocument();
      expect(screen.getAllByRole("listitem")).toHaveLength(1);
      expect(screen.queryByText(/売上/)).not.toBeInTheDocument();
      view.unmount();
    }

    // 日時として読めない値（file 名。71 MNT-01-D15）は日付を作らない
    renderList([sinceSetting("backup 2024.db")]);
    const row = await screen.findByRole("listitem");
    expect(row).toHaveTextContent(
      /^戻したバックアップより後の売上を取り込んでください戻したバックアップは backup 2024.db です。それより後に取り込んだ売上は、戻したときに消えました。まだ取り込み直していなければ、レジの売上データをもう一度取り込んでください。/,
    );
    expect(row).not.toHaveTextContent("控えを取った日");
  });

  it("REQ-901 / UI-11b-D17（sales_reimport）: 売上の取込みの項目を外すと印に空文字だけを保存し、保存中はほかの項目を待たせ、失敗では残り、最後の 1 つなら 0 件と出して再訪では入口を出さない", async () => {
    const user = userEvent.setup();
    let finishSave: (result: Awaited<ReturnType<typeof commands.updateSetting>>) => void = () =>
      undefined;
    mockUpdateSetting.mockImplementation(
      () =>
        new Promise((resolve) => {
          finishSave = resolve;
        }),
    );
    const open = renderList([...settingsOf([UNRESERVED]), janSetting([]), SINCE]);
    const rows = await screen.findAllByRole("listitem");
    await user.click(within(rows[0]).getByRole("button", { name: "くわしく見る" }));
    const remove = screen.getByRole("button", { name: "対応したので一覧から外す: 売上の取込み" });

    // 保存を保留: ほかの項目の操作は待つ。書くのは印の key だけ（2 つの一覧の key は書かない）
    await user.click(remove);
    await waitFor(() => {
      expect(
        screen.getByRole("button", { name: "対応したので一覧から外す: ボタン 青" }),
      ).toBeDisabled();
    });
    expect(mockUpdateSetting.mock.calls).toEqual([
      [{ key: RESTORE_SALES_REIMPORT_SINCE_KEY, value: "" }],
    ]);

    // 失敗: 項目が残る
    finishSave(cmdError("internal", "保存に失敗しました") as never);
    expect(await screen.findByText("一覧を保存できませんでした")).toBeInTheDocument();
    expect(screen.getAllByRole("listitem")).toHaveLength(2);

    // 成功: 項目だけが消え、品の残数は変わらない
    await user.click(remove);
    finishSave({ status: "ok", data: null });
    await waitFor(() => {
      expect(screen.getAllByRole("listitem")).toHaveLength(1);
    });
    expect(screen.getByText("復元の後に直す品（残り 1 件）")).toBeInTheDocument();
    expect(screen.queryByText(/売上/)).not.toBeInTheDocument();
    open.unmount();

    // 最後の 1 つがこの項目のとき、外すと 0 件と出す
    mockUpdateSetting.mockReset();
    mockUpdateSetting.mockResolvedValue({ status: "ok", data: null });
    const last = renderList([SINCE]);
    await user.click(await screen.findByRole("button", { name: "くわしく見る" }));
    await user.click(
      screen.getByRole("button", { name: "対応したので一覧から外す: 売上の取込み" }),
    );
    expect(await screen.findByText("復元の後に直す品は 0 件です")).toBeInTheDocument();
    last.unmount();

    // 再訪: 入口を出さない
    const again = renderList([sinceSetting("")]);
    expect(again.container).toBeEmptyDOMElement();
  });

  it("REQ-901 / UI-11b-D17（sales_reimport）: 2 つの一覧の JSON が壊れていても、読取り失敗の文の下に売上の取込みの項目を出す", async () => {
    for (const settings of [
      [...settingsOf("{broken"), SINCE],
      [...settingsOf('[{"product_code":"K-1"}]'), SINCE],
      [...settingsOf([RESERVED]), { ...janSetting([]), value: "{broken" }, SINCE],
    ]) {
      const view = renderList(settings);
      const failure = screen.getByText(READ_FAILURE);
      const row = await screen.findByRole("listitem");
      expect(row).toHaveTextContent(
        "控えを取った日（12月1日）より後の日の売上を取り込んでください",
      );
      expect(failure.compareDocumentPosition(row) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
      expect(screen.getByRole("button", { name: "売上データ取込みを開く" })).toBeEnabled();
      // 品の項目は出さない（数も出さない）
      expect(screen.queryByText(/残り/)).not.toBeInTheDocument();
      view.unmount();
    }
    expect(mockGetProduct).not.toHaveBeenCalled();
  });
});

it("REQ-907: 一覧表示で行ごとの削除用JSONを作らない", async () => {
  const entries = Array.from({ length: 20 }, (_, i) => ({
    ...RESERVED,
    product_code: String(2402000010016 + i * 10),
    instore_code: String(2402000010016 + i * 10),
  }));
  const settings = settingsOf(entries);
  const spy = vi.spyOn(JSON, "stringify");
  try {
    const page = renderList(settings);
    expect(await screen.findByText("復元の後に直す品（残り 20 件）")).toBeInTheDocument();
    expect(
      spy.mock.calls.some(([arg]) => {
        if (!Array.isArray(arg) || arg.length !== entries.length - 1) return false;
        const first: unknown = arg[0];
        return typeof first === "object" && first !== null && "has_reservation" in first;
      }),
    ).toBe(false);
    page.unmount();
  } finally {
    spy.mockRestore();
  }
});
