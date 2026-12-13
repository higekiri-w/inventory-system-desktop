import type { ProductImportAction, ProductImportState } from "./types";

function updateOverwriteCodes(codes: string[], productCode: string, checked: boolean): string[] {
  if (checked) {
    if (codes.includes(productCode)) return codes;
    return [...codes, productCode];
  }
  return codes.filter((code) => code !== productCode);
}

export function productImportReducer(
  state: ProductImportState,
  action: ProductImportAction,
): ProductImportState {
  if (action.type === "reset") {
    return { status: "idle" };
  }

  switch (state.status) {
    case "idle":
      if (action.type === "select_file") {
        return { status: "previewing", filename: action.filename };
      }
      return state;

    case "previewing":
      if (action.type === "select_file") return { status: "previewing", filename: action.filename };
      if (action.type === "preview_succeeded") {
        return {
          status: "preview",
          filename: state.filename,
          preview: action.preview,
          overwriteCodes: [],
          prepared: action.prepared,
        };
      }
      if (action.type === "preview_failed") {
        return {
          status: "error",
          error: action.error,
          previousState: state,
        };
      }
      return state;

    case "preview":
      if (action.type === "select_file") {
        return { status: "previewing", filename: action.filename };
      }
      if (state.prepared?.origin === "list") return state;
      if (action.type === "toggle_overwrite") {
        return {
          ...state,
          overwriteCodes: updateOverwriteCodes(
            state.overwriteCodes,
            action.productCode,
            action.checked,
          ),
        };
      }
      if (action.type === "commit_requested") {
        return {
          status: "committing",
          filename: state.filename,
          preview: state.preview,
          overwriteCodes: state.overwriteCodes,
          prepared: state.prepared,
          targetRows: action.targetRows,
        };
      }
      return state;

    case "committing":
      if (action.type === "commit_succeeded") {
        // UI-01c-D6/D11: 選ばなかった重複行は確定要求に含めないので、画面の選択から数える。
        return {
          status: "result",
          result: {
            ...action.result,
            skipped_count: state.preview.duplicate_rows.length - state.overwriteCodes.length,
          },
        };
      }
      if (action.type === "commit_failed") {
        return {
          status: "error",
          error: action.error,
          previousState: {
            status: "preview",
            filename: state.filename,
            preview: state.preview,
            overwriteCodes: state.overwriteCodes,
            prepared: state.prepared,
          },
        };
      }
      return state;

    case "result":
      return state;

    case "error":
      if (action.type === "dismiss_error") {
        if (state.previousState.status === "preview") {
          return state.previousState;
        }
        return { status: "idle" };
      }
      return state;
  }
}

export const PRODUCT_IMPORT_INITIAL_STATE: ProductImportState = { status: "idle" };
