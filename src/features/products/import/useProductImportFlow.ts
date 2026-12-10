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
import type { ProductImportRecoverTo, ProductImportState } from "./types";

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

/** 上書きを選ばなかった重複行。書かない行で、確定を止める文がその行を名指せるように渡す（30 §4.9） */
export function buildProductImportSkippedRows(
  preview: ImportPreview,
  overwriteCodes: readonly string[],
): ImportRow[] {
  const overwriteSet = new Set(overwriteCodes);
  return preview.duplicate_rows
    .filter((row) => !overwriteSet.has(row.import_row.product_code))
    .map((row) => row.import_row);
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

  const prepareMutation = useMutation({
    mutationFn: async (args: { fileBytes: number[]; externalNumbers: string }) => {
      const prepared = await unwrapResult(
        commands.prepareInstoreCodeCsv(args.fileBytes, args.externalNumbers),
        { source: "commands", cmd: "prepare_instore_code_csv" },
      );
      const preview = await unwrapResult(commands.previewPreparedInstoreCsv(prepared.file_name), {
        source: "commands",
        cmd: "preview_prepared_instore_csv",
      });
      return { prepared, preview };
    },
    retry: 0,
    onSuccess: ({ prepared, preview }) => {
      setPrepareError(null);
      dispatch({ type: "select_file", filename: prepared.file_name });
      dispatch({
        type: "preview_succeeded",
        preview,
        prepared: { fileName: prepared.file_name, rowCount: prepared.row_count },
      });
    },
    onError: (error: unknown) => {
      setPrepareError(describeError(error));
    },
    // 成功でも失敗でも、この hook が持つ一覧を読み直す（写しは準備に成功したときだけ増える。
    // ほかの画面の query には効かないので D-052 の contract には載せない）
    onSettled: () => preparedCsvsQuery.refetch(),
  });

  const openPreparedMutation = useMutation({
    mutationFn: (fileName: string) =>
      unwrapResult(commands.previewPreparedInstoreCsv(fileName), {
        source: "commands",
        cmd: "preview_prepared_instore_csv",
      }),
    retry: 0,
    onSuccess: (preview, fileName) => {
      dispatch({ type: "preview_succeeded", preview, prepared: { fileName, rowCount: null } });
    },
    onError: (error: unknown) => {
      dispatch({
        type: "preview_failed",
        error: ensureInvokeError(error, "preview_prepared_instore_csv"),
      });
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
    mutationFn: (args: {
      targetRows: ImportRow[];
      overwriteCodes: string[];
      skippedRows: ImportRow[];
    }) =>
      unwrapResult(commands.commitImport(args.targetRows, args.overwriteCodes, args.skippedRows), {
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
      if (prepareMutation.isPending) return;
      if (file.size > CSV_IMPORT_FILE_SIZE_LIMIT) {
        toast.error("ファイルサイズが上限(20MB)を超えています");
        return;
      }
      const fileBytes = Array.from(file.bytes);
      fileBytesRef.current = fileBytes;
      setPrepareError(null);
      dispatch({ type: "select_file", filename: file.filename });
      previewMutation.mutate({ fileBytes });
    },
    [previewMutation, prepareMutation.isPending],
  );

  const toggleOverwrite = useCallback((productCode: string, checked: boolean) => {
    dispatch({ type: "toggle_overwrite", productCode, checked });
  }, []);

  const confirmImport = useCallback(() => {
    if (state.status !== "preview") return;
    const rows = buildProductImportTargetRows(state.preview, state.overwriteCodes);
    if (rows.length === 0) return;
    dispatch({ type: "commit_requested", targetRows: rows });
    commitMutation.mutate({
      targetRows: rows,
      overwriteCodes: state.overwriteCodes,
      skippedRows: buildProductImportSkippedRows(state.preview, state.overwriteCodes),
    });
  }, [state, commitMutation]);

  const dismissError = useCallback(() => {
    dispatch({ type: "dismiss_error" });
  }, []);

  const reset = useCallback(() => {
    dispatch({ type: "reset" });
  }, []);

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
    prepareNumberedCsv: (externalNumbers) => {
      if (fileBytesRef.current === null || prepareMutation.isPending) return;
      prepareMutation.mutate({ fileBytes: fileBytesRef.current, externalNumbers });
    },
    isPreparing: prepareMutation.isPending,
    prepareError,
    openPreparedCsv: (fileName) => {
      dispatch({ type: "select_file", filename: fileName });
      openPreparedMutation.mutate(fileName);
    },
    exportPreparedCsv: (fileName) => {
      if (!exportMutation.isPending) exportMutation.mutate(fileName);
    },
  };
}
