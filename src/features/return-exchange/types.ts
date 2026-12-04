import type {
  ProductStockUnit,
  ProductWithRelations,
  ReturnDirection,
  ReturnExchangeType,
} from "@/lib/bindings";
import type { PickedFile } from "@/components/FilePicker";

export type { ReturnDirection, ReturnExchangeType };

export interface ReturnExchangeRow {
  productCode: string;
  productName: string;
  departmentName: string;
  stockUnit: ProductStockUnit;
  currentStockQuantity: number;
  direction: ReturnDirection;
  quantity: string;
  // UI-03-D25: その行をレジで読んだか。null は未選択（新しい行と方向を変えた行。既定を置かない）
  registerProcessed: boolean | null;
}

export type ReturnExchangeFormErrors = Partial<{
  returnDate: string;
  returnType: string;
  items: string;
  receipt: string;
  rows: Record<string, string>;
  // UI-03-D25: 答えていない行（数量の error と別の map。鍵は rows と同じ）
  rowAnswers: Record<string, string>;
}>;

export interface ReturnExchangeFormValues {
  returnDate: string;
  returnType: ReturnExchangeType;
  note: string;
  rows: ReturnExchangeRow[];
}

export interface ReceiptImageState {
  file: PickedFile;
  previewUrl: string;
  extension: string;
  savedReceiptPath: string | null;
}

export type ProductCandidate = ProductWithRelations;
