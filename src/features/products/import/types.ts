import type { ImportPreview, ImportRow, ProductImportResult } from "@/lib/bindings";
import type { InvokeError } from "@/lib/invoke";

/** UI-01c-D20: 一覧の写しには準備時の照合情報がない。 */
export type PreparedCsvView =
  | { origin: "list"; fileName: string }
  | {
      origin: "current";
      fileName: string;
      rowCount: number;
      sha256: string;
      externalNumbers: string;
    };

export type ProductImportState =
  | { status: "idle" }
  | { status: "previewing"; filename: string }
  | {
      status: "preview";
      filename: string;
      preview: ImportPreview;
      overwriteCodes: string[];
      prepared?: PreparedCsvView;
    }
  | {
      status: "committing";
      filename: string;
      preview: ImportPreview;
      overwriteCodes: string[];
      prepared?: PreparedCsvView;
      targetRows: ImportRow[];
    }
  | { status: "result"; result: ProductImportResult }
  | {
      status: "error";
      error: InvokeError;
      previousState: ProductImportState;
    };

export type ProductImportAction =
  | { type: "select_file"; filename: string }
  | { type: "preview_succeeded"; preview: ImportPreview; prepared?: PreparedCsvView }
  | { type: "preview_failed"; error: InvokeError }
  | { type: "toggle_overwrite"; productCode: string; checked: boolean }
  | { type: "commit_requested"; targetRows: ImportRow[] }
  | { type: "commit_succeeded"; result: ProductImportResult }
  | { type: "commit_failed"; error: InvokeError }
  | { type: "dismiss_error" }
  | { type: "reset" };
