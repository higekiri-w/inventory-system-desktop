// UI-03-D25 の文言（63）。返品・交換の画面（入力・保存結果）と記録の詳細が同じ語で出す

/** 行の答え（その行をレジで読んだか）。null は未選択の行の値で、保存結果・詳細には出ない */
export function formatRegisterProcessed(value: boolean | null): string {
  if (value === null) return "—";
  return value ? "読んだ" : "読んでいない";
}

/** 行の在庫をこの保存で動かしたか */
export function formatStockEffect(appliedOnSave: boolean): string {
  return appliedOnSave ? "この保存で反映" : "取込みで反映";
}
