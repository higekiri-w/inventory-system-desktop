import { useCallback, useEffect, useState } from "react";
import { ChevronDown, Trash2 } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { STOCK_UNIT_LABELS } from "@/features/stock-inquiry/lib/format-stock-display";
import {
  SupplierPickerDialog,
  supplierCurrentLabel,
} from "@/features/suppliers/components/SupplierPickerDialog";
import {
  commands,
  type DraftNewProduct,
  type ProductBatchRequest,
  type ProductBatchResult,
  type ProductStockUnit,
  type ProductTaxRate,
  type ProductWithRelations,
  type UnconfirmedProductBatch,
} from "@/lib/bindings";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { formatDateTime } from "@/lib/date-time";
import { createPrefixedIdempotencyKey } from "@/lib/request-helpers";
import { unwrapResult, isInvokeError } from "@/lib/invoke";
import { describeError } from "@/lib/describe-error";
import { isLengthUnit } from "@/lib/unit-quantity";
import { refreshAfterBatch } from "@/lib/invalidation-contract";
import { useProductFormOptions } from "../hooks/useProductFormOptions";
import {
  newEntry,
  batchSupplierError,
  buildProducts,
  describeBatchError,
  checkGroups,
  type EntryRow,
  type GroupCheck,
} from "../lib/batch-entry";
import { normalizeJanCodeCandidate, suggestPluTarget, isValidSalesNumber } from "../lib/jan-code";

export function GroupReview({
  groups,
  onExisting,
  disabled = false,
}: {
  groups: GroupCheck[];
  onExisting: (p: ProductWithRelations, rowId: string) => void;
  disabled?: boolean;
}) {
  return (
    <div className="space-y-3">
      {groups.map((g) => (
        <div className="rounded-md border p-3" key={g.confirmation.jan_code}>
          <strong>同じ元JAN {g.confirmation.jan_code}</strong>
          {g.existing.map((p) => (
            <div key={p.product_code}>
              登録済み {p.name} {p.product_code}{" "}
              {p.is_discontinued
                ? "（廃番）"
                : g.confirmation.rows.map((id, i) => (
                    <Button
                      type="button"
                      key={id}
                      disabled={disabled}
                      variant="outline"
                      onClick={() => {
                        onExisting(p, id);
                      }}
                    >
                      {g.names[i]} は登録済みのこの商品
                    </Button>
                  ))}
            </div>
          ))}
          <p>別の商品として追加 {g.names.join(" ／ ")}</p>
        </div>
      ))}
    </div>
  );
}

function registrationAdvice(row: ProductBatchResult["rows"][number]): string {
  // 旧結果は店内コードだけを利用する。商品キーは販売番号とは限らない。
  const number = row.sales_number ?? row.instore_code;
  const valid = number && isValidSalesNumber(number);
  const sale = valid
    ? `販売番号 ${number}`
    : row.plu_target == null
      ? "登録時の販売番号は記録なし"
      : "販売番号なし";
  const register =
    row.plu_target == null
      ? "レジ対象は商品情報で確認"
      : row.plu_target
        ? "レジに反映"
        : "レジ登録対象外";
  return [sale, valid && row.instore_code ? "値札に店内コードを使用" : "", register]
    .filter(Boolean)
    .join(" ／ ");
}

export function AssignmentResult({
  result,
  entries = [],
}: {
  result: ProductBatchResult;
  entries?: EntryRow[];
}) {
  return (
    <div className="space-y-1 wrap-anywhere" role="status">
      {result.rows.map((r) => (
        <div key={r.row_id}>
          {r.product_name?.length
            ? r.product_name
            : entries.find((entry) => entry.row_id === r.row_id)?.product_name}{" "}
          商品コード {r.product_code} {registrationAdvice(r)}
        </div>
      ))}
      {result.reassigned.map((r) => (
        <div key={r.product_code}>
          登録済みの {r.product_name} {r.product_code} に店内コード {r.instore_code} が付きました。
          {registrationAdvice(r)}
        </div>
      ))}
      {result.warnings.map((w) => (
        <p key={w}>{w}</p>
      ))}
    </div>
  );
}

interface Props {
  rows: EntryRow[];
  onChange: (rows: EntryRow[]) => void;
  receiving?: boolean;
  disabled?: boolean;
}
export function BatchEntry({ rows, onChange, receiving = false, disabled = false }: Props) {
  const { departments, suppliers, departmentsQuery, suppliersQuery } = useProductFormOptions();
  const [supplierRow, setSupplierRow] = useState<string | null>(null);
  const supplierOptions = suppliersQuery.isError ? [] : suppliers;
  function focus(id?: string) {
    requestAnimationFrame(() =>
      document.getElementById(id ? "entry-name-" + id : "entry-add")?.focus(),
    );
  }
  function append(previous?: EntryRow, jan = "") {
    const next = newEntry(previous, jan);
    onChange([...rows, next]);
    focus(next.row_id);
  }
  return (
    <fieldset disabled={disabled} className="min-w-0 space-y-3">
      {departmentsQuery.isError && (
        <p role="alert">
          部門を読み込めません。
          <Button onClick={() => void departmentsQuery.refetch()}>再試行</Button>
        </p>
      )}
      {suppliersQuery.isError && (
        <p role="alert">
          取引先を読み込めません。
          <Button onClick={() => void suppliersQuery.refetch()}>再試行</Button>
        </p>
      )}
      {rows.map((r, i) => {
        const p = r.new_product;
        const label = (field: string) => `${String(i + 1)}行目の${field}`;
        const perMeter = isLengthUnit(r.stock_unit) ? "、1 m あたり" : "";
        const supplierName =
          p.supplier_id !== null && suppliersQuery.isPending
            ? "取引先を読み込んでいます"
            : supplierCurrentLabel(supplierOptions, p.supplier_id, "指定なし");
        const detailsLabel =
          p.supplier_id === null
            ? "メーカー品番・取引先"
            : `メーカー品番・取引先（${supplierName}）`;
        const change = (row: Partial<EntryRow>, product: Partial<DraftNewProduct> = {}) => {
          onChange(
            rows.map((current) =>
              current.row_id === r.row_id
                ? { ...current, ...row, new_product: { ...p, ...product } }
                : current,
            ),
          );
        };
        const field = (
          title: string,
          value: string,
          set: (text: string) => void,
          input?: { id?: string; inputMode?: "numeric" | "decimal" },
        ) => (
          <label className="grid content-start gap-1">
            {title}
            <Input
              aria-label={label(title)}
              {...input}
              value={value}
              onChange={(e) => {
                set(e.target.value);
              }}
            />
          </label>
        );
        const select = (
          title: string,
          value: string,
          options: [string, string][],
          set: (text: string) => void,
        ) => {
          const id = `entry-${r.row_id}-${title}`;
          return (
            <div className="grid content-start gap-1">
              <Label htmlFor={id}>{title}</Label>
              <Select value={value} onValueChange={set} disabled={disabled}>
                <SelectTrigger id={id} aria-label={label(title)} className="w-full min-w-24">
                  <SelectValue placeholder="選択してください" />
                </SelectTrigger>
                <SelectContent>
                  {options.map(([code, name]) => (
                    <SelectItem key={code} value={code}>
                      {name}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
          );
        };
        const jan = (text: string) => {
          change(
            {},
            {
              jan_code: text,
              no_jan: false,
              plu_target: r.pluTouched ? p.plu_target : suggestPluTarget(text),
            },
          );
        };
        return (
          <div className="space-y-3 rounded-md border p-3" key={r.row_id}>
            <div className="flex flex-wrap items-center gap-3">
              <strong>{i + 1}行目</strong>
              <Button
                type="button"
                variant="outline"
                size="sm"
                disabled={!isValidSalesNumber(p.jan_code)}
                aria-label={label("＋ 同じJANの色違いを追加")}
                onClick={() => {
                  append(r, p.jan_code);
                }}
              >
                ＋ 同じJANの色違いを追加
              </Button>
              <Button
                type="button"
                variant="outline"
                size="sm"
                aria-label={label("削除")}
                onClick={() => {
                  const next = rows.filter((row) => row !== r);
                  onChange(next);
                  focus(next[Math.min(i, next.length - 1)]?.row_id);
                }}
              >
                <Trash2 aria-hidden="true" />
                行を削除
              </Button>
            </div>
            <div className="grid gap-3 md:grid-cols-2 xl:grid-cols-[1.5fr_1.2fr_1fr_1fr_1fr]">
              {field(
                "商品名（必須）",
                r.product_name,
                (text) => {
                  change({ product_name: text });
                },
                { id: "entry-name-" + r.row_id },
              )}
              <div className="space-y-1">
                <label className="grid gap-1" htmlFor={"jan-" + r.row_id}>
                  元JAN
                  <Input
                    id={"jan-" + r.row_id}
                    aria-label={label("元JAN")}
                    inputMode="numeric"
                    disabled={p.no_jan}
                    value={p.jan_code}
                    onChange={(e) => {
                      jan(
                        (e.nativeEvent as InputEvent).isComposing
                          ? e.target.value
                          : normalizeJanCodeCandidate(e.target.value),
                      );
                    }}
                    onCompositionEnd={(e) => {
                      jan(normalizeJanCodeCandidate(e.currentTarget.value));
                    }}
                  />
                </label>
                <label>
                  <input
                    type="checkbox"
                    aria-label={label("番号なし")}
                    checked={p.no_jan}
                    onChange={(e) => {
                      change(
                        {},
                        {
                          no_jan: e.target.checked,
                          jan_code: "",
                          plu_target: r.pluTouched ? p.plu_target : false,
                        },
                      );
                    }}
                  />{" "}
                  番号なし
                </label>
              </div>
              {select(
                "部門（必須）",
                p.department_id?.toString() ?? "",
                departments.map((d) => [String(d.id), d.name]),
                (value) => {
                  change({}, { department_id: Number(value) });
                },
              )}
              {field(
                `売価（税込、必須${perMeter}）`,
                p.selling_price,
                (text) => {
                  change({}, { selling_price: text });
                },
                { inputMode: "numeric" },
              )}
              {field(
                `${receiving ? "実原価" : "原価"}（税抜、必須${perMeter}）`,
                receiving ? r.cost_price : p.normal_cost,
                (text) => {
                  change(
                    receiving ? { cost_price: text } : {},
                    receiving && p.manual_cost ? {} : { normal_cost: text },
                  );
                },
                { inputMode: "decimal" },
              )}
            </div>
            <div className="flex flex-wrap items-center gap-4">
              {select("単位", r.stock_unit, Object.entries(STOCK_UNIT_LABELS), (value) => {
                const unit = value as ProductStockUnit;
                change(
                  { stock_unit: unit },
                  r.syncTouched ? {} : { pos_stock_sync: !isLengthUnit(unit) },
                );
              })}
              {select(
                "税率",
                p.tax_rate,
                ["10", "8", "0"].map((value) => [value, value + "%"]),
                (value) => {
                  change({}, { tax_rate: value as ProductTaxRate });
                },
              )}
              {receiving ? (
                <>
                  {field(
                    "今回入庫（必須）",
                    r.quantity,
                    (text) => {
                      change({ quantity: text });
                    },
                    { inputMode: "decimal" },
                  )}
                  {field(
                    `通常原価（税抜、必須${perMeter}）`,
                    p.normal_cost,
                    (text) => {
                      change({}, { normal_cost: text, manual_cost: true });
                    },
                    { inputMode: "decimal" },
                  )}
                </>
              ) : (
                <>
                  <label>
                    <input
                      type="checkbox"
                      aria-label={label("棚にある分を入力")}
                      checked={r.shelf != null}
                      onChange={(e) => {
                        change({ shelf: e.target.checked ? "" : null });
                      }}
                    />{" "}
                    棚にある分を入力
                  </label>
                  {r.shelf != null &&
                    field(
                      "初期在庫（必須）",
                      r.shelf,
                      (text) => {
                        change({ shelf: text });
                      },
                      { inputMode: "decimal" },
                    )}
                </>
              )}
              <label>
                <input
                  type="checkbox"
                  aria-label={label("レジ登録対象")}
                  checked={p.plu_target}
                  onChange={(e) => {
                    change({ pluTouched: true }, { plu_target: e.target.checked });
                  }}
                />{" "}
                レジ登録対象
              </label>
              <label>
                <input
                  type="checkbox"
                  aria-label={label("POS販売で在庫を減らす")}
                  checked={p.pos_stock_sync}
                  onChange={(e) => {
                    change({ syncTouched: true }, { pos_stock_sync: e.target.checked });
                  }}
                />{" "}
                POS販売で在庫を減らす
              </label>
            </div>
            <details>
              <summary className="cursor-pointer wrap-anywhere" aria-label={label(detailsLabel)}>
                {detailsLabel}
              </summary>
              <div className="mt-2 flex flex-wrap gap-4">
                {field("メーカー品番", p.maker_code, (text) => {
                  change({}, { maker_code: text });
                })}
                <div className="grid min-w-0 gap-1">
                  <Label htmlFor={"entry-supplier-" + r.row_id}>取引先</Label>
                  <Button
                    type="button"
                    id={"entry-supplier-" + r.row_id}
                    aria-label={label("取引先 " + supplierName)}
                    aria-haspopup="dialog"
                    variant="outline"
                    className="w-full justify-between bg-control-surface"
                    disabled={disabled || suppliersQuery.isPending}
                    onClick={() => {
                      setSupplierRow(r.row_id);
                    }}
                  >
                    <span className="truncate">{supplierName}</span>
                    <ChevronDown
                      className="size-4 text-muted-foreground opacity-50"
                      aria-hidden="true"
                    />
                  </Button>
                  {supplierRow === r.row_id && (
                    <SupplierPickerDialog
                      open
                      onOpenChange={() => {
                        setSupplierRow(null);
                      }}
                      suppliers={supplierOptions}
                      isLoading={suppliersQuery.isLoading}
                      isError={suppliersQuery.isError}
                      onRetry={() => void suppliersQuery.refetch()}
                      leadingLabel="指定なし"
                      selected={p.supplier_id}
                      onSelect={(id) => {
                        change({}, { supplier_id: id });
                      }}
                      onCreated={async () => {
                        await suppliersQuery.refetch({ throwOnError: true });
                      }}
                    />
                  )}
                </div>
              </div>
            </details>
          </div>
        );
      })}
      <Button
        type="button"
        id="entry-add"
        variant="outline"
        onClick={() => {
          append(rows[rows.length - 1]);
        }}
      >
        ＋ 行を追加
      </Button>
    </fieldset>
  );
}

export function StandaloneBatch({
  onBack,
  onReturnToList,
  onDirty,
}: {
  onBack: () => void;
  onReturnToList: () => void;
  onDirty: (value: boolean) => void;
}) {
  // 未読・読取り失敗は undefined。未確認の結果がないと判明したときだけ null。
  const [batch, setBatch] = useState<UnconfirmedProductBatch | null>();
  const [attempt, setAttempt] = useState(0);
  const [readError, setReadError] = useState("");
  const [refreshFailedFor, setRefreshFailedFor] = useState<string>();
  const queryClient = useQueryClient();
  const showBatch = useCallback(
    (saved: UnconfirmedProductBatch | null) => {
      setBatch(saved);
      if (saved) {
        void refreshAfterBatch(queryClient, "products").catch(() => {
          setRefreshFailedFor(saved.idempotency_key);
        });
      }
    },
    [queryClient],
  );

  useEffect(() => {
    let active = true;
    void unwrapResult(commands.getUnconfirmedProductBatch(), {
      source: "commands",
      cmd: "get_unconfirmed_product_batch",
    })
      .then((saved) => {
        if (active) showBatch(saved);
      })
      .catch((e: unknown) => {
        if (active) setReadError(describeError(e));
      });
    return () => {
      active = false;
    };
  }, [attempt, showBatch]);
  const acknowledge = useMutation({
    mutationFn: (key: string) =>
      unwrapResult(commands.acknowledgeProductBatch(key), {
        source: "commands",
        cmd: "acknowledge_product_batch",
      }),
    retry: false,
  });
  return (
    <div className="space-y-4">
      <h2 className="text-xl font-semibold">商品をまとめて登録</h2>
      {batch === undefined ? (
        <>
          {readError ? (
            <p role="alert">
              前回の登録結果を読み込めませんでした。{readError}{" "}
              <Button
                onClick={() => {
                  setReadError("");
                  setAttempt(attempt + 1);
                }}
              >
                再試行
              </Button>
            </p>
          ) : (
            <p role="status">前回の登録結果を確認しています。</p>
          )}
          <Button variant="outline" onClick={onBack}>
            単品登録へ戻る
          </Button>
        </>
      ) : batch ? (
        <>
          {batch.created_at && (
            <p>前回の未確認の登録結果（登録日時 {formatDateTime(batch.created_at)}）</p>
          )}
          <p>{batch.result.rows.length}件を登録しました</p>
          <AssignmentResult result={batch.result} />
          {refreshFailedFor === batch.idempotency_key && (
            <p role="alert">登録済みです。一覧を開き直してください。</p>
          )}
          {acknowledge.isError && (
            <p role="alert">
              確認できませんでした。もう一度お試しください。{describeError(acknowledge.error)}
            </p>
          )}
          <div className="flex flex-wrap gap-3">
            <Button
              disabled={acknowledge.isPending}
              onClick={() => {
                acknowledge.mutate(batch.idempotency_key, {
                  onSuccess: () => {
                    setBatch(null);
                  },
                });
              }}
            >
              結果を確認して続ける
            </Button>
            <Button
              variant="outline"
              disabled={acknowledge.isPending}
              onClick={() => {
                acknowledge.mutate(batch.idempotency_key, { onSuccess: onReturnToList });
              }}
            >
              結果を確認して一覧へ戻る
            </Button>
          </div>
        </>
      ) : (
        <StandaloneBatchForm onBack={onBack} onDirty={onDirty} onSaved={showBatch} />
      )}
    </div>
  );
}

function StandaloneBatchForm({
  onBack,
  onDirty,
  onSaved,
}: {
  onBack: () => void;
  onDirty: (value: boolean) => void;
  onSaved: (result: UnconfirmedProductBatch) => void;
}) {
  const [rows, setRows] = useState<EntryRow[]>(() => [newEntry()]);
  const [checked, setChecked] = useState<{ groups: GroupCheck[]; req: ProductBatchRequest } | null>(
    null,
  );
  const [busy, setBusy] = useState(false);
  const [uncertain, setUncertain] = useState(false);
  const [error, setError] = useState("");
  const { departments, suppliersQuery } = useProductFormOptions();
  async function review() {
    setBusy(true);
    setError("");
    try {
      const products = buildProducts(rows, departments, suppliersQuery, false);
      const groups = await checkGroups(rows);
      setChecked({
        groups,
        req: {
          rows: products,
          confirmations: groups.map((g) => g.confirmation),
          idempotency_key: createPrefixedIdempotencyKey("batch"),
        },
      });
    } catch (e) {
      setError(e instanceof Error && !isInvokeError(e) ? e.message : describeError(e));
    } finally {
      setBusy(false);
    }
  }
  async function submit() {
    if (!checked || busy) return;
    const supplierError = !uncertain && batchSupplierError(rows, suppliersQuery);
    if (supplierError) {
      setChecked(null);
      setError(supplierError);
      return;
    }
    setBusy(true);
    setError("");
    try {
      const saved = await unwrapResult(commands.createProductBatch(checked.req), {
        source: "commands",
        cmd: "create_product_batch",
      });
      onDirty(false);
      onSaved({ idempotency_key: checked.req.idempotency_key, created_at: "", result: saved });
    } catch (e) {
      const unknown = !isInvokeError(e) || e.cmdError.kind === "internal";
      setUncertain(unknown);
      if (!unknown) setChecked(null);
      setError(describeBatchError(e));
    } finally {
      setBusy(false);
    }
  }
  return (
    <>
      {error && (
        <p role="alert" className="text-destructive">
          {error}
        </p>
      )}
      <BatchEntry
        rows={rows}
        onChange={(next) => {
          setRows(next);
          onDirty(true);
          setError("");
        }}
        disabled={busy || checked !== null}
      />
      {checked && (
        <GroupReview
          groups={checked.groups}
          disabled={busy || uncertain}
          onExisting={(product, id) => {
            const rest = rows.filter((row) => row.row_id !== id);
            setRows(rest.length ? rest : [newEntry()]);
            setChecked(null);
            onDirty(rest.length > 0);
            setError(product.name + " は登録済みなので、新規登録する行から外しました。");
          }}
        />
      )}
      <div className="flex flex-wrap gap-3">
        {checked ? (
          <>
            <Button disabled={busy} onClick={() => void submit()}>
              {uncertain
                ? "同じ登録の結果を確認"
                : checked.groups.length
                  ? "別の商品としてまとめて登録"
                  : "まとめて登録"}
            </Button>
            <Button
              variant="outline"
              disabled={busy || uncertain}
              onClick={() => {
                setChecked(null);
              }}
            >
              入力に戻る
            </Button>
          </>
        ) : (
          <>
            <Button disabled={busy || !rows.length} onClick={() => void review()}>
              内容を確認
            </Button>
            <Button variant="outline" disabled={busy} onClick={onBack}>
              単品登録へ戻る
            </Button>
          </>
        )}
      </div>
    </>
  );
}
