// src/features/products/ProductFormPage.tsx
//
// UI-01b 商品登録・修正 page。

import { useCallback, useEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { AlertTriangle, ClipboardCheck } from "lucide-react";
import { toast } from "sonner";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { PageHeader } from "@/components/patterns/PageHeader";
import { UnsavedChangesDialog } from "@/components/patterns/UnsavedChangesDialog";
import { PageShell } from "@/components/patterns/PageShell";
import { useUnsavedChangesWarning } from "@/hooks/useUnsavedChangesWarning";
import {
  commands,
  type JanCandidate,
  type ProductCreateRequest,
  type ProductWithRelations,
  type RestorePreviousProduct,
} from "@/lib/bindings";
import { describeError } from "@/lib/describe-error";
import { invalidateByContract, invalidationContract } from "@/lib/invalidation-contract";
import { isInvokeError, unwrapResult } from "@/lib/invoke";
import { queryKeys } from "@/lib/query-keys";
import { createPrefixedIdempotencyKey } from "@/lib/request-helpers";
import {
  formatPreviousStockRange,
  restoreMissingLabel,
} from "@/features/backup-restore/RestoreMissingProducts";
import { JanCandidatesDialog } from "./components/JanCandidatesDialog";
import { StandaloneBatch } from "./components/BatchEntry";
import { ProductForm } from "./components/ProductForm";
import { useProductFormOptions } from "./hooks/useProductFormOptions";
import { useRestoredPrevious } from "./hooks/useRestoredPrevious";
import {
  buildCreateProductRequest,
  buildUpdateProductRequest,
  createProductFormDefaults,
  productToFormValues,
  type ProductFormValues,
} from "./lib/product-form-request";
import { sanitizeProductListReturnTo } from "./lib/return-to";

export interface ProductFormPageProps {
  mode: "create" | "edit";
  productCode?: string;
  returnTo?: string;
  onNavigateToList: (returnTo: string) => void;
  /** UI-01b-D26: 同じ元JAN の候補から「同じ商品」として選んだ商品の修正の画面へ移る */
  onNavigateToProduct?: (productCode: string, returnTo: string) => void;
  /** 51 の D-118 の節: 在庫連動を始める拒否（`recount_required`）の「今の数を入れる」の導線（73 の入口） */
  onNavigateToStocktake?: (search: { product: string; returnTo: string }) => void;
  /**
   * 51 §7.5 Create 2a: 復元の後の再登録（68 §68.4「□□ を登録し直す」）。前の商品キー・店内コードで登録し直す。
   * 欄に入れる値は受けない（この組の行を、保存した一覧から開くたびに読む。UI-01b-D27）
   */
  reregister?: { productCode: string; instoreCode: string };
  /** UI-01b-D2: 再登録の保存の後は「復元の後に直す品」の一覧へ戻る */
  onNavigateToMissingList?: () => void;
}

/** 51 §7.5 手順 4b: 再登録の二択（毎回未選択で開く。TD-1259） */
const REREGISTER_CHOICES = [
  {
    pluTarget: true,
    label: "レジにも登録する（前の登録があれば今の品名・売価に更新する）",
    help: "PLU書出しの未反映の一覧に載ります。次の書出しの内容をレジに取り込むと反映されます。",
  },
  {
    pluTarget: false,
    label: "アプリにだけ登録し直す（レジは変えない）",
    help: "PLU書出しの対象から外れます。以後アプリで売価を変えてもレジには届きません。",
  },
] as const;
const REREGISTER_CHOICE_REQUIRED =
  "レジにも登録するか、アプリにだけ登録し直すかを選んでから保存してください";
/** 51 §7.5 Create 2a: 前の取引先が今の候補に無い（か、候補を取得できない）間は、利用者が選ぶまで保存しない */
const REREGISTER_SUPPLIER_REQUIRED = "取引先を選び直してから保存してください";

/** 51 の D-118 の節の見出しと文（在庫連動を始める拒否）。画面の語で書き、BIZ の message は出さない */
const RECOUNT_REQUIRED_TITLE = "「POS販売で在庫を減らす」にできません";
const RECOUNT_REQUIRED_TEXT =
  "「減らさない」の間の売上が在庫の数に入っているか確認できません。「今の数を入れる」で棚の数を入れてから、もう一度「減らす」にして保存してください";

/** 51 §7.5 Create 2a・UI-01b-D29: 初期在庫の欄の下の文（「POS販売で在庫を減らす」のオン・オフで出し分けない） */
function RestoredStockNotice({ previous }: { previous: RestorePreviousProduct }) {
  return (
    <div className="space-y-1 text-sm text-muted-foreground">
      <p>復元の前の在庫数を入れてあります。棚の数と違えば直してください。</p>
      {previous.stock_range !== null ? (
        <p>復元の前も要再確認でした（{formatPreviousStockRange(previous)}）。</p>
      ) : null}
      <p>
        控えを取った日より後の日の売上は、この品を登録する前に取り込んでください。上の在庫数にもう入っている売上を、登録した後に取り込むと、その分が二重に引かれることがあります。
      </p>
      <p>
        復元の前にまだ取り込んでいなかった売上は、先に取り込むと、この品の在庫から引かれません。「売上データ取込み」の「商品別CSV取込み（Z004）」タブの「取り込んだ記録を見る」から、その精算の「詳細を見る」を開き、「明細」でこの品の売上が別の品に入っていないかを確かめてから、初期在庫を棚の数に合わせてください。
      </p>
    </div>
  );
}

function supplierMessage(failed: boolean, pending: boolean) {
  // UI-01b-D8 の「取引先未指定なら保存可能」は、前の取引先が無い品だけ（51 §7.5 Create 2a）
  return !failed
    ? null
    : pending
      ? "復元の前の取引先を選び直せないため、この状態では保存できません。時間をおいて、この画面を開き直してください。"
      : "取引先を指定しない登録・保存は続行できます。";
}

function useBatchEntry(
  canBatch: boolean,
  isDirty: boolean,
  saving: boolean,
  onReturnToList: () => void,
) {
  const [batchOpen, setBatchOpen] = useState(false);
  const [batchDirty, setBatchDirty] = useState(false);
  const [discardBatch, setDiscardBatch] = useState(false);
  const unsavedChanges = useUnsavedChangesWarning(isDirty || batchDirty);
  const panel =
    canBatch && batchOpen ? (
      <PageShell>
        <UnsavedChangesDialog warning={unsavedChanges} />
        <UnsavedChangesDialog
          warning={{
            isBlocked: discardBatch,
            continueEditing: () => {
              setDiscardBatch(false);
            },
            discardAndProceed: () => {
              setDiscardBatch(false);
              setBatchDirty(false);
              setBatchOpen(false);
            },
          }}
        />
        <StandaloneBatch
          onDirty={setBatchDirty}
          onReturnToList={() => {
            // 離脱を取り消したら、未保存の単品をそのまま編集できるようにする。
            if (isDirty) setBatchOpen(false);
            onReturnToList();
          }}
          onBack={() => {
            if (batchDirty) setDiscardBatch(true);
            else setBatchOpen(false);
          }}
        />
      </PageShell>
    ) : null;
  const action = canBatch ? (
    <Button
      variant="outline"
      disabled={saving}
      onClick={() => {
        setBatchOpen(true);
      }}
    >
      まとめて登録
    </Button>
  ) : undefined;
  return { panel, action, unsavedChanges };
}

export function ProductFormPage({
  mode,
  productCode,
  returnTo,
  onNavigateToList,
  onNavigateToProduct,
  onNavigateToStocktake,
  reregister,
  onNavigateToMissingList,
}: ProductFormPageProps) {
  const queryClient = useQueryClient();
  const safeReturnTo = sanitizeProductListReturnTo(returnTo);
  const options = useProductFormOptions();
  const { departmentsQuery, suppliersQuery, departments, suppliers } = options;
  const [values, setValues] = useState<ProductFormValues>(createProductFormDefaults);
  const [savedValues, setSavedValues] = useState<ProductFormValues>(createProductFormDefaults);
  const [formErrors, setFormErrors] = useState<Partial<Record<keyof ProductFormValues, string>>>(
    {},
  );
  const [saveError, setSaveError] = useState<string | null>(null);
  // recount_required の回復の導線を出すか（回復先は action によらず 73 の「今の数を入れる」）
  const [recountRequired, setRecountRequired] = useState(false);
  const recountNoticeRef = useRef<HTMLDivElement>(null);
  const [posSyncTouched, setPosSyncTouched] = useState(false);
  const [pluTargetTouched, setPluTargetTouched] = useState(false);
  const [currentProduct, setCurrentProduct] = useState<ProductWithRelations | null>(null);
  // UI-01b-D26: 同じ元JAN の候補（表示した集合）と、送り直しに使う request
  const [janCandidates, setJanCandidates] = useState<{
    candidates: JanCandidate[];
    request: ProductCreateRequest;
  } | null>(null);
  // 候補を確認して送ったが、結果を受け取れていない request（入力が同じ再送は、確認済みのキーごと同じ内容で送る）
  const [confirmedRequest, setConfirmedRequest] = useState<ProductCreateRequest | null>(null);
  // 51 §7.5 Create 5: 再送の鍵は初回の送信の前に用意し、応答を失った再送は同じ鍵で送る。成功したら次の鍵に替える
  const [idempotencyKey, setIdempotencyKey] = useState(() =>
    createPrefixedIdempotencyKey("product-create"),
  );

  // 案内は保存の button から離れた欄の下に出るので、案内の領域へ focus を移す（51）
  useEffect(() => {
    if (recountRequired) recountNoticeRef.current?.focus();
  }, [recountRequired]);

  // 51 §7.5 Create 2a: 復元の後の再登録は、復元の前の値を読込み値として入れて開く
  const applyRestored = useCallback((next: ProductFormValues) => {
    // 離脱の基準も同じ値にする（開いただけでは未保存の変更にしない）
    setValues(next);
    setSavedValues(next);
    // 復元した「POS販売で在庫を減らす」は利用者が選んだ値として扱う（数量単位の変更の提案で書き換えない）
    setPosSyncTouched(true);
  }, []);
  const restored = useRestoredPrevious(reregister, options, applyRestored);
  const { previous } = restored;

  const productQuery = useQuery({
    queryKey: queryKeys.productForm.product(productCode ?? ""),
    queryFn: () =>
      unwrapResult(commands.getProduct(productCode ?? ""), {
        source: "commands",
        cmd: "get_product",
      }),
    enabled: mode === "edit" && productCode !== undefined,
    staleTime: 0,
    gcTime: 5 * 60_000,
    retry: 0,
  });

  useEffect(() => {
    if (mode === "create") {
      // 再登録は組ごとにマウントし、useRestoredPrevious が初期化する。
      if (reregister !== undefined) return;
      setValues(createProductFormDefaults);
      setSavedValues(createProductFormDefaults);
      setCurrentProduct(null);
      setPluTargetTouched(false);
      return;
    }
    if (productQuery.data !== undefined) {
      const nextValues = productToFormValues(productQuery.data);
      setCurrentProduct(productQuery.data);
      setValues(nextValues);
      setSavedValues(nextValues);
      setPluTargetTouched(false);
    }
  }, [mode, productQuery.data, reregister]);

  const createMutation = useMutation({
    mutationFn: (request: ProductCreateRequest) =>
      unwrapResult(commands.createProduct(request), {
        source: "commands",
        cmd: "create_product",
      }),
    onSuccess: async (result, request) => {
      setSaveError(null);
      setJanCandidates(null);
      setConfirmedRequest(null);
      setIdempotencyKey(createPrefixedIdempotencyKey("product-create"));
      // UI-USW-D1: 保存成功後の画面遷移を離脱ガードで遮らないよう、先に基準値を同期する。
      flushSync(() => {
        setSavedValues({ ...values });
      });
      // UI-01b-D14: 保存成功 toast は navigate より前に発火する。UI-01b-D26: 店内コードが付いた商品は 1 件 1 行で説明に添える
      toast.success(
        `商品「${values.name.trim()}」を登録しました（商品コード: ${result.product_code}）`,
        {
          id: "product-save-success",
          duration: 5000,
          description:
            result.warnings.length > 0 ? (
              <ul>
                {result.warnings.map((warning) => (
                  <li key={warning}>{warning}</li>
                ))}
              </ul>
            ) : undefined,
        },
      );
      if (request.confirmed_candidate_keys !== null) {
        // C23（D-188）: 店内コードが付いた既存品の修正の画面も古くなる
        await invalidateByContract(queryClient, invalidationContract.productCreateSharedJan());
      } else {
        await invalidateByContract(queryClient, invalidationContract.productCreate());
      }
      if (reregister !== undefined && onNavigateToMissingList !== undefined) {
        onNavigateToMissingList();
        return;
      }
      onNavigateToList(safeReturnTo);
    },
    onError: (error, request) => {
      // 型で分岐し message を解析しない。候補の無い duplicate は通常の error として出す（40 §5.3、UI-01b-D26）。
      // 確認の後の送り直しで候補が変わっていたら、BIZ が返した今の候補で確認し直す
      // 候補の集合を返した拒否（空の集合を含む）は、BIZ が何も書かずに止めた答え
      const candidates =
        isInvokeError(error) &&
        error.cmdError.kind === "duplicate" &&
        error.cmdError.field === "jan_code"
          ? (error.cmdError.jan_candidates ?? null)
          : null;
      if (candidates !== null && candidates.length > 0) {
        setConfirmedRequest(null);
        setJanCandidates({ candidates, request });
        return;
      }
      setJanCandidates(null);
      // 確認の後の失敗は、保存されたかが分からない（応答の喪失を含む）。同じ入力の再送のために残す。
      // 空の候補の集合の拒否では解く（次の登録は今の候補で送る。51 §7.5）
      setConfirmedRequest(
        candidates === null && request.confirmed_candidate_keys !== null ? request : null,
      );
      setSaveError(describeError(error));
    },
  });

  const submitCreate = () => {
    // 再登録は二択を選ぶまで保存しない（選んだ値は PLU 対象の欄と同じ値）
    if (reregister !== undefined && !pluTargetTouched) {
      setSaveError(REREGISTER_CHOICE_REQUIRED);
      return;
    }
    if (restored.supplierPending) {
      setSaveError(REREGISTER_SUPPLIER_REQUIRED);
      return;
    }
    const built = buildCreateProductRequest(
      values,
      departments,
      idempotencyKey,
      reregister === undefined
        ? null
        : { product_code: reregister.productCode, instore_code: reregister.instoreCode },
    );
    setFormErrors(built.errors);
    if (built.request === null) return;
    const unchanged =
      confirmedRequest !== null &&
      JSON.stringify({ ...confirmedRequest, confirmed_candidate_keys: null }) ===
        JSON.stringify(built.request);
    createMutation.mutate(unchanged ? confirmedRequest : built.request);
  };

  const updateMutation = useMutation({
    mutationFn: async () => {
      if (currentProduct === null || productCode === undefined) {
        throw new Error("商品が見つかりません");
      }
      const built = buildUpdateProductRequest(values, currentProduct);
      setFormErrors(built.errors);
      if (built.request === null) throw new Error("validation");
      return unwrapResult(commands.updateProduct(productCode, built.request), {
        source: "commands",
        cmd: "update_product",
      });
    },
    onSuccess: async () => {
      setSaveError(null);
      // UI-USW-D1: 保存成功後の画面遷移を離脱ガードで遮らないよう、先に基準値を同期する。
      flushSync(() => {
        setSavedValues({ ...values });
      });
      // UI-01b-D14: 保存成功 toast は navigate より前に発火する
      toast.success(`商品「${values.name.trim()}」を保存しました`, {
        id: "product-save-success",
        duration: 5000,
      });
      await invalidateByContract(
        queryClient,
        invalidationContract.productUpdate(productCode ?? ""),
      );
      onNavigateToList(safeReturnTo);
    },
    onError: (error) => {
      if (error instanceof Error && error.message === "validation") return;
      // 型で分岐し message を解析しない。未知の code は通常の error として出す（40）
      if (
        isInvokeError(error) &&
        error.cmdError.kind === "stocktake_guard" &&
        error.cmdError.stocktake_recovery?.code === "recount_required"
      ) {
        setRecountRequired(true);
        return;
      }
      setSaveError(describeError(error));
    },
  });

  const toggleMutation = useMutation({
    mutationFn: async () => {
      if (productCode === undefined) throw new Error("商品が見つかりません");
      return unwrapResult(commands.toggleDiscontinue(productCode), {
        source: "commands",
        cmd: "toggle_discontinue",
      });
    },
    onSuccess: async () => {
      await productQuery.refetch();
      await invalidateByContract(
        queryClient,
        invalidationContract.productUpdate(productCode ?? ""),
      );
    },
    onError: (error) => {
      setSaveError(describeError(error));
    },
  });

  const title = mode === "create" ? "商品登録" : "商品修正";
  const supplierWarning = supplierMessage(suppliersQuery.isError, restored.supplierPending);
  const saveDisabled = departmentsQuery.isError || departmentsQuery.isLoading;
  const isDirty = (Object.keys(values) as (keyof ProductFormValues)[]).some(
    (field) => values[field] !== savedValues[field],
  );
  const { panel, action, unsavedChanges } = useBatchEntry(
    mode === "create" && reregister === undefined,
    isDirty,
    createMutation.isPending,
    () => {
      onNavigateToList(safeReturnTo);
    },
  );
  if (panel) return panel;

  if ((mode === "edit" && productQuery.isLoading) || restored.isLoading) {
    return (
      <PageShell>
        <Skeleton className="h-8 w-48" />
        <Skeleton className="h-32 w-full" />
      </PageShell>
    );
  }

  if (restored.isUnreadable) {
    return (
      <PageShell>
        <PageHeader title={title} />
        <Alert variant="destructive">
          <AlertTitle>復元の前の内容を読めませんでした</AlertTitle>
          <AlertDescription>
            {restored.error !== null
              ? describeError(restored.error)
              : "保存されている「復元の後に直す品」の一覧の形が読めません。開発の担当へ連絡してください。"}
          </AlertDescription>
        </Alert>
        <div className="flex flex-wrap gap-2">
          <Button type="button" variant="outline" onClick={() => void restored.refetch()}>
            もう一度読む
          </Button>
          <Button type="button" variant="outline" onClick={onNavigateToMissingList}>
            復元の後に直す品の一覧へ戻る
          </Button>
        </div>
      </PageShell>
    );
  }

  if (mode === "edit" && productQuery.isError) {
    return (
      <PageShell>
        <PageHeader title={title} />
        <Alert variant="destructive">
          <AlertTitle>商品が見つかりません</AlertTitle>
          <AlertDescription>商品一覧へ戻って、もう一度選択してください。</AlertDescription>
        </Alert>
        <Button
          type="button"
          variant="outline"
          onClick={() => {
            onNavigateToList(safeReturnTo);
          }}
        >
          一覧へ戻る
        </Button>
      </PageShell>
    );
  }

  return (
    <PageShell>
      <UnsavedChangesDialog warning={unsavedChanges} />
      <JanCandidatesDialog
        candidates={janCandidates?.candidates ?? null}
        isPending={createMutation.isPending}
        onOpenProduct={(code) => {
          // 入力は登録しないと dialog が断っているので、離脱の確認を重ねない（UI-USW-D1 の基準値を先に合わせる）
          flushSync(() => {
            setSavedValues({ ...values });
          });
          setJanCandidates(null);
          onNavigateToProduct?.(code, safeReturnTo);
        }}
        onConfirm={() => {
          if (janCandidates === null) return;
          // 同じ入力の値と同じ鍵で、表示した候補の商品コードを添えて送り直す（30 §4.2 手順 3）
          createMutation.mutate({
            ...janCandidates.request,
            confirmed_candidate_keys: janCandidates.candidates.map(
              (candidate) => candidate.product_code,
            ),
          });
        }}
        onCancel={() => {
          setJanCandidates(null);
        }}
      />
      <PageHeader title={title} actions={action} />
      {mode === "create" && reregister !== undefined ? (
        <Alert>
          <AlertTitle>
            {restoreMissingLabel({ product_code: reregister.productCode, previous })}{" "}
            を、前と同じ番号で登録し直します
          </AlertTitle>
          <AlertDescription className="space-y-3">
            <p>
              商品キー <span className="font-mono">{reregister.productCode}</span> ／ 店内コード{" "}
              <span className="font-mono">{reregister.instoreCode}</span>
              （変えられません）
            </p>
            <p>
              {previous !== null
                ? "復元の前の内容を入れてあります。違うところは直してから保存してください。"
                : "この品は、復元の前の内容が残っていません。商品名などを入れてください。"}
            </p>
            <fieldset className="space-y-2" disabled={createMutation.isPending}>
              <legend className="font-medium">
                レジへの登録（どちらかを選んでください。選ぶまで保存できません）
              </legend>
              {REREGISTER_CHOICES.map((choice) => (
                <label key={choice.label} className="flex items-start gap-2">
                  <input
                    type="radio"
                    name="reregister-plu-target"
                    className="mt-1"
                    checked={pluTargetTouched && values.pluTarget === choice.pluTarget}
                    onChange={() => {
                      setPluTargetTouched(true);
                      setValues((prev) => ({ ...prev, pluTarget: choice.pluTarget }));
                    }}
                  />
                  <span>
                    {choice.label}
                    <span className="block text-sm text-muted-foreground">{choice.help}</span>
                  </span>
                </label>
              ))}
            </fieldset>
          </AlertDescription>
        </Alert>
      ) : null}
      {departmentsQuery.isError ? (
        <Alert variant="destructive">
          <AlertTitle>部門候補を取得できませんでした</AlertTitle>
          <AlertDescription>部門は必須項目のため、この状態では保存できません。</AlertDescription>
        </Alert>
      ) : null}
      <ProductForm
        mode={mode}
        values={values}
        departments={departments}
        suppliers={suppliers}
        errors={formErrors}
        saveError={saveError}
        supplierWarning={supplierWarning}
        productCodeLabel={
          reregister === undefined ? currentProduct?.product_code : reregister.productCode
        }
        productName={currentProduct?.name}
        isDiscontinued={currentProduct?.is_discontinued ?? false}
        stockRecheck={currentProduct?.stock_recheck ?? false}
        departmentNotice={
          restored.missingDepartmentName !== null &&
          values.departmentId === null &&
          !departmentsQuery.isError
            ? `復元の前の部門「${restored.missingDepartmentName}」は、いまの部門にありません。部門を選び直してください。`
            : undefined
        }
        supplierUnselected={restored.supplierPending}
        supplierNotice={
          restored.supplierPending && !suppliersQuery.isError
            ? `復元の前の取引先「${previous?.supplier_name ?? ""}」は、いまの取引先にありません。取引先を選び直してください。同じ名前は「新しい取引先を追加」で足せます。`
            : undefined
        }
        onSupplierChosen={restored.markSupplierChosen}
        initialStockNotice={previous !== null ? <RestoredStockNotice previous={previous} /> : null}
        stockSyncNotice={
          recountRequired && productCode !== undefined ? (
            <Alert
              ref={recountNoticeRef}
              variant="warning"
              aria-label={RECOUNT_REQUIRED_TITLE}
              tabIndex={-1}
            >
              <AlertTriangle aria-hidden="true" />
              <AlertTitle>{RECOUNT_REQUIRED_TITLE}</AlertTitle>
              <AlertDescription className="space-y-3">
                <p>{RECOUNT_REQUIRED_TEXT}</p>
                <Button
                  type="button"
                  variant="outline"
                  onClick={() => {
                    // route の遷移なので離脱の確認（UI-USW-D1）を通る。baseline を揃えない
                    onNavigateToStocktake?.({
                      product: productCode,
                      returnTo: `/products/${productCode}/edit`,
                    });
                  }}
                >
                  <ClipboardCheck aria-hidden="true" />
                  今の数を入れる
                </Button>
              </AlertDescription>
            </Alert>
          ) : undefined
        }
        isSaving={createMutation.isPending || updateMutation.isPending}
        isTogglePending={toggleMutation.isPending}
        saveDisabled={saveDisabled}
        posSyncTouched={posSyncTouched}
        pluTargetTouched={pluTargetTouched}
        showPluTargetEnableNote={currentProduct?.plu_target === false && values.pluTarget}
        onValuesChange={setValues}
        onPosSyncTouchedChange={setPosSyncTouched}
        onPluTargetTouchedChange={setPluTargetTouched}
        onSubmit={() => {
          setSaveError(null);
          setRecountRequired(false);
          if (mode === "create") {
            submitCreate();
          } else {
            updateMutation.mutate();
          }
        }}
        onCancel={() => {
          onNavigateToList(safeReturnTo);
        }}
        onToggleDiscontinue={() => {
          toggleMutation.mutate();
        }}
      />
    </PageShell>
  );
}
