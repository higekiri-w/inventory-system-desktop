// src/features/backup-restore/RestoreMissingProducts.tsx
//
// UI-11b: 復元の後の「未登録の品」一覧（68 §68.4、43 §43.9、D-188）。
// 一覧は restore が `app_settings` の `restore_missing_products` に残した JSON で、開くたびに各不変キーを
// 今の DB へ照会する。登録済みの行は除き、無い行だけを出す。採番表の予約はここから変えない。

import { useQueries, useMutation } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";
import { useEffect, useState } from "react";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { commands, type AppSetting, type RestoreMissingProduct } from "@/lib/bindings";
import { describeError } from "@/lib/describe-error";
import { CMD_ERROR_KIND, isInvokeError, unwrapResult } from "@/lib/invoke";

export const RESTORE_MISSING_PRODUCTS_KEY = "restore_missing_products";

const NO_RESERVATION_TEXT =
  "この番号の予約が見つからないため、同じ番号では登録できません。商品を新しく登録し、新しい番号のラベルに貼り替えてください";

// 商品登録から戻った訪問の印（1 回だけ。reload で消える）。最後の 1 品を登録し直した訪問で「0 件」を出す
let returnedFromReregister = false;

/** 再登録の保存の後、一覧へ戻る前に呼ぶ */
export function markReturnedFromReregister(): void {
  returnedFromReregister = true;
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

/** 保存された一覧を読む。key が無ければ空、JSON として読めない・行の形が違えば null（読取りの失敗） */
export function parseRestoreMissingProducts(
  settings: AppSetting[],
): RestoreMissingProduct[] | null {
  const stored = settings.find((setting) => setting.key === RESTORE_MISSING_PRODUCTS_KEY);
  if (stored === undefined) return [];
  try {
    const parsed: unknown = JSON.parse(stored.value);
    return Array.isArray(parsed) && parsed.every(isRestoreMissingProduct) ? parsed : null;
  } catch {
    return null;
  }
}

const samePair = (a: RestoreMissingProduct, b: RestoreMissingProduct) =>
  a.product_code === b.product_code && a.instore_code === b.instore_code;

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
  // この訪問で最後の行を外したら「0 件」を出す（再訪では入口ごと出さない）
  const [handledInVisit, setHandledInVisit] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);
  // 保存の後の読み直しに失敗した（画面の一覧は保存の前のまま）
  const [reloadFailed, setReloadFailed] = useState(false);
  // render の中で読むと StrictMode の捨てる render が印を先に消すので、effect で 1 回だけ取り込む（UI-11b-D11 と同じ）
  useEffect(() => {
    if (returnedFromReregister) {
      returnedFromReregister = false;
      setHandledInVisit(true);
    }
  }, []);
  const reload = async () => {
    setReloadFailed((await onSaved()).isError);
  };

  const lookups = useQueries({
    queries: (entries ?? []).map((entry) => ({
      // 開くたびに照会する（登録から戻ったときも）。cache を残さない
      queryKey: ["backup-restore", "missing-product", entry.product_code],
      queryFn: async (): Promise<"registered" | "missing"> => {
        try {
          await unwrapResult(commands.getProduct(entry.product_code), {
            source: "commands",
            cmd: "get_product",
          });
          return "registered";
        } catch (error) {
          if (isInvokeError(error) && error.cmdError.kind === CMD_ERROR_KIND.NOT_FOUND) {
            return "missing";
          }
          throw error;
        }
      },
      staleTime: 0,
      gcTime: 0,
      retry: 0,
    })),
  });

  const removeMutation = useMutation({
    mutationFn: async (target: RestoreMissingProduct) => {
      // 選んだキーと番号の組だけを除く（ほかの行と、採番表の予約は変えない）
      const rest = (entries ?? []).filter((entry) => !samePair(entry, target));
      await unwrapResult(
        commands.updateSetting({ key: RESTORE_MISSING_PRODUCTS_KEY, value: JSON.stringify(rest) }),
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

  if (entries === null) {
    return (
      <Alert variant="destructive">
        <AlertTitle>未登録の品の一覧を読めませんでした</AlertTitle>
        <AlertDescription>
          保存されている一覧の形が読めません。開発の担当へ連絡してください。
        </AlertDescription>
      </Alert>
    );
  }
  const rows = entries.map((entry, index) => ({ entry, lookup: lookups[index] }));
  // 登録済みと数えるのは、照会が成功して商品があった行だけ（読取りの失敗は残す）
  const remaining = rows.filter(({ lookup }) => lookup.data !== "registered");
  if (remaining.length === 0) {
    return handledInVisit ? (
      <Alert>
        <AlertTitle>未登録の品は 0 件です</AlertTitle>
      </Alert>
    ) : null;
  }
  const controlsDisabled = locked || isSaving || reloadFailed;

  return (
    <Card>
      <CardHeader>
        <CardTitle>未登録の品（残り {remaining.length.toLocaleString()} 件）</CardTitle>
      </CardHeader>
      <CardContent className="space-y-3">
        <p className="text-sm">
          控えを戻したあと、アプリに無くなった品です。店にまだある品は登録し直し、もう扱わない品は「対応したので一覧から外す」を押してください。
        </p>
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
          {remaining.map(({ entry, lookup }) => {
            const label = entry.name ?? entry.product_code;
            return (
              <li
                key={`${entry.product_code}-${entry.instore_code}`}
                className="space-y-2 rounded-md border p-3"
              >
                <p className="font-medium">{entry.name ?? "（品名は分かりません）"}</p>
                <p className="text-sm">
                  商品キー <span className="font-mono">{entry.product_code}</span> ／ 店内コード{" "}
                  <span className="font-mono">{entry.instore_code}</span>
                </p>
                {lookup.isError ? (
                  <div className="space-y-2 text-sm text-destructive">
                    <p>この品が登録済みかを確かめられませんでした: {describeError(lookup.error)}</p>
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      onClick={() => void lookup.refetch()}
                    >
                      もう一度確かめる
                    </Button>
                  </div>
                ) : null}
                {entry.has_reservation ? null : <p className="text-sm">{NO_RESERVATION_TEXT}</p>}
                <div className="flex flex-wrap gap-2">
                  <Button
                    type="button"
                    size="sm"
                    disabled={
                      controlsDisabled || !entry.has_reservation || lookup.data !== "missing"
                    }
                    aria-label={`この番号で登録し直す: ${label}`}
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
                    この番号で登録し直す
                  </Button>
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    disabled={controlsDisabled}
                    aria-label={`対応したので一覧から外す: ${label}`}
                    onClick={() => {
                      removeMutation.mutate(entry);
                    }}
                  >
                    対応したので一覧から外す
                  </Button>
                </div>
              </li>
            );
          })}
        </ul>
      </CardContent>
    </Card>
  );
}
