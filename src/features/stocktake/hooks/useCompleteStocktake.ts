import { useMutation } from "@tanstack/react-query";

import { commands, type NextYearChoice } from "@/lib/bindings";
import { unwrapResult } from "@/lib/invoke";

export interface CompleteStocktakeVariables {
  stocktakeId: number;
  /** 基準日（D-167。この日の終わりの在庫で評価する） */
  baseDate: string;
  /** 登録日が基準日より後の初期在庫の選択（商品コード → true = 評価に入れる、false = 外す。TD-934） */
  initialStockChoices: Record<string, boolean>;
  /** 確認の窓で見せた翌年の候補の全部と「年内の仕入れ」の選択（D-178） */
  nextYearChoices: NextYearChoice[];
  /** 確認の窓で名指した、問屋を選んでいない入庫の id */
  nextYearUnassignedIds: number[];
  /** 確認の窓で見せた、年内の境のある問屋の有無 */
  nextYearCutoffExists: boolean;
}

export function useCompleteStocktake() {
  return useMutation({
    mutationFn: (v: CompleteStocktakeVariables) =>
      unwrapResult(
        commands.completeStocktake(
          v.stocktakeId,
          v.baseDate,
          v.initialStockChoices,
          v.nextYearChoices,
          v.nextYearUnassignedIds,
          v.nextYearCutoffExists,
        ),
        { source: "commands", cmd: "complete_stocktake" },
      ),
  });
}
