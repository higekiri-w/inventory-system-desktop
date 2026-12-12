// src/features/backup-restore/RestoreMissingProducts.tsx
//
// UI-11b: 復元の後の「復元の後に直す品」一覧（68 §68.4、43 §43.9、D-188、TD-1279）。
// 一覧は restore が `app_settings` に残した 2 つの JSON（控えに無い品 `restore_missing_products` と、
// 元JAN を空にした品 `restore_jan_cleared_products`）で、開くたびに各不変キーを今の DB へ照会する。
// 直し終わった品（登録し直した品、JAN を入れ直した品）は除く。直せない品は「対応したので一覧から外す」で外せる
// （TD-1261・TD-1281）。採番表の予約はここから変えない。
// 先頭には、品でない項目「控えより後の売上の取込み」を出す（印は `restore_sales_reimport_since`。UI-11b-D17）。

import {
  useMutation,
  useMutationState,
  useQueries,
  type UseQueryResult,
} from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";
import { useEffect, useState } from "react";
import { z } from "zod";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import {
  commands,
  type AppSetting,
  type ProductStockUnit,
  type ProductTaxRate,
  type RestoreJanClearedProduct,
  type RestoreMissingProduct,
  type RestorePreviousProduct,
} from "@/lib/bindings";
import { STOCK_UNIT_LABELS } from "@/features/stock-inquiry/lib/format-stock-display";
import { formatStockOrRange } from "@/features/stocktake/lib/stocktake-formatters";
import { describeError } from "@/lib/describe-error";
import { CMD_ERROR_KIND, isInvokeError, unwrapResult } from "@/lib/invoke";
import { queryKeys } from "@/lib/query-keys";
import { formatCostInput, formatQuantityInput } from "@/lib/unit-quantity";
import { formatBackupDate } from "./offsite-status-text";

export const RESTORE_MISSING_PRODUCTS_KEY = "restore_missing_products";
export const RESTORE_JAN_CLEARED_PRODUCTS_KEY = "restore_jan_cleared_products";
/** 復元のたびに書かれる、戻した控えの作成日時（71 §71.7 手順 6a の 7）。空文字は「外した」 */
export const RESTORE_SALES_REIMPORT_SINCE_KEY = "restore_sales_reimport_since";

// 商品登録・商品 CSV の取込みから戻った訪問の印（1 回だけ。reload で消える）。最後の 1 品を直した訪問で「0 件」を出す
let returnedFromFix = false;

/** 再登録の保存・JAN を入れ直す取込みの後、一覧へ戻る前に呼ぶ */
export function markReturnedFromFix(): void {
  returnedFromFix = true;
}

const TAX_RATE_LABELS: Record<ProductTaxRate, string> = { "10": "10%", "8": "8%", "0": "0%" };
const keysOf = <K extends string>(labels: Record<K, string>) => Object.keys(labels) as K[];

/** 43 §43.9 の在庫の範囲。null は範囲なし、欄の欠けは読取り失敗。 */
export function validPreviousStockRange(
  range: RestorePreviousProduct["stock_range"] | undefined,
  stock: number,
): boolean {
  return range === null || (range !== undefined && range.low <= stock && stock <= range.high);
}

// 43 §43.9 の行の形の決まり: 型が挙げる欄を入れ子まで全部持つ（欠けを null と読まない）。読む所はこの 2 つの schema だけで、
// 欄を 1 つずつ名指しで見ない。bindings の型に欄が増えると、下の型注釈で compile が落ちる
export const previousSchema: z.ZodType<RestorePreviousProduct> = z
  .strictObject({
    name: z.string(),
    jan_code: z.string().nullable(),
    department_name: z.string(),
    supplier_name: z.string().nullable(),
    selling_price: z.int(),
    cost_price_centi: z.int(),
    tax_rate: z.enum(keysOf(TAX_RATE_LABELS)),
    stock_unit: z.enum(keysOf<ProductStockUnit>(STOCK_UNIT_LABELS)),
    stock_quantity: z.int(),
    stock_range: z.strictObject({ low: z.int(), high: z.int() }).nullable(),
    maker_code: z.string().nullable(),
    pos_stock_sync: z.boolean(),
    is_discontinued: z.boolean(),
  })
  // 範囲の値の並び（low <= stock_quantity <= high）も行の形の決まり
  .refine(({ stock_range, stock_quantity }) =>
    validPreviousStockRange(stock_range, stock_quantity),
  );
const missingSchema: z.ZodType<RestoreMissingProduct> = z.strictObject({
  product_code: z.string(),
  instore_code: z.string(),
  has_reservation: z.boolean(),
  previous: previousSchema.nullable(),
});
const janClearedSchema: z.ZodType<RestoreJanClearedProduct> = z.strictObject({
  product_code: z.string(),
  name: z.string(),
  number: z.string(),
  holder_product_code: z.string(),
  holder_name: z.string().nullable(),
});

/** 保存された一覧を読む。key が無ければ空、JSON として読めない・行の形が違えば null（読取りの失敗） */
function parseList<T>(settings: AppSetting[], key: string, row: z.ZodType<T>): T[] | null {
  const stored = settings.find((setting) => setting.key === key);
  if (stored === undefined) return [];
  try {
    return z.array(row).safeParse(JSON.parse(stored.value)).data ?? null;
  } catch {
    return null;
  }
}

export function parseRestoreMissingProducts(
  settings: AppSetting[],
): RestoreMissingProduct[] | null {
  return parseList(settings, RESTORE_MISSING_PRODUCTS_KEY, missingSchema);
}

const samePair = (a: RestoreMissingProduct, b: RestoreMissingProduct) =>
  a.product_code === b.product_code && a.instore_code === b.instore_code;

/** 品名が分からない品の呼び方 */
const nameOf = (name: string | null, productCode: string) => name ?? `商品キー ${productCode} の品`;

/** 控えに無い品の呼び方（復元の前の品名。無ければ商品キー。再登録の画面の案内も同じ呼び方。51 §7.5 Create 2a） */
export const restoreMissingLabel = (
  entry: Pick<RestoreMissingProduct, "product_code"> & {
    previous: Pick<RestorePreviousProduct, "name"> | null;
  },
) => nameOf(entry.previous?.name ?? null, entry.product_code);

/** 要再確認だった範囲の文の中身（例「7〜12 個」。修正の画面の「現在庫」と同じ形。TD-1292） */
export const formatPreviousStockRange = (previous: RestorePreviousProduct) =>
  previous.stock_range === null
    ? null
    : formatStockOrRange({
        stock: previous.stock_quantity,
        stock_range_low: previous.stock_range.low,
        stock_range_high: previous.stock_range.high,
        stock_unit: previous.stock_unit,
      });

/**
 * 控えの作成日時の和式（「12月1日 21:00」）。作成日時の形でない値（file 名。71 MNT-01-D15）は null で、
 * 日付を作り出さない（`Date` の緩い解釈に通さない）
 */
const backupDateTime = (since: string) =>
  /^\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}$/.test(since) ? formatBackupDate(since) : null;

/** 売上の取込みの項目の見出しの文（ホームの案内も同じ文。68 §68.4） */
export function salesReimportHeading(since: string): string {
  const dateTime = backupDateTime(since);
  return dateTime === null
    ? "戻したバックアップより後の売上を取り込んでください"
    : `控えを取った日（${dateTime.split(" ")[0]}）より後の日の売上を取り込んでください`;
}

/** 予約の無い品の「くわしく見る」に出す、復元の前の値の全部（登録の画面の欄の名前と、欄に入れる形。UI-11b-D18） */
function previousFields(previous: RestorePreviousProduct): [string, string][] {
  const range = formatPreviousStockRange(previous);
  const stock = formatQuantityInput(previous.stock_quantity, previous.stock_unit);
  return [
    ["商品名", previous.name],
    ["JANコード", previous.jan_code ?? "なし"],
    ["メーカー品番", previous.maker_code ?? "なし"],
    ["部門", previous.department_name],
    ["取引先", previous.supplier_name ?? "取引先なし"],
    ["売価", String(previous.selling_price)],
    ["原価", formatCostInput(previous.cost_price_centi)],
    ["税率", TAX_RATE_LABELS[previous.tax_rate]],
    ["数量単位", STOCK_UNIT_LABELS[previous.stock_unit]],
    ["初期在庫", range === null ? stock : `${stock}（復元の前も要再確認でした（${range}））`],
    ["POS販売で在庫を減らす", previous.pos_stock_sync ? "減らす" : "減らさない"],
    ["廃番だったか", previous.is_discontinued ? "前は廃番でした" : "廃番ではありませんでした"],
  ];
}

const removeItemKey = ["backup-restore", "remove-item"] as const;

/** 68 §68.4: 離れる前に始めた保存も、一覧の読み直しが終わるまで待つ。 */
export function useRestoreListRemoval() {
  const removal = useMutation({
    mutationKey: removeItemKey,
    mutationFn: async (target: { key: string; value: string }, { client }) => {
      await unwrapResult(commands.updateSetting(target), {
        source: "commands",
        cmd: "update_setting",
      });
      // 保存前に始まった初回取得を取り消し、画面を離れていても保存後の値を読み直す。
      const settings = { queryKey: queryKeys.backupRestore.settings() };
      await client.cancelQueries(settings);
      await client.refetchQueries(settings);
    },
    retry: 0,
  });
  const saves = useMutationState({
    filters: { mutationKey: removeItemKey },
    select: ({ mutationId, state }) => ({
      id: mutationId,
      status: state.status,
      error: state.error,
    }),
  });
  const pending = saves.find((save) => save.status === "pending");
  // この訪問で保存を始めるまでは、再訪時にまだ終わっていなかった保存の結果だけを示す。
  const [pendingIdOnMount] = useState(pending?.id);
  const current = removal.isIdle ? saves.find((save) => save.id === pendingIdOnMount) : removal;
  return {
    mutate: removal.mutate,
    isPending: pending !== undefined,
    isSuccess: current?.status === "success",
    error: current?.status === "error" ? describeError(current.error) : null,
  };
}

export interface RestoreMissingProductsProps {
  settingsQuery: UseQueryResult<AppSetting[]>;
  removal: ReturnType<typeof useRestoreListRemoval>;
  /** 復元・事前の控え・一覧の保存中は行の操作を待たせる */
  locked: boolean;
}

export function RestoreMissingProducts({
  settingsQuery,
  removal,
  locked,
}: RestoreMissingProductsProps) {
  const navigate = useNavigate();
  const settings = settingsQuery.data;
  const parsedEntries = settings === undefined ? [] : parseRestoreMissingProducts(settings);
  const parsedJanEntries =
    settings === undefined
      ? []
      : parseList(settings, RESTORE_JAN_CLEARED_PRODUCTS_KEY, janClearedSchema);
  // どちらかの一覧を読めなければ、品の項目は出さない（読取り失敗の文と、売上の取込みの項目だけ）
  const listsBroken = parsedEntries === null || parsedJanEntries === null;
  const entries = listsBroken ? [] : parsedEntries;
  const janEntries = listsBroken ? [] : parsedJanEntries;
  // 売上の取込みの項目の印（key なし・空文字は出さない）
  const since =
    settings?.find((setting) => setting.key === RESTORE_SALES_REIMPORT_SINCE_KEY)?.value ?? "";
  // 登録・取込みから戻った訪問で最後の行が消えたら「0 件」を出す
  const [handledInVisit, setHandledInVisit] = useState(false);
  // render の中で読むと StrictMode の捨てる render が印を先に消すので、effect で 1 回だけ取り込む（UI-11b-D11 と同じ）
  useEffect(() => {
    if (returnedFromFix) {
      returnedFromFix = false;
      setHandledInVisit(true);
    }
  }, []);

  // 開くたびに照会する（登録・取込みから戻ったときも）。cache を残さない。
  // 「done」は直し終わった品: 控えに無い品は登録済み、元JAN を空にした品は JAN が入った（か、品が無くなった）
  const lookup = (productCode: string, kind: "missing" | "jan") => ({
    queryKey: ["backup-restore", "restore-fix", kind, productCode],
    queryFn: async (): Promise<"done" | "open"> => {
      try {
        const product = await unwrapResult(commands.getProduct(productCode), {
          source: "commands",
          cmd: "get_product",
        });
        return kind === "missing" || product.jan_code !== null ? "done" : "open";
      } catch (error) {
        if (isInvokeError(error) && error.cmdError.kind === CMD_ERROR_KIND.NOT_FOUND) {
          return kind === "missing" ? "open" : "done";
        }
        throw error;
      }
    },
    staleTime: 0,
    gcTime: 0,
    retry: 0,
  });
  const lookups = useQueries({
    queries: entries.map((entry) => lookup(entry.product_code, "missing")),
  });
  const janLookups = useQueries({
    queries: janEntries.map((entry) => lookup(entry.product_code, "jan")),
  });

  // 直し終わったと数えるのは、照会が成功した行だけ（読取りの失敗は残す）
  const janRemaining = janEntries
    .map((entry, index) => ({ entry, lookup: janLookups[index] }))
    .filter(({ lookup }) => lookup.data !== "done");
  const remaining = entries
    .map((entry, index) => ({ entry, lookup: lookups[index] }))
    .filter(({ lookup }) => lookup.data !== "done");
  // 残り N 件は品だけを数える（売上の取込みの項目は数えない。UI-11b-D17）
  const count = janRemaining.length + remaining.length;
  const listsError = listsBroken ? (
    <Alert variant="destructive">
      <AlertTitle>復元の後に直す品の一覧を読めませんでした</AlertTitle>
      <AlertDescription>
        保存されている一覧の形が読めません。開発の担当へ連絡してください。
      </AlertDescription>
    </Alert>
  ) : null;
  if (count === 0 && since === "") {
    return (
      listsError ??
      (settingsQuery.isSuccess && (handledInVisit || removal.isSuccess) ? (
        <Alert>
          <AlertTitle>復元の後に直す品は 0 件です</AlertTitle>
        </Alert>
      ) : null)
    );
  }
  // 再取得中も失敗後も、設定に残った古い一覧から書き戻さない（68 §68.4）。
  const busy = locked || settingsQuery.fetchStatus !== "idle";
  const controlsDisabled = busy || !settingsQuery.isSuccess;
  const lookupError = (failed: { error: unknown; refetch: () => unknown }) => (
    <div className="space-y-2 text-sm text-destructive">
      <p>この品が直し終わったかを確かめられませんでした: {describeError(failed.error)}</p>
      <Button
        type="button"
        variant="outline"
        size="sm"
        disabled={controlsDisabled}
        onClick={() => void failed.refetch()}
      >
        もう一度確かめる
      </Button>
    </div>
  );
  const removeButton = (label: string, key: string, value: string) => (
    <Button
      type="button"
      variant="outline"
      size="sm"
      disabled={controlsDisabled}
      aria-label={`対応したので一覧から外す: ${label}`}
      onClick={() => {
        removal.mutate({ key, value });
      }}
    >
      対応したので一覧から外す
    </Button>
  );
  const details = (children: React.ReactNode) => (
    <Collapsible>
      <CollapsibleTrigger asChild>
        <Button type="button" variant="link" size="sm" className="h-auto p-0">
          くわしく見る
        </Button>
      </CollapsibleTrigger>
      <CollapsibleContent className="space-y-2 pt-2 text-sm">{children}</CollapsibleContent>
    </Collapsible>
  );
  const sinceDateTime = backupDateTime(since);

  return (
    <>
      {listsError}
      <Card>
        <CardHeader>
          <CardTitle>
            {listsBroken
              ? "復元の後にすること"
              : `復元の後に直す品（残り ${count.toLocaleString()} 件）`}
          </CardTitle>
        </CardHeader>
        <CardContent className="space-y-3">
          {removal.error !== null ? (
            <Alert variant="destructive">
              <AlertTitle>一覧を保存できませんでした</AlertTitle>
              <AlertDescription>{removal.error}</AlertDescription>
            </Alert>
          ) : null}
          {settingsQuery.isRefetchError ? (
            <Alert variant="destructive">
              <AlertTitle>最新の一覧を読めませんでした</AlertTitle>
              <AlertDescription className="space-y-2">
                <p>
                  {removal.isSuccess ? "一覧は保存できました。" : null}
                  前に読み込んだ一覧を表示しています。読み直すまで、一覧の操作はできません。
                </p>
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  disabled={busy}
                  onClick={() => void settingsQuery.refetch()}
                >
                  一覧を読み直す
                </Button>
              </AlertDescription>
            </Alert>
          ) : null}
          <ul className="space-y-3">
            {since !== "" ? (
              <li className="space-y-2 rounded-md border p-3">
                <p className="font-medium">{salesReimportHeading(since)}</p>
                <div className="text-sm">
                  <p>
                    戻したバックアップは{" "}
                    {sinceDateTime === null ? `${since} です。` : `${sinceDateTime} のものです。`}
                  </p>
                  <p>それより後に取り込んだ売上は、戻したときに消えました。</p>
                  <p>
                    まだ取り込み直していなければ、レジの売上データをもう一度取り込んでください。
                  </p>
                </div>
                <Button
                  type="button"
                  size="sm"
                  disabled={controlsDisabled}
                  onClick={() => {
                    void navigate({ to: "/csv-import" });
                  }}
                >
                  売上データ取込みを開く
                </Button>
                {details(
                  <>
                    <p>
                      取り込み終わったら、一覧から外してください。この項目は自動では消えません。
                    </p>
                    {removeButton("売上の取込み", RESTORE_SALES_REIMPORT_SINCE_KEY, "")}
                  </>,
                )}
              </li>
            ) : null}
            {janRemaining.map(({ entry, lookup }) => {
              const holder = nameOf(entry.holder_name, entry.holder_product_code);
              return (
                <li key={`jan-${entry.product_code}`} className="space-y-2 rounded-md border p-3">
                  <p className="font-medium">{entry.name} の JAN を入れ直してください</p>
                  <div className="text-sm">
                    <p>{entry.name} の JAN が空になっています。</p>
                    <p>
                      前の JAN の番号は、いま {holder}{" "}
                      に貼ったラベルの店内コードとして使っています。
                    </p>
                    <p>{entry.name} の箱にある JAN を、商品 CSV で入れてください。</p>
                  </div>
                  {lookup.isError ? lookupError(lookup) : null}
                  <Button
                    type="button"
                    size="sm"
                    disabled={controlsDisabled}
                    aria-label={`商品 CSV で入れ直す: ${entry.name}`}
                    onClick={() => {
                      // 移り先がこの品の名前・商品キーと手順を出す（60 UI-01c-D19）
                      void navigate({
                        to: "/products/import",
                        search: { fixJanCode: entry.product_code, fixJanName: entry.name },
                      });
                    }}
                  >
                    商品 CSV で入れ直す
                  </Button>
                  {details(
                    <>
                      <p>
                        番号 <span className="font-mono">{entry.number}</span>
                      </p>
                      <p>
                        {entry.name}（商品キー{" "}
                        <span className="font-mono">{entry.product_code}</span>
                        ）の JAN から外し、
                        {holder}（商品キー{" "}
                        <span className="font-mono">{entry.holder_product_code}</span>
                        ）の店内コードに付けました。
                      </p>
                      <p>JAN が無い品や、もう扱わない品は、一覧から外せます。</p>
                      {removeButton(
                        entry.name,
                        RESTORE_JAN_CLEARED_PRODUCTS_KEY,
                        JSON.stringify(
                          janEntries.filter((other) => other.product_code !== entry.product_code),
                        ),
                      )}
                    </>,
                  )}
                </li>
              );
            })}
            {remaining.map(({ entry, lookup }) => {
              const label = restoreMissingLabel(entry);
              const { previous } = entry;
              // 選んだキーと番号の組だけを除く
              const remove = removeButton(
                label,
                RESTORE_MISSING_PRODUCTS_KEY,
                JSON.stringify(entries.filter((other) => !samePair(other, entry))),
              );
              const absentFromBackup = <p>{label} は、戻したバックアップに入っていない品です。</p>;
              return (
                <li
                  key={`${entry.product_code}-${entry.instore_code}`}
                  className="space-y-2 rounded-md border p-3"
                >
                  <p className="font-medium">
                    {label}{" "}
                    {!entry.has_reservation
                      ? "が登録済みか確かめ、まだなら登録してください"
                      : previous === null
                        ? "を登録するか確かめてください"
                        : "をもう一度登録してください"}
                  </p>
                  <div className="text-sm">
                    {!entry.has_reservation ? (
                      <>
                        {/* 復元の前の値の無い行は、登録していた品とは限らない（TD-1300） */}
                        {previous !== null ? absentFromBackup : null}
                        <p>
                          この番号の予約が見つからないため、同じ番号を指定しては登録できません。
                        </p>
                        <p>
                          商品一覧で {label}{" "}
                          を探してください。無ければ、商品登録の画面で登録してください。
                        </p>
                        <p>登録した品の番号が前の番号と違うときは、ラベルを貼り替えてください。</p>
                      </>
                    ) : previous === null ? (
                      // 準備だけの予約を含む。登録していた品と断定しない（TD-1299）
                      <>
                        <p>この番号の予約が残っています。</p>
                        <p>復元の前に登録していた品か、商品 CSV で番号を準備しただけの品です。</p>
                        <p>必要な品なら登録してください。要らなければ、一覧から外せます。</p>
                        <p>貼ってあるラベルは、そのまま使えます。</p>
                      </>
                    ) : (
                      <>
                        {absentFromBackup}
                        <p>そのため、いまは登録がありません。</p>
                        <p>貼ってあるラベルは、そのまま使えます。</p>
                      </>
                    )}
                    {previous?.is_discontinued ? <p>前は廃番でした。</p> : null}
                  </div>
                  {lookup.isError ? lookupError(lookup) : null}
                  {entry.has_reservation ? (
                    <Button
                      type="button"
                      size="sm"
                      disabled={controlsDisabled || lookup.data !== "open"}
                      onClick={() => {
                        // 欄の値は渡さない。移り先が、この組の行を保存した一覧から読む（51 UI-01b-D27）
                        void navigate({
                          to: "/products/new",
                          search: {
                            reregisterCode: entry.product_code,
                            reregisterInstore: entry.instore_code,
                          },
                        });
                      }}
                    >
                      {label} を登録し直す
                    </Button>
                  ) : (
                    remove
                  )}
                  {details(
                    <>
                      <p>
                        商品キー <span className="font-mono">{entry.product_code}</span> ／
                        店内コード <span className="font-mono">{entry.instore_code}</span>
                      </p>
                      {!entry.has_reservation && previous !== null ? (
                        <>
                          <p>復元の前の内容です。商品登録の画面で入れるときに使ってください。</p>
                          <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1">
                            {previousFields(previous).map(([name, value]) => (
                              <div key={name} className="contents">
                                <dt className="text-muted-foreground">{name}</dt>
                                <dd>{value}</dd>
                              </div>
                            ))}
                          </dl>
                          <p>
                            初期在庫は、復元の直前の在庫数です。棚の数と違えば、棚の数を入れてください。
                          </p>
                          <p>
                            登録が済んで、この項目が残っていたら、「対応したので一覧から外す」で外してください。
                          </p>
                        </>
                      ) : null}
                      {previous?.is_discontinued ? (
                        <p>
                          登録すると、表示中の品（廃番でない品）になります。廃番に戻すときは、登録の後に商品の修正の画面で「廃番にする」を押してください。
                        </p>
                      ) : null}
                      {entry.has_reservation ? (
                        <>
                          <p>もう扱わない品は、一覧から外せます。</p>
                          {remove}
                        </>
                      ) : null}
                    </>,
                  )}
                </li>
              );
            })}
          </ul>
        </CardContent>
      </Card>
    </>
  );
}
