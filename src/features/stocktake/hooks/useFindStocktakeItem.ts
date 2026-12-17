import { useMutation } from "@tanstack/react-query";

import { commands, type StocktakeItemQuery } from "@/lib/bindings";
import { unwrapResult } from "@/lib/invoke";

export interface FindStocktakeItemVariables {
  stocktakeId: number;
  /** 読んだ番号か、指定済みの商品キー（42 CMD-10。指定済みのキーは番号として引かない） */
  query: StocktakeItemQuery;
}

export function useFindStocktakeItem() {
  return useMutation({
    mutationFn: ({ stocktakeId, query }: FindStocktakeItemVariables) =>
      unwrapResult(commands.findStocktakeItem(stocktakeId, query), {
        source: "commands",
        cmd: "find_stocktake_item",
      }),
  });
}
