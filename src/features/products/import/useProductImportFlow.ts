import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { save } from "@tauri-apps/plugin-dialog";
import { useLayoutEffect, useMemo, useReducer, useRef, useState } from "react";
import { toast } from "sonner";
import type { PickedFile } from "@/components/FilePicker";
import {
  commands,
  CSV_IMPORT_FILE_SIZE_LIMIT,
  type ImportPreview,
  type ImportRow,
  type PreparedInstoreCsvEntry,
} from "@/lib/bindings";
import { describeError } from "@/lib/describe-error";
import { importFileSizeText } from "@/lib/import-file-size";
import { invalidateByContract, invalidationContract } from "@/lib/invalidation-contract";
import { CMD_ERROR_KIND, InvokeError, isInvokeError, toCmdError, unwrapResult } from "@/lib/invoke";
import { queryKeys } from "@/lib/query-keys";
import { PRODUCT_IMPORT_INITIAL_STATE, productImportReducer } from "./reducer";
import type { PreparedCsvView, ProductImportState } from "./types";

function previewCopy(file: PreparedCsvView) {
  // 一覧だけがハッシュなしで読める。準備結果の欠落を一覧の読取りに変えない。
  if (
    file.origin === "current" &&
    (typeof file.sha256 !== "string" ||
      !/^[0-9a-f]{64}$/.test(file.sha256) ||
      !Number.isSafeInteger(file.rowCount) ||
      file.rowCount < 0 ||
      typeof file.externalNumbers !== "string" ||
      !file.fileName)
  ) {
    throw new InvokeError(
      {
        kind: CMD_ERROR_KIND.VALIDATION,
        field: "expected_sha256",
        message: "照合に必要な情報がありません。元のCSVを選び直して、もう一度準備してください。",
        error_id: null,
        stocktake_recovery: null,
      },
      { source: "commands", cmd: "preview_prepared_instore_csv" },
    );
  }
  return unwrapResult(
    commands.previewPreparedInstoreCsv(
      file.fileName,
      file.origin === "current" ? file.sha256 : null,
    ),
    { source: "commands", cmd: "preview_prepared_instore_csv" },
  );
}

function ensureInvokeError(error: unknown, cmd: string): InvokeError {
  if (isInvokeError(error)) return error;
  return new InvokeError(toCmdError(error), { source: "commands", cmd });
}

interface CsvInput {
  digest: string;
  filename: string;
  externalNumbers: string;
  conflict: string | null;
}

async function contentDigest(bytes: Uint8Array): Promise<string> {
  try {
    const hash = await crypto.subtle.digest("SHA-256", bytes);
    return Array.from(new Uint8Array(hash), (byte) => byte.toString(16).padStart(2, "0")).join("");
  } catch {
    throw new InvokeError(
      {
        kind: CMD_ERROR_KIND.VALIDATION,
        message: "CSVの内容を照合できませんでした。ファイルを選び直してください。",
        field: null,
        error_id: null,
        stocktake_recovery: null,
      },
      { source: "commands", cmd: "preview_import" },
    );
  }
}

/** 要採番のほか、番号を変えない訂正版も準備できる（60 §60.3）。 */
function canPrepare(preview: ImportPreview): boolean {
  return (
    preview.needs_number_lines.length > 0 ||
    preview.valid_rows.some((row) => row.instore_code) ||
    preview.duplicate_rows.some((row) => row.import_row.instore_code)
  );
}

/** UI-01c-D8: 要採番の行か、番号の衝突・割当の不一致がある間は確定できない。その理由（無ければ null） */
function importBlockedReason(preview: ImportPreview): string | null {
  if (preview.has_number_conflict) {
    return "番号の重なりや割当の不一致があるため、取り込めません。エラー行の案内を確認してください。";
  }
  if (preview.needs_number_lines.length > 0) {
    return "店内コードが要る行が残っているため、取り込めません。「番号入りCSVを準備」で番号を入れてから取り込んでください。";
  }
  return null;
}

export function buildProductImportTargetRows(
  preview: ImportPreview,
  overwriteCodes: readonly string[],
): ImportRow[] {
  const overwriteSet = new Set(overwriteCodes);
  const overwriteRows = preview.duplicate_rows
    .filter((row) => overwriteSet.has(row.import_row.product_code))
    .map((row) => row.import_row);
  return [...preview.valid_rows, ...overwriteRows];
}

export interface UseProductImportFlowResult {
  state: ProductImportState;
  targetRows: ImportRow[];
  startRead: () => void;
  endRead: () => void;
  isReselecting: boolean;
  selectFile: (file: PickedFile) => void;
  toggleOverwrite: (productCode: string, checked: boolean) => void;
  confirmImport: () => void;
  dismissError: () => void;
  reset: () => void;
  isOpeningCopy: boolean;
  /** 準備に成功した番号入りCSV（新しい順。60 §60.3） */
  preparedCsvs: PreparedInstoreCsvEntry[];
  listError: string | null;
  reloadList: () => void;
  isLoadingList: boolean;
  savedPreviewFailure: { file: PreparedCsvView; reason: string; canRetry: boolean } | null;
  retrySavedPreview: () => void;
  /** 選んだ CSV と対象外行の外部番号から番号入りCSV を準備し、写しから確定できる preview を開く */
  prepareNumberedCsv: () => void;
  canPrepare: boolean;
  externalNumbers: string;
  changeNumbers: (value: string) => void;
  previousInput: { filename: string; externalNumbers: string } | null;
  chooseNumbers: (inherit: boolean) => void;
  blockedReason: string | null;
  isPreparing: boolean;
  prepareError: string | null;
  /** 一覧で選んだ写しを読取り専用 preview で確かめ直す */
  openPreparedCsv: (fileName: string) => void;
  /** 選んだ写しと同じ内容を、保存先を選んで書き出す（「USB などへ書き出す」） */
  exportPreparedCsv: (fileName: string) => void;
}

export function useProductImportFlow(): UseProductImportFlowResult {
  const [state, dispatch] = useReducer(productImportReducer, PRODUCT_IMPORT_INITIAL_STATE);
  const queryClient = useQueryClient();
  // UI-01c-D8: 未選択・リセット・写しの閲覧では直前の入力を置き換えない。
  const [source, setSource] = useState<{ digest: string; fileBytes: number[] } | null>(null);
  const [input, setInput] = useState<CsvInput | null>(null);
  const stopped = useRef(new Map<string, CsvInput>());
  const [prepareError, setPrepareError] = useState<string | null>(null);

  function remember(next: CsvInput) {
    if (next.conflict !== null) stopped.current.set(next.digest, next);
    else stopped.current.delete(next.digest);
    setInput(next);
  }

  // FilePicker は読取りが終わってから通知する。開始時の描画ごとに callback を区別する。
  const [readId, nextRead] = useReducer((id: number) => id + 1, 0);
  const latestRead = useRef<number | null>(null);
  const [isReselecting, setReselecting] = useState(false);

  const preparedCsvsQuery = useQuery({
    queryKey: queryKeys.productImport.preparedCsvs(),
    queryFn: () =>
      unwrapResult(commands.listPreparedInstoreCsvs(), {
        source: "commands",
        cmd: "list_prepared_instore_csvs",
      }),
    retry: 0,
  });

  const openPreparedMutation = useMutation({
    mutationFn: previewCopy,
    gcTime: 0,
    retry: 0,
  });
  const copyError = openPreparedMutation.isError ? toCmdError(openPreparedMutation.error) : null;
  const canRetryCopy = !(
    copyError?.kind === CMD_ERROR_KIND.VALIDATION && copyError.field === "expected_sha256"
  );

  function openCopy(file: PreparedCsvView) {
    // 選び直しやリセットで古い読取りの成功を採用しない。
    latestRead.current = null;
    openPreparedMutation.mutate(file, {
      onSuccess: (preview) => {
        dispatch({ type: "preview_succeeded", preview, prepared: file });
      },
    });
  }

  const prepareMutation = useMutation({
    gcTime: 0,
    mutationFn: ({ fileBytes, input }: { fileBytes: number[]; input: CsvInput }) =>
      unwrapResult(commands.prepareInstoreCodeCsv(fileBytes, input.externalNumbers), {
        source: "commands",
        cmd: "prepare_instore_code_csv",
      }),
    retry: 0,
    onSuccess: (prepared, { input }) => {
      remember({ ...input, conflict: null });
      setSource(null);
      setPrepareError(null);
      dispatch({ type: "select_file", filename: prepared.file_name });
      openCopy({
        origin: "current",
        fileName: prepared.file_name,
        rowCount: prepared.row_count,
        sha256: prepared.copy_sha256,
        externalNumbers: input.externalNumbers,
      });
    },
    onError: (error: unknown, { input }) => {
      const { kind, field } = toCmdError(error);
      const message = describeError(error);
      const conflict = kind === CMD_ERROR_KIND.VALIDATION && field === "file_bytes";
      remember({ ...input, conflict: conflict ? message : input.conflict });
      setPrepareError(message);
    },
    onSettled: () => {
      void preparedCsvsQuery.refetch();
    },
  });

  const exportMutation = useMutation({
    mutationFn: async (fileName: string) => {
      const destination = await save({
        defaultPath: fileName,
        filters: [{ name: "CSV", extensions: ["csv"] }],
      });
      if (!destination) return null;
      await unwrapResult(commands.exportPreparedInstoreCsv(fileName, destination), {
        source: "commands",
        cmd: "export_prepared_instore_csv",
      });
      return destination;
    },
    retry: 0,
    onSuccess: (destination) => {
      if (destination !== null) {
        toast.success("番号入りCSVを書き出しました", {
          id: "product-csv-export-success",
          description: destination,
        });
      }
    },
    onError: (error: unknown) => {
      toast.error("番号入りCSVを書き出せませんでした", { description: describeError(error) });
    },
  });

  const previewMutation = useMutation({
    gcTime: 0,
    mutationFn: async (file: PickedFile) => {
      const fileBytes = Array.from(file.bytes);
      const [preview, digest] = await Promise.all([
        unwrapResult(commands.previewImport(fileBytes), {
          source: "commands",
          cmd: "preview_import",
        }),
        contentDigest(file.bytes),
      ]);
      return { preview, digest, fileBytes };
    },
    retry: 0,
  });

  const commitMutation = useMutation({
    gcTime: 0,
    mutationFn: (args: {
      targetRows: ImportRow[];
      overwriteCodes: string[];
      externalNumbers: string;
    }) =>
      unwrapResult(
        commands.commitImport(args.targetRows, args.overwriteCodes, args.externalNumbers),
        {
          source: "commands",
          cmd: "commit_import",
        },
      ),
    retry: 0,
    onSuccess: async (result) => {
      dispatch({ type: "commit_succeeded", result });
      toast.success("商品マスタをインポートしました", { id: "product-import-success" });
      await invalidateByContract(queryClient, invalidationContract.productImport());
    },
    onError: (error: unknown) => {
      dispatch({ type: "commit_failed", error: ensureInvokeError(error, "commit_import") });
    },
  });

  const targetRows = useMemo(() => {
    if (state.status !== "preview") return [];
    return buildProductImportTargetRows(state.preview, state.overwriteCodes);
  }, [state]);

  const current =
    state.status === "preview" && state.prepared?.origin === "current" ? state.prepared : null;
  const original = state.status === "preview" && !state.prepared ? state : null;
  const previousInput = original && source && input?.digest !== source.digest ? input : null;
  const editable = original && source && input && !previousInput && !prepareMutation.isPending;
  const mayPrepare = original !== null && canPrepare(original.preview);
  const commitInput = current ?? (editable ? input : null);
  const blockedReason = isReselecting
    ? "選んだファイルを読み込んでいます。"
    : previousInput
      ? "対象外行の外部番号を引き継ぐか選んでください。"
      : original && input?.conflict != null
        ? "番号が重なっていたため、取り込めません。入力を直して「番号入りCSVを準備」でもう一度準備してください。"
        : state.status === "preview" && state.prepared?.origin !== "list"
          ? importBlockedReason(state.preview)
          : null;

  // 読込みや確認の間に表示が変わった場合と、書込みを開始済みの場合は、古い操作を受けない。
  const active = useRef<{ state: ProductImportState; input: CsvInput | null } | null>(null);
  useLayoutEffect(() => {
    if (!prepareMutation.isPending && state.status !== "committing") {
      active.current = { state, input };
    }
    return () => {
      active.current = null;
    };
  }, [state, input, prepareMutation.isPending]);

  function isCurrent() {
    return active.current?.state === state && active.current.input === input;
  }

  function startRead() {
    if (!isCurrent() || openPreparedMutation.isPending) return;
    latestRead.current = readId;
    setReselecting(state.status === "preview");
    nextRead();
    if (state.status === "previewing" && !openPreparedMutation.isError) {
      previewMutation.reset();
      dispatch({ type: "reset" });
    }
  }

  // 取消・失敗は以前の表示に戻る。先の選択の終了で、後の読取りを解除しない。
  function endRead() {
    if (latestRead.current !== readId) return;
    latestRead.current = null;
    setReselecting(false);
  }

  function selectFile(file: PickedFile) {
    if (latestRead.current !== readId || !active.current) return;
    endRead();
    const previous = active.current.input;
    if (file.size > CSV_IMPORT_FILE_SIZE_LIMIT) {
      toast.error(importFileSizeText().tooLarge);
      return;
    }
    setSource(null);
    setPrepareError(null);
    openPreparedMutation.reset();
    dispatch({ type: "select_file", filename: file.filename });
    // mutate ごとの callback は同じ画面の最後の選択にだけ届く。
    previewMutation.mutate(file, {
      onSuccess: ({ preview, digest, fileBytes }) => {
        setSource({ digest, fileBytes });
        const restored =
          stopped.current.get(digest) ?? (previous?.digest === digest ? previous : null);
        if (restored || !previous?.externalNumbers.trim()) {
          remember({
            digest,
            filename: file.filename,
            externalNumbers: restored?.externalNumbers ?? "",
            conflict: restored?.conflict ?? null,
          });
        }
        dispatch({ type: "preview_succeeded", preview });
      },
      onError: (error: unknown) => {
        dispatch({ type: "preview_failed", error: ensureInvokeError(error, "preview_import") });
      },
    });
  }

  function confirmImport() {
    if (
      !isCurrent() ||
      state.status !== "preview" ||
      latestRead.current !== null ||
      !commitInput ||
      blockedReason !== null ||
      targetRows.length === 0
    ) {
      return;
    }
    active.current = null;
    latestRead.current = null;
    dispatch({ type: "commit_requested", targetRows });
    commitMutation.mutate({
      targetRows,
      overwriteCodes: state.overwriteCodes,
      externalNumbers: commitInput.externalNumbers,
    });
  }

  function reset() {
    if (!isCurrent()) return;
    latestRead.current = null;
    setReselecting(false);
    openPreparedMutation.reset();
    previewMutation.reset();
    setSource(null);
    dispatch({ type: "reset" });
  }

  return {
    state,
    targetRows,
    startRead,
    endRead,
    isReselecting,
    selectFile,
    toggleOverwrite: (productCode, checked) => {
      if (isCurrent() && (original || current)) {
        dispatch({ type: "toggle_overwrite", productCode, checked });
      }
    },
    confirmImport,
    dismissError: () => {
      dispatch({ type: "dismiss_error" });
    },
    reset,
    isOpeningCopy: openPreparedMutation.isPending,
    preparedCsvs: preparedCsvsQuery.data ?? [],
    listError: preparedCsvsQuery.isError ? describeError(preparedCsvsQuery.error) : null,
    isLoadingList: preparedCsvsQuery.isFetching,
    reloadList: () => void preparedCsvsQuery.refetch(),
    savedPreviewFailure: openPreparedMutation.isError
      ? {
          file: openPreparedMutation.variables,
          reason: describeError(openPreparedMutation.error),
          canRetry: canRetryCopy,
        }
      : null,
    retrySavedPreview: () => {
      if (
        isCurrent() &&
        state.status === "previewing" &&
        openPreparedMutation.isError &&
        canRetryCopy
      ) {
        openCopy(openPreparedMutation.variables);
      }
    },
    previousInput,
    blockedReason,
    canPrepare: mayPrepare,
    externalNumbers: input?.externalNumbers ?? "",
    changeNumbers: (externalNumbers) => {
      if (isCurrent() && editable) remember({ ...input, externalNumbers });
    },
    chooseNumbers: (inherit) => {
      if (!isCurrent() || !previousInput || !source || !original) return;
      remember({
        digest: source.digest,
        filename: original.filename,
        externalNumbers: inherit ? previousInput.externalNumbers : "",
        conflict: null,
      });
    },
    prepareNumberedCsv: () => {
      if (!isCurrent() || latestRead.current !== null || !editable || !mayPrepare) return;
      active.current = null;
      latestRead.current = null;
      prepareMutation.mutate({ fileBytes: source.fileBytes, input });
    },
    isPreparing: prepareMutation.isPending,
    prepareError: previousInput ? null : (prepareError ?? input?.conflict ?? null),
    openPreparedCsv: (fileName) => {
      if (!isCurrent() || state.status !== "idle") return;
      dispatch({ type: "select_file", filename: fileName });
      openCopy({ origin: "list", fileName });
    },
    exportPreparedCsv: (fileName) => {
      if (
        isCurrent() &&
        !(state.status === "preview" && latestRead.current !== null) &&
        !exportMutation.isPending &&
        (state.status === "idle" ||
          (state.status === "preview" && state.prepared?.fileName === fileName))
      )
        exportMutation.mutate(fileName);
    },
  };
}
