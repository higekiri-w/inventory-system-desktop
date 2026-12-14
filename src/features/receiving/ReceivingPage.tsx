// src/features/receiving/ReceivingPage.tsx
//
// UI-02 入庫記録 page。設計: docs/function-design/61-ui-receiving.md

import { useLayoutEffect, useEffect, useMemo, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { Link, useRouterState } from "@tanstack/react-router";
import { hashKey, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowLeft, ChevronDown, Eye, PackagePlus, RotateCcw, Search, Trash2 } from "lucide-react";
import { toast } from "sonner";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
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
import { Skeleton } from "@/components/ui/skeleton";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { EmptyState } from "@/components/patterns/EmptyState";
import { PageHeader } from "@/components/patterns/PageHeader";
import { ProductAddSuggest } from "@/components/patterns/ProductAddSuggest";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import {
  ReceivingLeaveDialog,
  UnsavedChangesDialog,
} from "@/components/patterns/UnsavedChangesDialog";
import { useProductAddSuggest } from "@/components/patterns/useProductAddSuggest";
import { PageShell } from "@/components/patterns/PageShell";
import { formatStockUnitLabel } from "@/features/stock-inquiry/lib/format-stock-display";
import { quantityInputAttributes } from "@/lib/unit-quantity";
import { useUnsavedChangesWarning } from "@/hooks/useUnsavedChangesWarning";
import {
  commands,
  type ProductWithRelations,
  type ReceivingCreateResult,
  type DraftInput,
  type Wholesaler,
} from "@/lib/bindings";
import { formatDateTime } from "@/lib/date-time";
import { describeError } from "@/lib/describe-error";
import { refreshAfterBatch } from "@/lib/invalidation-contract";
import { unwrapResult } from "@/lib/invoke";
import { scrollPageToTop } from "@/lib/page-scroll";
import { queryKeys } from "@/lib/query-keys";
import {
  SupplierPickerDialog,
  supplierCurrentLabel,
} from "@/features/suppliers/components/SupplierPickerDialog";
import { useWholesalers } from "@/features/suppliers/hooks/useWholesalers";
import {
  addProductToRows,
  nextQuantity,
  productToReceivingRow,
  removeReceivingRow,
  updateReceivingRow,
} from "./lib/receiving-row-utils";
import {
  buildReceivingRequest,
  createReceivingIdempotencyKey,
  getLocalDateString,
} from "./lib/receiving-request";
import type { ProductCandidate, ReceivingFormErrors, ReceivingFormValues } from "./types";
import { AssignmentResult, BatchEntry, GroupReview } from "../products/components/BatchEntry";
import { useProductFormOptions } from "../products/hooks/useProductFormOptions";
import {
  newEntry,
  buildProducts,
  describeBatchError,
  checkGroups,
  type EntryRow,
  type GroupCheck,
} from "../products/lib/batch-entry";
import { normalizeJanCodeCandidate } from "../products/lib/jan-code";
import type { ProductBatchResult, DraftCommit, ReceivingDraft } from "@/lib/bindings";
import { useReceiptDraft, draftInput, toForm, toEntries } from "./useReceiptDraft";
import {
  DraftDetails,
  DraftList,
  readCurrentDraft,
  setDraftDeleted,
  type DraftVersion,
} from "./DraftList";
import { NumberReview } from "./NumberReview";
import { CostDiffDialog } from "./CostDiffDialog";

const PRODUCT_SEARCH_QUERY = {
  department_id: null,
  is_discontinued: false,
  sort_key: "ProductCode" as const,
  sort_order: "Asc" as const,
  page: 1,
  per_page: 10,
};

function createEmptyForm(): ReceivingFormValues {
  return {
    supplierId: null,
    receivingDate: getLocalDateString(),
    slipDate: null,
    wholesalerId: null,
    note: "",
    rows: [],
  };
}

function formatSupplierName(name: string | null): string {
  return name ?? "取引先未指定";
}

function rowErrorSignature(row: ReceivingFormValues["rows"][number]): string {
  return JSON.stringify({
    productCode: row.productCode,
    quantity: row.quantity,
    costPrice: row.costPrice,
  });
}

function clearStaleRowErrors(
  errors: ReceivingFormErrors,
  prevValues: ReceivingFormValues,
  nextValues: ReceivingFormValues,
): ReceivingFormErrors {
  const nextErrors = { ...errors };
  if (errors.rows !== undefined) {
    const prevSignatures = new Map(
      prevValues.rows.map((row) => [row.productCode, rowErrorSignature(row)]),
    );
    const nextSignatures = new Map(
      nextValues.rows.map((row) => [row.productCode, rowErrorSignature(row)]),
    );
    const retainedRows = Object.fromEntries(
      Object.entries(errors.rows).filter(([productCode]) => {
        const prevSignature = prevSignatures.get(productCode);
        return prevSignature !== undefined && nextSignatures.get(productCode) === prevSignature;
      }),
    );
    if (Object.keys(retainedRows).length > 0) nextErrors.rows = retainedRows;
    else delete nextErrors.rows;
  }
  if (nextValues.rows.length > 0) delete nextErrors.items;
  if (
    prevValues.slipDate !== nextValues.slipDate ||
    prevValues.receivingDate !== nextValues.receivingDate
  ) {
    delete nextErrors.slipDate;
  }
  return nextErrors;
}

/** 伝票の日付と問屋の欄（61 UI-02-D20、D-178）。伝票の日付は直すまで届いた日に追う（`slipDate` は null） */
function SlipDateAndWholesalerFields({
  slipDate,
  wholesalerId,
  wholesalers,
  error,
  disabled,
  onChange,
}: {
  /** 欄に出す値（直していなければ届いた日） */
  slipDate: string;
  wholesalerId: number | null;
  wholesalers: Wholesaler[];
  error: string | undefined;
  disabled: boolean;
  onChange: (update: Partial<Pick<ReceivingFormValues, "slipDate" | "wholesalerId">>) => void;
}) {
  return (
    <div className="grid gap-4 lg:grid-cols-[minmax(0,1fr)_minmax(14rem,18rem)]">
      <div className="space-y-2">
        <Label htmlFor="receiving-slip-date">伝票の日付</Label>
        <Input
          id="receiving-slip-date"
          type="date"
          value={slipDate}
          disabled={disabled}
          aria-invalid={error !== undefined}
          aria-describedby="receiving-slip-date-description"
          onChange={(event) => {
            // 空にすると、届いた日に追う既定に戻る
            onChange({ slipDate: event.target.value === "" ? null : event.target.value });
          }}
        />
        <p id="receiving-slip-date-description" className="text-sm text-muted-foreground">
          納品書の日付です。届いた日と違うときだけ直してください。
        </p>
        {error !== undefined ? (
          <p className="text-sm text-destructive" role="alert">
            {error}
          </p>
        ) : null}
      </div>
      <div className="space-y-2">
        <Label htmlFor="receiving-wholesaler">問屋</Label>
        <Select
          value={wholesalerId?.toString() ?? "none"}
          disabled={disabled}
          onValueChange={(value) => {
            onChange({ wholesalerId: value === "none" ? null : Number(value) });
          }}
        >
          <SelectTrigger
            id="receiving-wholesaler"
            className="w-full"
            aria-describedby="receiving-wholesaler-description"
          >
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="none">選ばない</SelectItem>
            {wholesalers.map((wholesaler) => (
              <SelectItem key={wholesaler.id} value={wholesaler.id.toString()}>
                {wholesaler.name}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <p id="receiving-wholesaler-description" className="text-sm text-muted-foreground">
          納品書の問屋を選びます。年末の棚卸しで、翌年の請求になる仕入れを分けるのに使います。
        </p>
      </div>
    </div>
  );
}

// Rust は番号ごとに確認した商品と行を集合として比較する。
function commitIdentity(req: DraftCommit) {
  const confirmations = req.confirmations
    .map(({ jan_code, existing, rows }) => ({
      jan_code,
      existing: [...existing].sort(),
      rows: [...rows].sort(),
    }))
    .sort((a, b) => a.jan_code.localeCompare(b.jan_code));
  return hashKey([{ ...req, confirmations }]);
}
function matchesAttempt(d: ReceivingDraft, req: DraftCommit, input: DraftInput) {
  if (d.draft_id !== req.draft_id || hashKey([d.input]) !== hashKey([input])) return false;
  if (d.state === "editing")
    return (
      !d.pending && !d.result && (d.revision === req.revision || d.revision === req.revision + 2)
    );
  const stored = d.state === "pending" ? d.pending : d.committed_request;
  const expected = d.state === "pending" ? 1 : 2;
  return (
    !!stored &&
    d.revision === req.revision + expected &&
    (d.state === "pending" || (d.state === "committed" && !!d.result)) &&
    commitIdentity(stored) === commitIdentity(req)
  );
}

function hasReceiptInput(
  entries: EntryRow[],
  values: ReceivingFormValues,
  initialValues: ReceivingFormValues,
) {
  const hasEntries = entries.some(
    (r) =>
      !r.new_product.editing ||
      r.product_name.trim() ||
      r.new_product.jan_code.trim() ||
      r.new_product.no_jan ||
      r.new_product.selling_price.trim() ||
      r.new_product.normal_cost.trim() ||
      r.quantity.trim() ||
      r.cost_price.trim() ||
      r.new_product.maker_code.trim() ||
      r.new_product.department_id !== null ||
      r.new_product.supplier_id !== null ||
      r.stock_unit !== "pcs" ||
      r.new_product.tax_rate !== "10" ||
      !r.new_product.pos_stock_sync ||
      r.new_product.plu_target,
  );
  return (
    values.rows.length > 0 ||
    hasEntries ||
    values.supplierId !== initialValues.supplierId ||
    (values.receivingDate !== "" && values.receivingDate !== initialValues.receivingDate) ||
    !!values.slipDate ||
    values.wholesalerId !== null ||
    values.note.trim() !== ""
  );
}

// 同じ伝票の読取りは順に処理する。世代が変わったら古い列は終わらせ、次の入力を待たせない。
function useScanQueue() {
  const pending = useRef<{ text: string } | null>(null);
  const queue = useRef({ tail: Promise.resolve(), count: 0 });
  function cancel() {
    const text = pending.current?.text;
    pending.current = null;
    queue.current = { tail: Promise.resolve(), count: 0 };
    return text;
  }
  function enqueue(
    text: string,
    run: (current: () => boolean, stale: () => boolean) => Promise<void>,
  ) {
    const generation = queue.current;
    const scan = { text };
    pending.current = scan;
    const stale = () => generation !== queue.current;
    // 後続入力があっても加算は行う。候補や検索欄を更新するのは最後の読取りだけ。
    const current = () => pending.current === scan;
    generation.count++;
    generation.tail = generation.tail
      .then(async () => {
        if (!stale()) await run(current, stale);
      })
      .finally(() => {
        generation.count--;
      });
    return generation.tail;
  }
  return { pending, cancel, enqueue, busy: () => queue.current.count > 0 };
}

function notifySkipped(keyword: string, reason: string) {
  toast.error(`「${keyword}」は追加されていません。${reason}。もう一度読み取ってください。`);
}

function useReceivingEditor() {
  const queryClient = useQueryClient();
  const returnTo = useRouterState({ select: (state) => state.location.href });
  const searchInputRef = useRef<HTMLInputElement>(null);
  const isFormLockedRef = useRef(false);
  const scans = useScanQueue();
  const submitting = useRef(false);
  const [fromHistory, setFromHistory] = useState(false);
  const [initialValues, setInitialValues] = useState<ReceivingFormValues>(createEmptyForm);
  const [values, setValues] = useState<ReceivingFormValues>(initialValues);
  const [errors, setErrors] = useState<ReceivingFormErrors>({});
  const [saveError, setSaveError] = useState<string | null>(null);
  const [searchText, setSearchText] = useState("");
  const [searchMessage, setSearchMessage] = useState<string | null>(null);
  const [candidates, setCandidates] = useState<ProductCandidate[]>([]);
  const [idempotencyKey, setIdempotencyKey] = useState(createReceivingIdempotencyKey);
  const [entries, setEntries] = useState<EntryRow[]>([]);
  const [checking, setChecking] = useState(false);
  const [review, setReview] = useState<GroupCheck[] | null>(null);
  const [reviewRowIds, setReviewRowIds] = useState<string[] | null>([]);
  const needsNumberReview = reviewRowIds === null || reviewRowIds.length > 0;
  const [pending, setPending] = useState<DraftCommit | null>(null);
  const [attempt, setAttempt] = useState<DraftCommit | null>(null);
  const unknown = attempt !== null;
  const [conflict, setConflict] = useState(false);
  const [assignments, setAssignments] = useState<ProductBatchResult | null>(null);
  const [draftMatches, setDraftMatches] = useState<EntryRow[]>([]);
  const [last, setLast] = useState<{
    product: ProductWithRelations;
    before: ReceivingFormValues["rows"][number] | undefined;
    after: string;
  } | null>(null);
  const [updatingDraft, setUpdatingDraft] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [undo, setUndo] = useState<DraftVersion | null>(null);
  const [resumed, setResumed] = useState(false);
  const [result, setResult] = useState<ReceivingCreateResult | null>(null);
  const [supplierPickerOpen, setSupplierPickerOpen] = useState(false);
  const [isCostDiffDialogOpen, setIsCostDiffDialogOpen] = useState(false);

  const supplierQuery = useQuery({
    queryKey: queryKeys.productForm.suppliers(),
    queryFn: () =>
      unwrapResult(commands.listSuppliers(), {
        source: "commands",
        cmd: "list_suppliers",
      }),
    staleTime: 5 * 60_000,
    gcTime: 5 * 60_000,
    retry: 0,
  });

  const wholesalersQuery = useWholesalers();

  const recentQuery = useQuery({
    queryKey: queryKeys.receivings.recent(),
    queryFn: () =>
      unwrapResult(commands.listReceivings(1, 10, null, null), {
        source: "commands",
        cmd: "list_receivings",
      }),
    staleTime: 30_000,
    gcTime: 5 * 60_000,
    retry: 0,
  });

  const supplierOptions = useMemo(
    () => [...(supplierQuery.data ?? [])].sort((a, b) => a.id - b.id),
    [supplierQuery.data],
  );

  const changed = hasReceiptInput(entries, values, initialValues);
  const [committing, setCommitting] = useState(false);
  const input = draftInput(values, entries);
  const draft = useReceiptDraft(input, changed);
  const hasConflict = conflict || draft.failure?.conflict === true;
  const unsaved = draft.dirty || draft.empty;
  const { departments } = useProductFormOptions();
  function cancelPendingSearch(keepLast = false) {
    const pendingText = scans.cancel();
    if (pendingText) setSearchText(pendingText);
    productSuggest.invalidateAndClose();
    if (!keepLast) setLast(null);
  }
  function invalidateSearch() {
    cancelPendingSearch();
    setCandidates([]);
    setDraftMatches([]);
    setSearchMessage(null);
  }
  function applyDraft(d: ReceivingDraft, retainKey: boolean) {
    invalidateSearch();
    if (d.draft_id !== draft.id || d.state !== "editing") setSearchText("");
    draft.reset(d);
    // 再開日の違いだけで空の伝票を保存可能にしない。
    setInitialValues({ ...createEmptyForm(), receivingDate: d.input.receiving_date });
    setValues(toForm(d.input));
    setEntries(toEntries(d.input));
    setReview(null);
    setReviewRowIds(d.state === "editing" ? d.review_row_ids : []);
    setPending(d.pending);
    setAttempt(null);
    setConflict(false);
    setResult(d.result?.receipt ?? null);
    setAssignments(d.result?.products ?? null);
    if (!retainKey) setIdempotencyKey(createReceivingIdempotencyKey());
    setErrors({});
    setSaveError(null);
    setConfirmDelete(false);
  }
  function openDraft(d: ReceivingDraft, retainKey = false, history = false) {
    setFromHistory(history && !!d.result);
    setResumed(d.state === "editing");
    setUndo(null);
    applyDraft(d, retainKey);
    if (d.result) void refreshReceipt(d.result.products, history);
  }
  async function readDraft(id: string) {
    const d = await unwrapResult(commands.getReceivingDraft(id), {
      source: "commands",
      cmd: "get_receiving_draft",
    });
    if (d.draft_id !== id) throw new Error("別の下書きです。一覧で確認してください");

    return d;
  }
  async function reconcile(req: DraftCommit | null) {
    const d = await readDraft(draft.id);
    const revision = req?.revision ?? draft.revision;
    if (d.revision < revision || d.revision < draft.revision)
      throw new Error("下書きの版が古いため、最新の内容を確認してください。");
    if (d.state === "deleted" || (req && !matchesAttempt(d, req, input))) {
      setConflict(true);
      throw new Error("送信した入庫と保存済みの内容が一致しません。");
    }
    return d;
  }
  async function reloadDraft(revert = false) {
    const reviewOnly = !revert && reviewRowIds === null && !draft.empty;
    setUpdatingDraft(true);
    isFormLockedRef.current = true;
    invalidateSearch();
    try {
      if (reviewOnly) {
        const d = await readDraft(draft.id);
        if (d.revision !== draft.revision || d.state !== "editing")
          throw new Error("下書きの版が違います。一覧で最新の内容を確認してください。");
        setReviewRowIds(d.review_row_ids);
      } else {
        const d = await reconcile(attempt);
        if (revert && (d.revision !== draft.revision || d.state !== "editing")) {
          setConflict(true);
          return;
        }
        openDraft(d, !revert && d.revision === draft.revision);
        if (revert) setSearchText("");
      }
    } catch (e) {
      if (reviewOnly) toast.error(describeError(e));
      else setSaveError(describeError(e));
    } finally {
      setUpdatingDraft(false);
    }
  }
  async function refreshReceipt(products: ProductBatchResult, history = false) {
    try {
      await refreshAfterBatch(
        queryClient,
        products.rows.length ? "receivingWithProducts" : "receiving",
      );
    } catch {
      toast.error(
        history
          ? "確定時点の履歴です。一覧を開き直してください。"
          : "入庫済みです。一覧を開き直してください。",
      );
    }
  }
  const createMutation = useMutation({
    mutationFn: async () => {
      const built = buildReceivingRequest(values, idempotencyKey, entries.length > 0);
      setErrors(built.errors);
      if (!pending && !built.request) throw new Error("validation");
      const req = pending ?? {
        ...(await draft.flush()),
        idempotency_key: idempotencyKey,
        confirmations: review?.map((g) => g.confirmation) ?? [],
      };
      try {
        return await unwrapResult(commands.commitReceivingDraft(req), {
          source: "commands",
          cmd: "commit_receiving_draft",
        });
      } catch (error) {
        try {
          const current = await reconcile(req);
          applyDraft(current, current.revision === req.revision);
          if (current.result)
            return {
              ...current.result,
              receipt: {
                ...current.result.receipt,
                created: false,
                idempotent_replay: true,
                cost_diffs: [],
              },
            };
          if (current.pending) return null;
        } catch {
          setAttempt(req);
          throw new Error("入庫の確定結果を照合してください");
        }
        throw error;
      }
    },
    onSuccess: async (outcome) => {
      if (!outcome) return;
      const { receipt: data, products } = outcome;
      scrollPageToTop();
      setResult(data);
      setAssignments(products);
      setReview(null);
      setPending(null);
      setAttempt(null);
      setConflict(false);
      setIsCostDiffDialogOpen(
        data.created && !data.idempotent_replay && data.cost_diffs.length > 0,
      );
      setSaveError(null);
      toast.success("入庫記録を保存しました", { id: "receiving-save-success" });
      await refreshReceipt(products);
    },
    onError: (error) => {
      if (error instanceof Error && error.message === "validation") {
        setReview(null);
        return;
      }
      scrollPageToTop();
      setSaveError(describeBatchError(error));
      setReview(null);
    },
    onSettled: () => {
      submitting.current = false;
      setCommitting(false);
    },
  });
  const isSaving = committing || createMutation.isPending || checking || updatingDraft;
  const isFormLocked =
    hasConflict || isSaving || draft.writing || !!result || !!pending || unknown || !!review;
  // 操作開始時は即座に検索を止め、以降は描画した操作可否に揃える（UI-02-D19）。
  useLayoutEffect(() => {
    isFormLockedRef.current = isFormLocked;
  });
  const productSuggest = useProductAddSuggest({
    value: searchText,
    isLocked: () => isFormLockedRef.current,
    onSelect: selectProduct,
  });
  useLayoutEffect(() => {
    // Enter なら再試行、次の読取りなら検索語を置換する。
    if (searchMessage && searchText && searchInputRef.current === document.activeElement)
      searchInputRef.current?.select();
  }, [searchMessage, searchText]);
  const canSubmit =
    (values.rows.length > 0 || entries.length > 0) &&
    values.receivingDate.trim() !== "" &&
    !isFormLocked &&
    !draft.failure?.unknown &&
    !needsNumberReview &&
    !entries.some((r) => r.new_product.editing);
  async function saveDraft() {
    if (scans.busy()) {
      const message = "商品の読み取りが終わってから、もう一度保存してください。";
      setSearchMessage(message);
      toast.error(message);
      throw new Error(message);
    }
    if (isFormLockedRef.current && (!review || isSaving || draft.writing))
      throw new Error("処理中です");
    setReview(null);
    isFormLockedRef.current = true;
    cancelPendingSearch(true);
    setSaveError(null);
    setConfirmDelete(false);
    await draft.flush();
  }
  const unsavedChanges = useUnsavedChangesWarning(
    !result && (committing || checking || draft.writing || unsaved || updatingDraft || hasConflict),
    committing
      ? "receipt-committing"
      : draft.writing || checking || updatingDraft
        ? "draft-saving"
        : draft.failure?.unknown
          ? "draft-unknown"
          : draft.revision > 0 && !hasConflict
            ? "draft-dirty"
            : "dirty",
    { save: draft.empty || hasConflict ? null : saveDraft },
  );
  async function submit() {
    if (needsNumberReview || submitting.current || isSaving || hasConflict) return;
    if (isFormLockedRef.current && !review && !pending) return;
    // 確認・再試行ボタンはフォームのロック中でも使う。次の描画より先に重複を止める。
    submitting.current = true;
    isFormLockedRef.current = true;
    cancelPendingSearch();
    setSaveError(null);
    if (!pending && entries.length) {
      setChecking(true);
      try {
        buildProducts(entries, departments, supplierQuery, true);
        const groups = review ? [] : await checkGroups(entries);
        if (groups.length) {
          submitting.current = false;
          setReview(groups);
          return;
        }
      } catch (e) {
        submitting.current = false;
        setSaveError(describeError(e));
        setReview(null);
        return;
      } finally {
        setChecking(false);
      }
    }
    setCommitting(true);
    createMutation.mutate();
  }
  async function deleteDraft() {
    if (unsaved || !draft.revision || draft.failure?.unknown || isFormLockedRef.current) return;
    setUpdatingDraft(true);
    invalidateSearch();
    isFormLockedRef.current = true;
    try {
      const deleted = await setDraftDeleted(draft.id, draft.revision, true);
      resetForm(deleted);
    } catch (e) {
      setSaveError(describeError(e));
    } finally {
      setUpdatingDraft(false);
    }
  }

  useEffect(() => {
    if (recentQuery.isError) {
      toast.error("直近入庫の取得に失敗しました", { id: "receiving-recent-error" });
    } else if (recentQuery.isSuccess) {
      toast.dismiss("receiving-recent-error");
    }
  }, [recentQuery.isError, recentQuery.isSuccess]);

  function updateValues(updater: (prev: ReceivingFormValues) => ReceivingFormValues) {
    const next = updater(values);
    setValues(next);
    setErrors((current) => clearStaleRowErrors(current, values, next));
    if (
      last &&
      next.rows.find((row) => row.productCode === last.product.product_code) !==
        values.rows.find((row) => row.productCode === last.product.product_code)
    )
      setLast(null);
    if (saveError) setIdempotencyKey(createReceivingIdempotencyKey());
    setResult(null);
    setIsCostDiffDialogOpen(false);
  }

  function releaseReview(rowId: string) {
    setReviewRowIds((ids) => ids?.filter((id) => id !== rowId) ?? null);
  }
  function confirmNumber(rowId: string) {
    invalidateSearch();
    updateValues((prev) => ({
      ...prev,
      rows: prev.rows.map((row) => (row.rowId === rowId ? { ...row, autoNumbers: [] } : row)),
    }));
    releaseReview(rowId);
    setSaveError(null);
  }
  function addProduct(product: ProductWithRelations, current: boolean, autoNumber?: string) {
    if (isFormLockedRef.current) return;
    const rows = addProductToRows(values.rows, product, autoNumber);
    if (current) {
      scans.pending.current = null;
      window.setTimeout(() => searchInputRef.current?.focus(), 0);
    }
    if (rows === values.rows) {
      const message = `${product.name}（${product.product_code}）の数量を増やせません。明細の数量を直してください。`;
      if (current) setSearchMessage(message);
      else toast.error(message);
      return;
    }
    // 次の照会の応答を処理する前に、加算後の明細と訂正対象を反映する。
    flushSync(() => {
      updateValues((prev) => ({ ...prev, rows }));
      if (current && autoNumber && product.jan_code === autoNumber) {
        const before = values.rows.find((r) => r.productCode === product.product_code);
        const updated = rows.find((r) => r.productCode === product.product_code);
        if (updated) setLast({ product, before, after: updated.quantity });
      }
    });
  }

  function startNew(jan = "", source?: ProductWithRelations) {
    invalidateSearch();
    setSearchText("");
    const next = newEntry(entries[entries.length - 1], jan, source);
    setEntries((prev) => [...prev, next]);
    requestAnimationFrame(() => document.getElementById("entry-name-" + next.row_id)?.focus());
  }
  function selectRegistered(product: ProductWithRelations, id: string) {
    const line = entries.find((e) => e.row_id === id);
    if (!line) return;
    setReview(null);
    if (values.rows.some((row) => row.productCode === product.product_code)) {
      setSaveError(
        "この商品はすでに明細にあります。受取数と実原価を確認し、重複する新商品を外してください。",
      );
      return;
    }
    if (product.stock_unit !== line.stock_unit) {
      setSaveError("登録済みの商品と単位が違います。新商品の単位と数量を見直してください。");
      return;
    }
    updateValues((prev) => ({
      ...prev,
      rows: [
        ...prev.rows,
        {
          ...productToReceivingRow(product),
          quantity: line.quantity,
          costPrice: line.cost_price,
        },
      ],
    }));
    setEntries(entries.filter((e) => e.row_id !== id));
    setSaveError(null);
    searchInputRef.current?.focus();
  }
  function correctColor() {
    if (!last || isFormLockedRef.current) return;
    const code = last.product.product_code;
    const row = values.rows.find((item) => item.productCode === code);
    if (row?.quantity !== last.after) return;
    const before = last.before;
    setValues((prev) => ({
      ...prev,
      rows: before
        ? prev.rows.map((r) => (r.productCode === code ? before : r))
        : removeReceivingRow(prev.rows, code),
    }));
    startNew(last.product.jan_code ?? "", last.product);
  }
  function applyNumberMatches(keyword: string, matches: ProductWithRelations[], current: boolean) {
    const active = matches.filter((p) => !p.is_discontinued);
    const pendingRows = entries.filter(
      (r) => normalizeJanCodeCandidate(r.new_product.jan_code) === keyword,
    );
    if (active.length === 1 && !pendingRows.length) {
      addProduct(active[0], current, keyword);
      return true;
    }
    if (!current) {
      notifySkipped(
        keyword,
        active.length || pendingRows.length
          ? "候補を選ぶ必要があります"
          : matches.length
            ? "廃番です"
            : "商品が見つかりません",
      );
      return true;
    }
    if (active.length || pendingRows.length) {
      setCandidates(active);
      setDraftMatches(pendingRows);
      setSearchMessage("候補から入庫する商品を選んでください");
      return true;
    }
    if (matches.length) {
      setSearchMessage(
        "廃番のため入庫に追加できません。" + matches.map((p) => p.name).join(" ／ "),
      );
      return true;
    }

    return false;
  }
  const latestScan = useRef({ applyNumberMatches, addProduct });
  useLayoutEffect(() => {
    latestScan.current = { applyNumberMatches, addProduct };
  });
  function changeSearchText(text: string) {
    scans.pending.current = null;
    setSearchText(text);
    setSearchMessage(null);
    setCandidates([]);
    setDraftMatches([]);
  }
  function selectProduct(product: ProductWithRelations) {
    void handleProductSearch(undefined, product);
  }
  function handleProductSearch(keywordOverride?: string, selected?: ProductWithRelations) {
    const text = keywordOverride ?? searchText;
    const keyword = normalizeJanCodeCandidate(text);
    if ((!keyword && !selected) || isFormLockedRef.current) return;
    changeSearchText("");
    setLast(null);
    return scans.enqueue(text, async (current, expired) => {
      const stale = () => expired() || isFormLockedRef.current;
      if (stale()) return;
      if (selected) latestScan.current.addProduct(selected, current());
      else await search(keyword, current, stale);
      if (current()) {
        scans.pending.current = null;
        setSearchText(text);
      }
    });
  }
  async function search(keyword: string, current: () => boolean, stale: () => boolean) {
    try {
      const number = /^[0-9]+$/.test(keyword);
      if (number) {
        const matches = await unwrapResult(commands.lookupProductNumber(keyword), {
          source: "commands",
          cmd: "lookup_product_number",
        });
        if (stale()) return;
        if (latestScan.current.applyNumberMatches(keyword, matches, current())) return;
      }
      const products = await unwrapResult(
        commands.searchProducts({ ...PRODUCT_SEARCH_QUERY, keyword }),
        { source: "commands", cmd: "search_products" },
      );
      if (stale()) return;
      if (!number && products.items.length === 1) {
        const item = products.items[0];
        const term = keyword.toLowerCase();
        const partialCode = [item.product_code, item.maker_code].some((code) =>
          code?.toLowerCase().includes(term),
        );
        if (
          item.product_code === keyword ||
          (!partialCode && item.name.toLowerCase().includes(term))
        ) {
          latestScan.current.addProduct(item, current());
          return;
        }
      }
      if (!current()) {
        notifySkipped(
          keyword,
          products.items.length ? "候補を選ぶ必要があります" : "商品が見つかりません",
        );
        return;
      }
      if (!products.items.length) {
        setSearchMessage("該当する商品がありません");
        return;
      }
      setCandidates(products.items);
      setSearchMessage("候補から入庫する商品を選んでください");
    } catch (error) {
      if (stale()) return;
      if (current()) setSearchMessage(describeError(error));
      else notifySkipped(keyword, "検索に失敗しました");
    }
  }
  function resetForm(deleted: DraftVersion | null = null) {
    setUndo(deleted);
    setFromHistory(false);
    invalidateSearch();
    const emptyValues = createEmptyForm();
    setInitialValues(emptyValues);
    setValues(emptyValues);
    setErrors({});
    setSaveError(null);
    setSearchText("");
    draft.reset();
    setEntries([]);
    setAssignments(null);
    setReview(null);
    setReviewRowIds([]);
    setPending(null);
    setAttempt(null);
    setConflict(false);
    setConfirmDelete(false);
    setResumed(false);
    setResult(null);
    setIdempotencyKey(createReceivingIdempotencyKey());
    if (deleted) scrollPageToTop();
    else window.setTimeout(() => searchInputRef.current?.focus(), 0);
  }

  return {
    returnTo,
    fromHistory,
    searchInputRef,
    values,
    errors,
    saveError,
    setSaveError,
    searchText,
    changeSearchText,
    searchMessage,
    setSearchMessage,
    candidates,
    setIdempotencyKey,
    entries,
    setEntries,
    review,
    setReview,
    pending,
    unknown,
    hasConflict,
    assignments,
    draftMatches,
    setDraftMatches,
    last,
    confirmDelete,
    setConfirmDelete,
    undo,
    setUndo,
    resumed,
    result,
    supplierPickerOpen,
    setSupplierPickerOpen,
    isCostDiffDialogOpen,
    setIsCostDiffDialogOpen,
    supplierQuery,
    wholesalersQuery,
    recentQuery,
    supplierOptions,
    departments,
    changed,
    committing,
    draft,
    openDraft,
    invalidateSearch,
    reloadDraft,
    reviewRowIds,
    needsNumberReview,
    releaseReview,
    confirmNumber,
    isSaving,
    isFormLocked,
    productSuggest,
    canSubmit,
    unsavedChanges,
    submit,
    deleteDraft,
    saveDraft,
    unsaved,
    updateValues,
    selectProduct,
    startNew,
    selectRegistered,
    correctColor,
    handleProductSearch,
    resetForm,
  };
}
type ReceivingEditor = ReturnType<typeof useReceivingEditor>;

function DraftRemoval({
  draft,
  wholesalersQuery,
  setConfirmDelete,
  deleteDraft,
}: Pick<ReceivingEditor, "draft" | "wholesalersQuery" | "setConfirmDelete" | "deleteDraft">) {
  const target = useQuery({
    queryKey: queryKeys.receivings.draft(draft.id, draft.revision),
    enabled: !!draft.saved && !draft.writing,
    queryFn: () =>
      readCurrentDraft({ draft_id: draft.id, revision: draft.revision, state: "editing" }),
    retry: false,
    gcTime: 0,
  });
  const ready = target.isSuccess;
  return (
    <>
      {draft.saved &&
        (target.isError ? (
          <span role="alert">
            削除対象を確認できませんでした。{describeError(target.error)}
            <Button variant="outline" onClick={() => void target.refetch()}>
              削除対象を再確認
            </Button>
          </span>
        ) : target.data ? (
          <DraftDetails row={target.data} wholesalers={wholesalersQuery.data ?? []} />
        ) : (
          <span>削除対象を確認しています。</span>
        ))}
      {ready && <span>この下書きだけを削除しますか？ 削除済みの一覧から保存内容を戻せます。</span>}
      <Button
        variant="outline"
        disabled={draft.writing}
        onClick={() => {
          setConfirmDelete(false);
        }}
      >
        やめる
      </Button>
      {ready && (
        <Button
          variant="destructive"
          disabled={draft.writing || target.isFetching}
          onClick={() => void deleteDraft()}
        >
          この下書きを削除
        </Button>
      )}
    </>
  );
}

function savedProductOptions(
  product: EntryRow["new_product"],
  departments: ReceivingEditor["departments"],
  suppliers: ReceivingEditor["supplierOptions"],
) {
  const { department_id, supplier_id } = product;
  return [
    product.editing ? "入力中" : "明細追加済み",
    product.no_jan ? "番号なし" : product.jan_code ? "元JAN " + product.jan_code : "元JAN未確認",
    department_id === null
      ? "部門未指定"
      : "部門 " +
        (departments.find((d) => d.id === department_id)?.name ?? "ID " + String(department_id)),
    product.selling_price ? "売価（税込） " + product.selling_price + "円" : "売価未入力",
    product.normal_cost
      ? "通常原価（税抜） " + product.normal_cost + "円" + (product.manual_cost ? "（手入力）" : "")
      : "通常原価未入力",
    product.maker_code && "メーカー品番 " + product.maker_code,
    supplier_id !== null &&
      "取引先 " +
        (suppliers.find((s) => s.id === supplier_id)?.name ?? "ID " + String(supplier_id)),
    "税率 " + product.tax_rate + "%",
    product.plu_target ? "レジ登録対象" : "レジ登録対象外",
    product.pos_stock_sync ? "在庫連動あり" : "在庫連動なし",
  ]
    .filter(Boolean)
    .join(" / ");
}
function DraftConflict({
  departments,
  draft,
  resetForm,
  wholesalersQuery,
  supplierOptions,
  unsavedChanges,
}: ReceivingEditor) {
  const [open, setOpen] = useState(false);
  const [updated, setUpdated] = useState(false);
  const checking = useRef<symbol | null>(null);
  const latest = useQuery({
    queryKey: [...queryKeys.receivings.draft(draft.id, draft.revision), "conflict"],
    queryFn: async () => {
      const d = await unwrapResult(commands.getReceivingDraft(draft.id), {
        source: "commands",
        cmd: "get_receiving_draft",
      });
      if (d.draft_id !== draft.id || d.revision < draft.revision)
        throw new Error("同じ下書きの最新の内容を確認できません。");
      return d;
    },
    // 比較中は他画面の一覧更新で差し替えず、再読込と破棄直前の refetch だけで更新する。
    staleTime: "static",
    retry: false,
    gcTime: 0,
  });
  const navigating = unsavedChanges.isBlocked;
  const current = latest.data;
  const ready = latest.isSuccess && !latest.isFetching;
  // 読み直し中に別の移動が来ても、確認の背後で比較対象を差し替えない。
  useLayoutEffect(() => {
    if (navigating && (open || unsavedChanges.waiting || (!ready && !checking.current))) {
      unsavedChanges.continueEditing();
    }
  }, [navigating, open, ready, unsavedChanges]);
  function cancel() {
    checking.current = null;
    setOpen(false);
    if (navigating) unsavedChanges.continueEditing();
  }
  async function discard() {
    if (!ready || !current || checking.current) return;
    const request = Symbol();
    checking.current = request;
    // 一覧への復帰と他画面への移動で同じ確認を使う。取消後の応答では破棄しない。
    const next = await latest.refetch();
    const changed =
      next.isSuccess &&
      (next.data.revision !== current.revision || next.data.state !== current.state);
    if (changed) setUpdated(true);
    if (checking.current !== request) return;
    if (!next.isSuccess || changed) {
      cancel();
      return;
    }
    checking.current = null;
    if (navigating) unsavedChanges.discardAndProceed();
    else resetForm();
  }
  return (
    <section className="space-y-2 rounded-md border p-4" aria-label="保存済みの内容">
      <p role="alert" className="font-medium">
        この下書きは更新されました。手元の入力は残っています。上書きせず、保存済みの内容と見比べてください。
      </p>
      {updated && ready && (
        <p role="alert">下書きが再び更新されました。もう一度確認してください。</p>
      )}
      {latest.isFetching ? (
        <p role="status">保存済みの内容を確認しています…</p>
      ) : latest.isError ? (
        <div role="alert">
          {describeError(latest.error)} 読み直すまで移動や入力の破棄はできません。
          <Button variant="outline" onClick={() => void latest.refetch()}>
            再読込
          </Button>
        </div>
      ) : (
        current && (
          <>
            <strong>
              保存済みの内容（
              {current.state === "committed"
                ? "確定時点"
                : current.state === "pending"
                  ? "確定待ち"
                  : current.state === "deleted"
                    ? "削除済み"
                    : "入力中"}
              ）
            </strong>
            <DraftDetails row={current} wholesalers={wholesalersQuery.data ?? []} />
            <p>
              伝票の日付 {current.input.slip_date ?? "届いた日と同じ"} / 取引先{" "}
              {current.input.supplier_id === null
                ? "未指定"
                : (supplierOptions.find((s) => s.id === current.input.supplier_id)?.name ??
                  "未確認")}
            </p>
            {current.input.note && <p className="wrap-anywhere">備考 {current.input.note}</p>}
            {current.input.rows.length > 0 && (
              <details>
                <summary className="cursor-pointer">保存済みの明細をすべて見る</summary>
                <ul className="max-h-64 overflow-auto">
                  {current.input.rows.map((row) => (
                    <li className="wrap-anywhere" key={row.row_id}>
                      {row.product_name || "商品名未入力"} /{row.product_code ?? "新商品"}/ 単位{" "}
                      {formatStockUnitLabel(row.stock_unit)} /
                      {row.quantity
                        ? row.quantity + formatStockUnitLabel(row.stock_unit)
                        : "数量未入力"}
                      / {row.cost_price ? "実原価 " + row.cost_price + "円" : "実原価未入力"}
                      {row.new_product && (
                        <p>{savedProductOptions(row.new_product, departments, supplierOptions)}</p>
                      )}
                    </li>
                  ))}
                </ul>
              </details>
            )}
          </>
        )
      )}
      <Button
        variant="outline"
        disabled={!ready}
        onClick={() => {
          setOpen(true);
        }}
      >
        入力を破棄して一覧へ
      </Button>
      <Dialog
        open={open || navigating}
        onOpenChange={(next) => {
          if (!next) cancel();
        }}
      >
        <DialogContent showCloseButton={false}>
          <DialogHeader>
            <DialogTitle>手元の入力を破棄しますか？</DialogTitle>
            <DialogDescription>
              {latest.isFetching
                ? "保存済みの内容を確認しています。"
                : "この画面の入力は元に戻せません。保存済みの内容は変わりません。"}
            </DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button variant="outline" onClick={cancel}>
              入力に戻る
            </Button>
            <Button variant="destructive" disabled={!ready} onClick={() => void discard()}>
              入力を破棄
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </section>
  );
}

function ReceiptDraftActions({
  pending,
  unknown,
  confirmDelete,
  setConfirmDelete,
  resumed,
  wholesalersQuery,
  result,
  changed,
  committing,
  draft,
  reloadDraft,
  reviewRowIds,
  isSaving,
  isFormLocked,
  submit,
  deleteDraft,
  saveDraft,
  unsaved,
  unsavedChanges,
  resetForm,
}: ReceivingEditor) {
  const [leaving, setLeaving] = useState(false);
  const confirming = confirmDelete && !unsaved;
  async function saveAndLeave() {
    try {
      await saveDraft();
      resetForm();
    } catch {
      // 保存エラーは元の入力と並べて表示する。
    } finally {
      setLeaving(false);
    }
  }
  return (
    <>
      <ReceivingLeaveDialog
        open={leaving}
        saving={draft.writing}
        description={unsavedChanges.description}
        onContinue={() => {
          setLeaving(false);
        }}
        onDiscard={() => {
          setLeaving(false);
          resetForm();
        }}
        onSave={draft.empty ? null : () => void saveAndLeave()}
      />
      {!result && (
        <div className="flex flex-wrap items-center gap-3" role="status">
          {pending || unknown ? (
            <>
              <strong>{unknown ? "確定結果を確認できません" : "確定待ち"}</strong>{" "}
              伝票と入庫履歴を確かめてください。
              {unknown ? (
                <Button disabled={isSaving} onClick={() => void reloadDraft()}>
                  結果を再確認
                </Button>
              ) : (
                <>
                  <Button disabled={isSaving} onClick={() => void submit()}>
                    同じ入庫の確定を再試行
                  </Button>
                  <Button
                    variant="outline"
                    disabled={isSaving}
                    onClick={() => {
                      resetForm();
                    }}
                  >
                    確定待ちのまま一覧へ戻る
                  </Button>
                </>
              )}
            </>
          ) : draft.writing && !committing ? (
            "保存中…"
          ) : draft.failure && unsaved ? (
            <>
              <strong>保存できませんでした</strong>
              {draft.failure.message}
              {draft.failure.unknown && "保存結果を確認するまで削除できません。"}
              <Button
                disabled={draft.writing}
                onClick={() => void saveDraft().catch(() => undefined)}
              >
                下書きの保存を再試行
              </Button>
            </>
          ) : committing ? (
            "入庫を確定しています"
          ) : draft.dirty ? (
            "未保存"
          ) : draft.empty ? (
            "入力をすべて消しました"
          ) : draft.saved ? (
            "下書き保存済み"
          ) : null}
          {resumed && !pending && !unknown && !confirming && (
            <span>伝票と入庫履歴を確かめてください。</span>
          )}
          {(draft.saved || changed) && !draft.failure?.unknown && !isFormLocked && (
            <>
              {draft.dirty && !draft.failure && (
                <Button variant="outline" onClick={() => void saveDraft().catch(() => undefined)}>
                  下書きを保存
                </Button>
              )}
              <Button
                variant="outline"
                onClick={() => {
                  if (unsaved) setLeaving(true);
                  else resetForm();
                }}
              >
                入庫一覧に戻る
              </Button>
              {draft.saved &&
                !unsaved &&
                (confirming ? (
                  <DraftRemoval
                    draft={draft}
                    wholesalersQuery={wholesalersQuery}
                    setConfirmDelete={setConfirmDelete}
                    deleteDraft={deleteDraft}
                  />
                ) : (
                  <Button
                    variant="outline"
                    onClick={() => {
                      setConfirmDelete(true);
                    }}
                  >
                    下書きを削除
                  </Button>
                ))}
            </>
          )}
        </div>
      )}
      {reviewRowIds === null && (
        <div role="alert">
          番号の候補を照合できませんでした。照合が済むまで入庫を確定できません。{" "}
          <Button
            disabled={isSaving || draft.dirty || draft.writing || draft.empty}
            onClick={() => void reloadDraft()}
          >
            番号の照合を再試行
          </Button>
        </div>
      )}
    </>
  );
}

function ReceiptSearch({
  searchInputRef,
  searchText,
  changeSearchText,
  searchMessage,
  setSearchMessage,
  candidates,
  entries,
  setEntries,
  draftMatches,
  last,
  result,
  isFormLocked,
  productSuggest,
  invalidateSearch,
  selectProduct,
  startNew,
  correctColor,
  handleProductSearch,
}: ReceivingEditor) {
  return (
    <>
      <div className="flex flex-wrap items-end gap-2">
        <div className="min-w-[18rem] flex-1 space-y-2">
          <Label htmlFor="receiving-product-search">商品追加</Label>
          <ProductAddSuggest
            controller={productSuggest}
            onComposedDigitsCommit={(normalized) => {
              void handleProductSearch(normalized);
            }}
          >
            <Input
              ref={searchInputRef}
              id="receiving-product-search"
              value={searchText}
              disabled={isFormLocked}
              placeholder="商品コード・JAN・商品名を入力"
              aria-label="入庫商品検索"
              onChange={(event) => {
                changeSearchText(event.target.value);
              }}
              onKeyDown={(event) => {
                if (event.nativeEvent.isComposing) return;
                if (event.key === "Enter") {
                  event.preventDefault();
                  void handleProductSearch();
                }
              }}
            />
          </ProductAddSuggest>
        </div>
        <Button
          type="button"
          variant="outline"
          disabled={isFormLocked}
          onClick={() => {
            void handleProductSearch();
          }}
        >
          <Search aria-hidden="true" />
          追加
        </Button>
      </div>

      {searchMessage !== null ? (
        <div
          role="status"
          className="flex flex-wrap items-center gap-2 text-sm text-muted-foreground"
        >
          <span>{searchMessage}</span>
        </div>
      ) : null}
      {!result && (
        <div className="flex flex-wrap items-center gap-3">
          {last && (
            <>
              <span>
                {last.product.name} {last.before?.quantity ?? "0"} → {last.after}{" "}
                {formatStockUnitLabel(last.product.stock_unit)}
              </span>
              <Button type="button" disabled={isFormLocked} onClick={correctColor}>
                別の色だった
              </Button>
            </>
          )}
          <Button
            id="receiving-new-entry"
            disabled={isFormLocked}
            variant="outline"
            onClick={() => {
              startNew();
            }}
          >
            ＋ 新商品・別の色を追加
          </Button>
          {draftMatches.map((row) => {
            const message =
              nextQuantity(row.quantity, row.stock_unit) === null
                ? `新商品${String(entries.indexOf(row) + 1)}行目の数量を増やせません。「今回入庫」を直してください。`
                : null;
            return (
              <div key={row.row_id}>
                {message && <p role="alert">{message}</p>}
                <Button
                  variant="outline"
                  disabled={isFormLocked}
                  onClick={() => {
                    invalidateSearch();
                    setEntries(
                      entries.map((r) =>
                        r.row_id === row.row_id
                          ? { ...r, new_product: { ...r.new_product, editing: true } }
                          : r,
                      ),
                    );
                    changeSearchText("");
                    setSearchMessage(message);
                    requestAnimationFrame(() =>
                      document.getElementById("entry-name-" + row.row_id)?.focus(),
                    );
                  }}
                >
                  入力中 {row.product_name || "新商品"} を開く
                </Button>
              </div>
            );
          })}
        </div>
      )}
      {candidates.length > 0 ? (
        <div className="rounded-md border">
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>商品コード</TableHead>
                <TableHead>商品名</TableHead>
                <TableHead>部門</TableHead>
                <TableHead className="text-right">操作</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {candidates.map((candidate) => (
                <TableRow key={candidate.product_code}>
                  <TableCell className="font-medium">{candidate.product_code}</TableCell>
                  <TableCell>{candidate.name}</TableCell>
                  <TableCell>{candidate.department_name}</TableCell>
                  <TableCell className="text-right">
                    <Button
                      type="button"
                      size="sm"
                      disabled={isFormLocked}
                      onClick={() => {
                        selectProduct(candidate);
                      }}
                    >
                      <PackagePlus aria-hidden="true" />
                      入庫に追加
                    </Button>
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </div>
      ) : null}
    </>
  );
}

function ReceiptNewProducts({
  departments,
  supplierQuery,
  searchInputRef,
  setSaveError,
  setSearchMessage,
  setIdempotencyKey,
  entries,
  setEntries,
  review,
  setReview,
  setDraftMatches,
  result,
  isSaving,
  needsNumberReview,
  invalidateSearch,
  isFormLocked,
  submit,
  selectRegistered,
}: ReceivingEditor) {
  return (
    <>
      {entries.length > 0 && !result && (
        <div className="space-y-3">
          <h3 className="font-semibold">新商品 {entries.length}件（入庫の確定時に登録）</h3>
          {entries.some((r) => r.new_product.editing) ? (
            <>
              <BatchEntry
                receiving
                rows={entries}
                disabled={isFormLocked}
                onChange={(rows) => {
                  if (rows.length !== entries.length) invalidateSearch();
                  if (rows.length < entries.length && !rows.some((r) => r.new_product.editing)) {
                    const target = rows.length ? "receiving-edit-entries" : "receiving-new-entry";
                    requestAnimationFrame(() => document.getElementById(target)?.focus());
                  }
                  setEntries(rows);
                  setDraftMatches([]);
                  setSearchMessage(null);
                  setIdempotencyKey(createReceivingIdempotencyKey());
                  setSaveError(null);
                }}
              />
              <Button
                disabled={isFormLocked}
                onClick={() => {
                  try {
                    buildProducts(entries, departments, supplierQuery, true);
                    invalidateSearch();
                    setEntries(
                      entries.map((r) => ({
                        ...r,
                        new_product: { ...r.new_product, editing: false },
                      })),
                    );
                    setSaveError(null);
                    searchInputRef.current?.focus();
                  } catch (e) {
                    setSaveError(describeError(e));
                  }
                }}
              >
                明細に追加
              </Button>
            </>
          ) : (
            <>
              {entries.map((r) => (
                <p key={r.row_id}>
                  新商品 {r.product_name} {r.new_product.jan_code || "番号なし"} {r.quantity}{" "}
                  {formatStockUnitLabel(r.stock_unit)} 実原価 {r.cost_price}円
                </p>
              ))}
              <Button
                id="receiving-edit-entries"
                disabled={isFormLocked}
                variant="outline"
                onClick={() => {
                  invalidateSearch();
                  setEntries(
                    entries.map((r) => ({
                      ...r,
                      new_product: { ...r.new_product, editing: true },
                    })),
                  );
                }}
              >
                新商品を見直す
              </Button>
            </>
          )}
        </div>
      )}
      {review && (
        <>
          <GroupReview groups={review} disabled={isSaving} onExisting={selectRegistered} />
          <div className="flex flex-wrap gap-3">
            <Button disabled={isSaving || needsNumberReview} onClick={() => void submit()}>
              別の商品として登録して入庫
            </Button>
            <Button
              variant="outline"
              disabled={isSaving}
              onClick={() => {
                setReview(null);
              }}
            >
              入力に戻る
            </Button>
          </div>
        </>
      )}
    </>
  );
}

function RecentReceipts({ returnTo, recentQuery }: ReceivingEditor) {
  return (
    <>
      <section className="space-y-3 rounded-md border p-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h2 className="text-xl font-semibold">直近の入庫</h2>
          <Button asChild variant="outline" size="sm">
            <Link to="/inventory/records" search={{ recordType: "receiving_record" }}>
              すべての履歴を見る
            </Link>
          </Button>
        </div>
        <p className="text-sm text-muted-foreground">直近 10 件の入庫を新しい順に表示します。</p>
        {recentQuery.isLoading ? (
          <div className="space-y-2">
            <Skeleton className="h-10 w-full" />
            <Skeleton className="h-10 w-full" />
          </div>
        ) : recentQuery.isError ? (
          <Alert variant="destructive">
            <AlertTitle>直近入庫を取得できませんでした</AlertTitle>
            <AlertDescription>保存操作はこのまま続行できます。</AlertDescription>
          </Alert>
        ) : recentQuery.data?.items.length === 0 ? (
          <EmptyState title="直近の入庫はありません" description="保存するとここに表示されます" />
        ) : recentQuery.data ? (
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>届いた日</TableHead>
                <TableHead>伝票の日付</TableHead>
                <TableHead>問屋</TableHead>
                <TableHead>取引先</TableHead>
                <TableHead>備考</TableHead>
                <TableHead>記録日時</TableHead>
                <TableHead className="text-right">操作</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {recentQuery.data.items.map((record) => (
                <TableRow key={record.id}>
                  <TableCell className="font-medium">
                    {record.receiving_date}
                    {record.canceled_at !== null ? (
                      <Badge variant="outline" className="ml-2">
                        取消済み
                      </Badge>
                    ) : null}
                  </TableCell>
                  <TableCell>{record.slip_date ?? "届いた日と同じ"}</TableCell>
                  <TableCell>{record.wholesaler_name ?? "—"}</TableCell>
                  <TableCell>{formatSupplierName(record.supplier_name)}</TableCell>
                  <TableCell
                    className="max-w-80 truncate"
                    title={record.note?.trim() ? record.note : undefined}
                  >
                    {record.note?.trim() ? record.note : "—"}
                  </TableCell>
                  <TableCell className="font-mono tabular-nums">
                    {formatDateTime(record.created_at)}
                  </TableCell>
                  <TableCell className="text-right">
                    <Button asChild variant="outline" size="sm">
                      <Link
                        to="/inventory/receiving/records/$recordId"
                        params={{ recordId: String(record.id) }}
                        search={{ returnTo }}
                      >
                        <Eye aria-hidden="true" />
                        詳細を見る
                      </Link>
                    </Button>
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        ) : null}
      </section>
    </>
  );
}

export function ReceivingPage() {
  const editor = useReceivingEditor();
  const [reverting, setReverting] = useState(false);
  const {
    returnTo,
    values,
    errors,
    saveError,
    entries,
    assignments,
    result,
    supplierPickerOpen,
    setSupplierPickerOpen,
    isCostDiffDialogOpen,
    setIsCostDiffDialogOpen,
    supplierQuery,
    wholesalersQuery,
    supplierOptions,
    changed,
    draft,
    openDraft,
    invalidateSearch,
    reviewRowIds,
    confirmNumber,
    releaseReview,
    isSaving,
    isFormLocked,
    canSubmit,
    unsavedChanges,
    submit,
    unsaved,
    reloadDraft,
    updateValues,
    setSearchMessage,
    resetForm,
  } = editor;
  return (
    <PageShell>
      {!editor.hasConflict && <UnsavedChangesDialog warning={unsavedChanges} />}
      {result !== null ? (
        <CostDiffDialog
          key={result.record_id}
          costDiffs={result.cost_diffs}
          open={isCostDiffDialogOpen}
          onOpenChange={setIsCostDiffDialogOpen}
        />
      ) : null}
      <PageHeader
        title="入庫記録"
        subtitle="届いた商品をまとめて入庫し、在庫へ反映します"
        actions={
          !isFormLocked ? (
            <Button asChild variant="outline">
              <Link to="/stock">
                <ArrowLeft aria-hidden="true" />
                在庫照会へ戻る
              </Link>
            </Button>
          ) : null
        }
      />

      {!changed && !draft.saved && !draft.writing && !draft.failure?.unknown && !isFormLocked && (
        <DraftList
          onOpen={(d) => {
            openDraft(d, false, true);
          }}
          onStart={invalidateSearch}
          undo={editor.undo}
          setUndo={editor.setUndo}
          wholesalers={wholesalersQuery.data ?? []}
        />
      )}
      {editor.hasConflict ? <DraftConflict {...editor} /> : <ReceiptDraftActions {...editor} />}
      {supplierQuery.isError ? (
        <Alert>
          <AlertTitle>取引先候補を取得できませんでした</AlertTitle>
          <AlertDescription>取引先を指定しない入庫記録は保存できます。</AlertDescription>
        </Alert>
      ) : null}

      {wholesalersQuery.isError ? (
        <Alert>
          <AlertTitle>問屋の候補を取得できませんでした</AlertTitle>
          <AlertDescription>問屋を選ばない入庫記録は保存できます。</AlertDescription>
        </Alert>
      ) : null}

      {saveError !== null && !result ? (
        <Alert variant="destructive">
          <AlertTitle>保存に失敗しました</AlertTitle>
          <AlertDescription>{saveError}</AlertDescription>
        </Alert>
      ) : null}

      {result !== null ? (
        <section className="space-y-3 rounded-md border bg-muted/30 p-4">
          <div className="flex flex-wrap items-center gap-2">
            <h2 className="text-xl font-semibold">
              {editor.fromHistory ? "確定時点の入庫内容" : "入庫を保存しました"}
            </h2>
            {editor.fromHistory && <p>取消の有無は「詳細を見る」で確認してください。</p>}
            {result.idempotent_replay ? <Badge variant="outline">再送結果</Badge> : null}
          </div>
          <div className="grid gap-3 text-sm sm:grid-cols-3">
            <div>
              <span className="text-muted-foreground">記録ID</span>
              <div className="font-medium">{result.record_id}</div>
            </div>
            <div>
              <span className="text-muted-foreground">明細数</span>
              <div className="font-medium">{values.rows.length + entries.length} 件</div>
            </div>
            <div>
              <span className="text-muted-foreground">警告</span>
              <div className="font-medium">{result.stock_warnings.length} 件</div>
            </div>
          </div>
          {assignments && <AssignmentResult result={assignments} entries={entries} />}
          {result.idempotent_replay ? (
            <p className="text-sm">同じ内容の再送として処理済み</p>
          ) : null}
          {result.stock_warnings.length > 0 ? (
            <ul className="list-disc space-y-1 pl-5 text-sm">
              {result.stock_warnings.map((warning) => (
                <li key={warning}>{warning}</li>
              ))}
            </ul>
          ) : null}
          <div className="flex flex-wrap gap-2">
            <Button
              type="button"
              onClick={() => {
                resetForm();
              }}
            >
              <RotateCcw aria-hidden="true" />
              続けて入庫
            </Button>
            <Button asChild type="button" variant="outline">
              <Link
                to="/inventory/receiving/records/$recordId"
                params={{ recordId: String(result.record_id) }}
                search={{ returnTo }}
              >
                <Eye aria-hidden="true" />
                詳細を見る
              </Link>
            </Button>
            <Button asChild type="button" variant="outline">
              <Link to="/stock">
                <ArrowLeft aria-hidden="true" />
                在庫照会へ戻る
              </Link>
            </Button>
          </div>
        </section>
      ) : null}

      <section className="space-y-4 rounded-md border p-4">
        <h2 className="text-xl font-semibold">入庫内容</h2>
        <div className="grid gap-4 lg:grid-cols-[minmax(0,1fr)_minmax(14rem,18rem)]">
          <div className="space-y-2">
            <Label htmlFor="receiving-date">届いた日</Label>
            <Input
              id="receiving-date"
              type="date"
              value={values.receivingDate}
              disabled={isFormLocked}
              aria-invalid={errors.receivingDate !== undefined}
              aria-describedby="receiving-date-description"
              onChange={(event) => {
                updateValues((prev) => ({ ...prev, receivingDate: event.target.value }));
              }}
            />
            <p id="receiving-date-description" className="text-sm text-muted-foreground">
              品物が店に届いた日です。後から入れるときは、届いた日を選んでください。
            </p>
            {errors.receivingDate !== undefined ? (
              <p className="text-sm text-destructive">{errors.receivingDate}</p>
            ) : null}
          </div>
          <div className="space-y-2">
            <Label id="receiving-supplier-label" htmlFor="receiving-supplier">
              取引先
            </Label>
            <Button
              type="button"
              variant="outline"
              id="receiving-supplier"
              className="w-full justify-between bg-control-surface"
              aria-haspopup="dialog"
              aria-labelledby="receiving-supplier-label receiving-supplier"
              disabled={isFormLocked || supplierQuery.isLoading}
              onClick={() => {
                setSupplierPickerOpen(true);
              }}
            >
              <span className="truncate">
                {supplierCurrentLabel(supplierOptions, values.supplierId ?? null, "指定なし")}
              </span>
              <ChevronDown className="size-4 text-muted-foreground opacity-50" aria-hidden="true" />
            </Button>
            <SupplierPickerDialog
              open={supplierPickerOpen}
              onOpenChange={setSupplierPickerOpen}
              suppliers={supplierOptions}
              isLoading={supplierQuery.isLoading}
              isError={supplierQuery.isError}
              onRetry={() => void supplierQuery.refetch()}
              leadingLabel="指定なし"
              selected={values.supplierId}
              onSelect={(id) => {
                updateValues((prev) => ({ ...prev, supplierId: id }));
              }}
              onCreated={async () => {
                await supplierQuery.refetch();
              }}
            />
          </div>
        </div>

        <SlipDateAndWholesalerFields
          slipDate={values.slipDate ?? values.receivingDate}
          wholesalerId={values.wholesalerId}
          wholesalers={wholesalersQuery.data ?? []}
          error={errors.slipDate}
          disabled={isFormLocked}
          onChange={(update) => {
            updateValues((prev) => ({ ...prev, ...update }));
          }}
        />

        <div className="space-y-2">
          <Label htmlFor="receiving-note">備考</Label>
          <Input
            id="receiving-note"
            value={values.note}
            disabled={isFormLocked}
            maxLength={200}
            onChange={(event) => {
              updateValues((prev) => ({ ...prev, note: event.target.value }));
            }}
          />
        </div>
      </section>

      <section className="space-y-4 rounded-md border p-4">
        <ReceiptSearch {...editor} />
        {errors.items !== undefined ? (
          <p className="text-sm text-destructive">{errors.items}</p>
        ) : null}

        <ReceiptNewProducts {...editor} />
        {values.rows
          .filter((row) => reviewRowIds?.includes(row.rowId))
          .map((row) => (
            <NumberReview
              key={JSON.stringify([draft.id, row.rowId, row.autoNumbers])}
              row={row}
              disabled={isFormLocked}
              onConfirm={() => {
                confirmNumber(row.rowId);
              }}
            />
          ))}
        {values.rows.length === 0 ? (
          entries.length ? null : (
            <EmptyState
              title="入庫する商品がありません"
              description="商品コード・JAN・商品名で検索して明細を追加してください"
            />
          )
        ) : (
          <div className="rounded-md border">
            <Table>
              <TableHeader>
                <TableRow>
                  <TableHead>商品コード</TableHead>
                  <TableHead>商品名</TableHead>
                  <TableHead>単位</TableHead>
                  <TableHead>数量</TableHead>
                  <TableHead>原価（税抜）</TableHead>
                  <TableHead className="text-right">操作</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {values.rows.map((row) => (
                  <TableRow key={row.productCode}>
                    <TableCell className="font-medium">{row.productCode}</TableCell>
                    <TableCell>{row.productName}</TableCell>
                    <TableCell>{formatStockUnitLabel(row.stockUnit)}</TableCell>
                    <TableCell>
                      <Input
                        type="text"
                        inputMode={quantityInputAttributes(row.stockUnit).inputMode}
                        aria-description={
                          row.stockUnit === "m" ? "0.01 m以上、小数は2桁まで" : "1以上の整数"
                        }
                        value={row.quantity}
                        disabled={isFormLocked}
                        aria-label={`${row.productCode} の数量`}
                        aria-invalid={errors.rows?.[row.productCode] !== undefined}
                        className="w-24"
                        onChange={(event) => {
                          setSearchMessage(null);
                          updateValues((prev) => ({
                            ...prev,
                            rows: updateReceivingRow(prev.rows, row.productCode, {
                              quantity: event.target.value,
                            }),
                          }));
                        }}
                      />
                    </TableCell>
                    <TableCell>
                      <Input
                        type="text"
                        inputMode="decimal"
                        aria-description="0円以上、小数は2桁まで"
                        value={row.costPrice}
                        disabled={isFormLocked}
                        aria-label={`${row.productCode} の原価（税抜）`}
                        aria-invalid={errors.rows?.[row.productCode] !== undefined}
                        className="w-28"
                        onChange={(event) => {
                          updateValues((prev) => ({
                            ...prev,
                            rows: updateReceivingRow(prev.rows, row.productCode, {
                              costPrice: event.target.value,
                            }),
                          }));
                        }}
                      />
                    </TableCell>
                    <TableCell className="text-right">
                      <Button
                        type="button"
                        size="icon-sm"
                        variant="ghost"
                        disabled={isFormLocked}
                        aria-label={`${row.productCode} を削除`}
                        onClick={() => {
                          releaseReview(row.rowId);
                          updateValues((prev) => ({
                            ...prev,
                            rows: removeReceivingRow(prev.rows, row.productCode),
                          }));
                        }}
                      >
                        <Trash2 aria-hidden="true" />
                      </Button>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
            {errors.rows !== undefined ? (
              <div className="space-y-1 border-t p-3 text-sm text-destructive">
                {Object.entries(errors.rows).map(([productCode, message]) => (
                  <p key={productCode}>
                    {productCode}: {message}
                  </p>
                ))}
              </div>
            ) : null}
          </div>
        )}

        <div className="flex flex-wrap justify-end gap-2">
          <Button
            type="button"
            variant="outline"
            disabled={isFormLocked || draft.failure?.unknown === true || !unsaved}
            onClick={() => {
              setReverting(true);
            }}
          >
            <RotateCcw aria-hidden="true" />
            未保存の変更を戻す
          </Button>
          <Dialog open={reverting} onOpenChange={setReverting}>
            <DialogContent showCloseButton={false}>
              <DialogHeader>
                <DialogTitle>今回の入庫の未保存の変更を戻しますか？</DialogTitle>
                <DialogDescription>
                  {draft.saved
                    ? "最後に保存した下書きに戻ります。"
                    : "今回の入庫の入力をすべて空にします。"}
                  未保存の内容は元に戻せません。
                </DialogDescription>
              </DialogHeader>
              <DialogFooter>
                <Button
                  variant="outline"
                  onClick={() => {
                    setReverting(false);
                  }}
                >
                  編集を続ける
                </Button>
                <Button
                  variant="destructive"
                  onClick={() => {
                    setReverting(false);
                    if (draft.saved) void reloadDraft(true);
                    else resetForm();
                  }}
                >
                  変更を戻す
                </Button>
              </DialogFooter>
            </DialogContent>
          </Dialog>
          <Button type="button" disabled={!canSubmit} onClick={() => void submit()}>
            <PackagePlus aria-hidden="true" />
            {isSaving ? "保存中..." : "入庫を確定"}
          </Button>
        </div>
      </section>

      <RecentReceipts {...editor} />
    </PageShell>
  );
}
