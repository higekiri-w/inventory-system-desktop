import { useMutation } from "@tanstack/react-query";

import { commands } from "@/lib/bindings";
import { unwrapResult } from "@/lib/invoke";

export interface CompleteStocktakeVariables {
  stocktakeId: number;
  /** 基準日（D-167。この日の終わりの在庫で評価する） */
  baseDate: string;
  /** 登録日が基準日より後の初期在庫の選択（商品コード → true = 評価に入れる、false = 外す。TD-934） */
  initialStockChoices: Record<string, boolean>;
}

export function useCompleteStocktake() {
  return useMutation({
    mutationFn: ({ stocktakeId, baseDate, initialStockChoices }: CompleteStocktakeVariables) =>
      unwrapResult(commands.completeStocktake(stocktakeId, baseDate, initialStockChoices), {
        source: "commands",
        cmd: "complete_stocktake",
      }),
  });
}
