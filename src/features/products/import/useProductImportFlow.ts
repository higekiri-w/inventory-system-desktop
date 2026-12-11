import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { save } from "@tauri-apps/plugin-dialog";
import { useCallback, useMemo, useReducer, useRef, useState } from "react";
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
import { invalidateByContract, invalidationContract } from "@/lib/invalidation-contract";
import { CMD_ERROR_KIND, InvokeError, isInvokeError, unwrapResult } from "@/lib/invoke";
import { queryKeys } from "@/lib/query-keys";
import { PRODUCT_IMPORT_INITIAL_STATE, productImportReducer } from "./reducer";
import type { PreparedCsvView, ProductImportRecoverTo, ProductImportState } from "./types";

function ensureInvokeError(error: unknown, cmd: string): InvokeError {
  if (isInvokeError(error)) return error;
  return new InvokeError(
    {
      kind: CMD_ERROR_KIND.INTERNAL,
      message: error instanceof Error ? error.message : String(error),
      field: null,
      error_id: null,
      stocktake_recovery: null,
    },
    { source: "commands", cmd },
  );
}

function decideRecoverTo(error: InvokeError): ProductImportRecoverTo {
  if (error.cmdError.kind === CMD_ERROR_KIND.IMPORT_ERROR) return "idle";
  return "preview";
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
  selectFile: (file: PickedFile) => void;
  toggleOverwrite: (productCode: string, checked: boolean) => void;
  confirmImport: () => void;
  dismissError: () => void;
  reset: () => void;
  isPreviewing: boolean;
  isCommitting: boolean;
  /** 準備に成功した番号入りCSV（新しい順。60 §60.3） */
  preparedCsvs: PreparedInstoreCsvEntry[];
  listError: string | null;
  reloadList: () => void;
  isLoadingList: boolean;
  savedPreviewFailure: { file: PreparedCsvView; reason: string } | null;
  retrySavedPreview: () => void;
  /** 選んだ CSV と対象外行の外部番号から番号入りCSV を準備し、写しの読取り専用 preview を開く */
  prepareNumberedCsv: (externalNumbers: string) => void;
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
  // 準備は preview と同じ file を BIZ へ渡す（原本は変えない）
  const fileBytesRef = useRef<number[] | null>(null);
  const [prepareError, setPrepareError] = useState<string | null>(null);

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
    mutationFn: (file: PreparedCsvView) =>
      unwrapResult(commands.previewPreparedInstoreCsv(file.fileName), {
        source: "commands",
        cmd: "preview_prepared_instore_csv",
      }),
    retry: 0,
    onSuccess: (preview, file) => {
      dispatch({ type: "preview_succeeded", preview, prepared: file });
    },
  });

  const prepareMutation = useMutation({
    mutationFn: (args: { fileBytes: number[]; externalNumbers: string }) =>
      unwrapResult(commands.prepareInstoreCodeCsv(args.fileBytes, args.externalNumbers), {
        source: "commands",
        cmd: "prepare_instore_code_csv",
      }),
    retry: 0,
    onSuccess: (prepared) => {
      setPrepareError(null);
      dispatch({ type: "select_file", filename: prepared.file_name });
      openPreparedMutation.mutate({ fileName: prepared.file_name, rowCount: prepared.row_count });
    },
    onError: (error: unknown) => {
      setPrepareError(describeError(error));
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
    mutationFn: (args: { fileBytes: number[] }) =>
      unwrapResult(commands.previewImport(args.fileBytes), {
        source: "commands",
        cmd: "preview_import",
      }),
    retry: 0,
    onSuccess: (preview) => {
      dispatch({ type: "preview_succeeded", preview });
    },
    onError: (error: unknown) => {
      dispatch({ type: "preview_failed", error: ensureInvokeError(error, "preview_import") });
    },
  });

  const commitMutation = useMutation({
    mutationFn: (args: { targetRows: ImportRow[]; overwriteCodes: string[] }) =>
      unwrapResult(commands.commitImport(args.targetRows, args.overwriteCodes), {
        source: "commands",
        cmd: "commit_import",
      }),
    retry: 0,
    onSuccess: async (result) => {
      dispatch({ type: "commit_succeeded", result });
      toast.success("商品マスタをインポートしました", { id: "product-import-success" });
      await invalidateByContract(queryClient, invalidationContract.productImport());
    },
    onError: (error: unknown) => {
      const invokeError = ensureInvokeError(error, "commit_import");
      dispatch({
        type: "commit_failed",
        error: invokeError,
        recoverTo: decideRecoverTo(invokeError),
      });
    },
  });

  const targetRows = useMemo(() => {
    if (state.status !== "preview") return [];
    return buildProductImportTargetRows(state.preview, state.overwriteCodes);
  }, [state]);

  const selectFile = useCallback(
    (file: PickedFile) => {
      // 準備の応答は、押したときの file の写しを開く。その間に別の file を選ばせない
      if (prepareMutation.isPending || openPreparedMutation.isPending) return;
      if (file.size > CSV_IMPORT_FILE_SIZE_LIMIT) {
        toast.error("ファイルサイズが上限(20MB)を超えています");
        return;
      }
      const fileBytes = Array.from(file.bytes);
      fileBytesRef.current = fileBytes;
      setPrepareError(null);
      openPreparedMutation.reset();
      dispatch({ type: "select_file", filename: file.filename });
      previewMutation.mutate({ fileBytes });
    },
    [previewMutation, prepareMutation.isPending, openPreparedMutation],
  );

  const toggleOverwrite = useCallback((productCode: string, checked: boolean) => {
    dispatch({ type: "toggle_overwrite", productCode, checked });
  }, []);

  const confirmImport = useCallback(() => {
    if (state.status !== "preview") return;
    const rows = buildProductImportTargetRows(state.preview, state.overwriteCodes);
    if (rows.length === 0) return;
    dispatch({ type: "commit_requested", targetRows: rows });
    commitMutation.mutate({ targetRows: rows, overwriteCodes: state.overwriteCodes });
  }, [state, commitMutation]);

  const dismissError = useCallback(() => {
    dispatch({ type: "dismiss_error" });
  }, []);

  const reset = useCallback(() => {
    openPreparedMutation.reset();
    dispatch({ type: "reset" });
  }, [openPreparedMutation]);

  return {
    state,
    targetRows,
    selectFile,
    toggleOverwrite,
    confirmImport,
    dismissError,
    reset,
    isPreviewing: previewMutation.isPending || openPreparedMutation.isPending,
    isCommitting: commitMutation.isPending,
    preparedCsvs: preparedCsvsQuery.data ?? [],
    listError: preparedCsvsQuery.isError ? describeError(preparedCsvsQuery.error) : null,
    isLoadingList: preparedCsvsQuery.isFetching,
    reloadList: () => void preparedCsvsQuery.refetch(),
    savedPreviewFailure: openPreparedMutation.isError
      ? { file: openPreparedMutation.variables, reason: describeError(openPreparedMutation.error) }
      : null,
    retrySavedPreview: () => {
      if (openPreparedMutation.isError) {
        openPreparedMutation.mutate(openPreparedMutation.variables);
      }
    },
    prepareNumberedCsv: (externalNumbers) => {
      if (fileBytesRef.current === null || prepareMutation.isPending) return;
      prepareMutation.mutate({ fileBytes: fileBytesRef.current, externalNumbers });
    },
    isPreparing: prepareMutation.isPending,
    prepareError,
    openPreparedCsv: (fileName) => {
      dispatch({ type: "select_file", filename: fileName });
      openPreparedMutation.mutate({ fileName, rowCount: null });
    },
    exportPreparedCsv: (fileName) => {
      if (!exportMutation.isPending) exportMutation.mutate(fileName);
    },
  };
}
