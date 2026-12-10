// src/features/backup-restore/RestoreMissingProducts.tsx
//
// UI-11b: 復元の後の「復元の後に直す品」一覧（68 §68.4、43 §43.9、D-188、TD-1279）。
// 一覧は restore が `app_settings` に残した 2 つの JSON（控えに無い品 `restore_missing_products` と、
// 元JAN を空にした品 `restore_jan_cleared_products`）で、開くたびに各不変キーを今の DB へ照会する。
// 直し終わった品（登録し直した品、JAN を入れ直した品）は除く。直せない品は「対応したので一覧から外す」で外せる
// （TD-1261・TD-1281）。採番表の予約はここから変えない。

import { useQueries, useMutation } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";
import { useEffect, useState } from "react";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import {
  commands,
  type AppSetting,
  type RestoreJanClearedProduct,
  type RestoreMissingProduct,
} from "@/lib/bindings";
import { describeError } from "@/lib/describe-error";
import { CMD_ERROR_KIND, isInvokeError, unwrapResult } from "@/lib/invoke";

export const RESTORE_MISSING_PRODUCTS_KEY = "restore_missing_products";
export const RESTORE_JAN_CLEARED_PRODUCTS_KEY = "restore_jan_cleared_products";

// 商品登録・商品 CSV の取込みから戻った訪問の印（1 回だけ。reload で消える）。最後の 1 品を直した訪問で「0 件」を出す
let returnedFromFix = false;

/** 再登録の保存・JAN を入れ直す取込みの後、一覧へ戻る前に呼ぶ */
export function markReturnedFromFix(): void {
  returnedFromFix = true;
}

const isStringOrNull = (value: unknown) => value === null || typeof value === "string";

function isRestoreMissingProduct(value: unknown): value is RestoreMissingProduct {
  if (typeof value !== "object" || value === null) return false;
  const row = value as Record<string, unknown>;
  return (
    typeof row.product_code === "string" &&
    typeof row.instore_code === "string" &&
    typeof row.has_reservation === "boolean" &&
    isStringOrNull(row.name) &&
    isStringOrNull(row.jan_code)
  );
}

function isRestoreJanClearedProduct(value: unknown): value is RestoreJanClearedProduct {
  if (typeof value !== "object" || value === null) return false;
  const row = value as Record<string, unknown>;
  return (
    typeof row.product_code === "string" &&
    typeof row.name === "string" &&
    typeof row.number === "string" &&
    typeof row.holder_product_code === "string" &&
    isStringOrNull(row.holder_name)
  );
}

/** 保存された一覧を読む。key が無ければ空、JSON として読めない・行の形が違えば null（読取りの失敗） */
function parseList<T>(
  settings: AppSetting[],
  key: string,
  isRow: (value: unknown) => value is T,
): T[] | null {
  const stored = settings.find((setting) => setting.key === key);
  if (stored === undefined) return [];
  try {
    const parsed: unknown = JSON.parse(stored.value);
    return Array.isArray(parsed) && parsed.every(isRow) ? parsed : null;
  } catch {
    return null;
  }
}

export function parseRestoreMissingProducts(
  settings: AppSetting[],
): RestoreMissingProduct[] | null {
  return parseList(settings, RESTORE_MISSING_PRODUCTS_KEY, isRestoreMissingProduct);
}

const samePair = (a: RestoreMissingProduct, b: RestoreMissingProduct) =>
  a.product_code === b.product_code && a.instore_code === b.instore_code;

/** 品名が分からない品の呼び方 */
const nameOf = (name: string | null, productCode: string) => name ?? `商品キー ${productCode} の品`;

export interface RestoreMissingProductsProps {
  settings: AppSetting[] | undefined;
  /** 復元・事前の控えの最中は行の操作を待たせる */
  locked: boolean;
  /** 「対応したので一覧から外す」の保存中は、復元を待たせる */
  onSavingChange: (saving: boolean) => void;
  /** 保存の後に設定を読み直す。読めなかったら `isError`（古い一覧のままなので、次の変更を止める） */
  onSaved: () => Promise<{ isError: boolean }>;
}

export function RestoreMissingProducts({
  settings,
  locked,
  onSavingChange,
  onSaved,
}: RestoreMissingProductsProps) {
  const navigate = useNavigate();
  const entries = settings === undefined ? [] : parseRestoreMissingProducts(settings);
  const janEntries =
    settings === undefined
      ? []
      : parseList(settings, RESTORE_JAN_CLEARED_PRODUCTS_KEY, isRestoreJanClearedProduct);
  // この訪問で最後の行を外したら「0 件」を出す（再訪では入口ごと出さない）
  const [handledInVisit, setHandledInVisit] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);
  // 保存の後の読み直しに失敗した（画面の一覧は保存の前のまま）
  const [reloadFailed, setReloadFailed] = useState(false);
  // render の中で読むと StrictMode の捨てる render が印を先に消すので、effect で 1 回だけ取り込む（UI-11b-D11 と同じ）
  useEffect(() => {
    if (returnedFromFix) {
      returnedFromFix = false;
      setHandledInVisit(true);
    }
  }, []);
  const reload = async () => {
    setReloadFailed((await onSaved()).isError);
  };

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
    queries: (entries ?? []).map((entry) => lookup(entry.product_code, "missing")),
  });
  const janLookups = useQueries({
    queries: (janEntries ?? []).map((entry) => lookup(entry.product_code, "jan")),
  });

  const removeMutation = useMutation({
    // 選んだ品だけを除いた一覧を、その一覧の key に保存する（もう 1 つの一覧と、採番表の予約は変えない）
    mutationFn: async (target: { key: string; rest: unknown[] }) => {
      await unwrapResult(
        commands.updateSetting({ key: target.key, value: JSON.stringify(target.rest) }),
        { source: "commands", cmd: "update_setting" },
      );
      await reload();
    },
    retry: 0,
    onMutate: () => {
      setSaveError(null);
    },
    onSuccess: () => {
      setHandledInVisit(true);
    },
    onError: (error: unknown) => {
      setSaveError(describeError(error));
    },
  });
  const isSaving = removeMutation.isPending;
  useEffect(() => {
    onSavingChange(isSaving);
  }, [isSaving, onSavingChange]);

  if (entries === null || janEntries === null) {
    return (
      <Alert variant="destructive">
        <AlertTitle>復元の後に直す品の一覧を読めませんでした</AlertTitle>
        <AlertDescription>
          保存されている一覧の形が読めません。開発の担当へ連絡してください。
        </AlertDescription>
      </Alert>
    );
  }
  // 直し終わったと数えるのは、照会が成功した行だけ（読取りの失敗は残す）
  const janRemaining = janEntries
    .map((entry, index) => ({ entry, lookup: janLookups[index] }))
    .filter(({ lookup }) => lookup.data !== "done");
  const remaining = entries
    .map((entry, index) => ({ entry, lookup: lookups[index] }))
    .filter(({ lookup }) => lookup.data !== "done");
  const count = janRemaining.length + remaining.length;
  if (count === 0) {
    return handledInVisit ? (
      <Alert>
        <AlertTitle>復元の後に直す品は 0 件です</AlertTitle>
      </Alert>
    ) : null;
  }
  const controlsDisabled = locked || isSaving || reloadFailed;
  const lookupError = (failed: { error: unknown; refetch: () => unknown }) => (
    <div className="space-y-2 text-sm text-destructive">
      <p>この品が直し終わったかを確かめられませんでした: {describeError(failed.error)}</p>
      <Button type="button" variant="outline" size="sm" onClick={() => void failed.refetch()}>
        もう一度確かめる
      </Button>
    </div>
  );
  const removeButton = (label: string, key: string, rest: unknown[]) => (
    <Button
      type="button"
      variant="outline"
      size="sm"
      disabled={controlsDisabled}
      aria-label={`対応したので一覧から外す: ${label}`}
      onClick={() => {
        removeMutation.mutate({ key, rest });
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

  return (
    <Card>
      <CardHeader>
        <CardTitle>復元の後に直す品（残り {count.toLocaleString()} 件）</CardTitle>
      </CardHeader>
      <CardContent className="space-y-3">
        {saveError !== null ? (
          <Alert variant="destructive">
            <AlertTitle>一覧を保存できませんでした</AlertTitle>
            <AlertDescription>{saveError}</AlertDescription>
          </Alert>
        ) : null}
        {reloadFailed ? (
          <Alert variant="destructive">
            <AlertTitle>最新の一覧を読めませんでした</AlertTitle>
            <AlertDescription className="space-y-2">
              <p>
                保存はできましたが、この画面の一覧は保存の前のままです。読み直すまで、一覧の操作はできません。
              </p>
              <Button type="button" variant="outline" size="sm" onClick={() => void reload()}>
                一覧を読み直す
              </Button>
            </AlertDescription>
          </Alert>
        ) : null}
        <ul className="space-y-3">
          {janRemaining.map(({ entry, lookup }) => {
            const holder = nameOf(entry.holder_name, entry.holder_product_code);
            return (
              <li key={`jan-${entry.product_code}`} className="space-y-2 rounded-md border p-3">
                <p className="font-medium">{entry.name} の JAN を入れ直してください</p>
                <div className="text-sm">
                  <p>{entry.name} の JAN が空になっています。</p>
                  <p>
                    前の JAN の番号は、いま {holder} に貼ったラベルの店内コードとして使っています。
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
                      {entry.name}（商品キー <span className="font-mono">{entry.product_code}</span>
                      ）の JAN から外し、
                      {holder}（商品キー{" "}
                      <span className="font-mono">{entry.holder_product_code}</span>
                      ）の店内コードに付けました。
                    </p>
                    <p>JAN が無い品や、もう扱わない品は、一覧から外せます。</p>
                    {removeButton(
                      entry.name,
                      RESTORE_JAN_CLEARED_PRODUCTS_KEY,
                      janEntries.filter((other) => other.product_code !== entry.product_code),
                    )}
                  </>,
                )}
              </li>
            );
          })}
          {remaining.map(({ entry, lookup }) => {
            const label = nameOf(entry.name, entry.product_code);
            // 選んだキーと番号の組だけを除く
            const remove = removeButton(
              label,
              RESTORE_MISSING_PRODUCTS_KEY,
              entries.filter((other) => !samePair(other, entry)),
            );
            return (
              <li
                key={`${entry.product_code}-${entry.instore_code}`}
                className="space-y-2 rounded-md border p-3"
              >
                <p className="font-medium">
                  {label} を{entry.has_reservation ? "もう一度" : "新しく"}登録してください
                </p>
                <div className="text-sm">
                  <p>{label} は、戻したバックアップより後に登録した品です。</p>
                  <p>そのため、いまは登録がありません。</p>
                  {entry.has_reservation ? (
                    <p>貼ってあるラベルは、そのまま使えます。</p>
                  ) : (
                    <>
                      <p>この番号の予約が見つからないため、同じ番号では登録できません。</p>
                      <p>商品を新しく登録し、新しい番号のラベルに貼り替えてください。</p>
                    </>
                  )}
                </div>
                {lookup.isError ? lookupError(lookup) : null}
                {entry.has_reservation ? (
                  <Button
                    type="button"
                    size="sm"
                    disabled={controlsDisabled || lookup.data !== "open"}
                    onClick={() => {
                      void navigate({
                        to: "/products/new",
                        search: {
                          reregisterCode: entry.product_code,
                          reregisterInstore: entry.instore_code,
                          reregisterJan: entry.jan_code ?? undefined,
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
                      商品キー <span className="font-mono">{entry.product_code}</span> ／ 店内コード{" "}
                      <span className="font-mono">{entry.instore_code}</span>
                    </p>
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
  );
}
