import type { ProductStockUnit, ProductWithRelations } from "@/lib/bindings";

export interface ReceivingRow {
  rowId: string;
  autoNumbers: string[];
  productCode: string;
  productName: string;
  stockUnit: ProductStockUnit;
  quantity: string;
  costPrice: string;
}

export type ReceivingFormErrors = Partial<{
  receivingDate: string;
  slipDate: string;
  items: string;
  supplierId: string;
  note: string;
  rows: Record<string, string>;
}>;

export interface ReceivingFormValues {
  supplierId: number | null;
  receivingDate: string;
  /** 伝票の日付。null は直していない（届いた日と同じ。UI-02-D20） */
  slipDate: string | null;
  wholesalerId: number | null;
  note: string;
  rows: ReceivingRow[];
}

export type ProductCandidate = ProductWithRelations;
