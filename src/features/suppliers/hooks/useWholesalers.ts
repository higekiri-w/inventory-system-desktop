import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { commands } from "@/lib/bindings";
import { invalidateByContract, invalidationContract } from "@/lib/invalidation-contract";
import { unwrapResult } from "@/lib/invoke";
import { queryKeys } from "@/lib/query-keys";

/** 問屋の一覧（取引先の管理の問屋の節と、入庫の画面の問屋の欄。78 §78.7a、D-178） */
export function useWholesalers() {
  return useQuery({
    queryKey: queryKeys.wholesalers(),
    queryFn: () =>
      unwrapResult(commands.listWholesalers(), {
        source: "commands",
        cmd: "list_wholesalers",
      }),
    staleTime: 0,
    gcTime: 5 * 60_000,
    retry: 1,
  });
}

/** 問屋の追加（`wholesalerId` なし）と変更。年内の境が空なら null（境なし）を送る */
export function useSaveWholesaler() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({
      wholesalerId,
      name,
      yearEndCutoff,
    }: {
      wholesalerId?: number;
      name: string;
      yearEndCutoff: string;
    }) => {
      const cutoff = yearEndCutoff.trim() === "" ? null : yearEndCutoff.trim();
      return wholesalerId === undefined
        ? unwrapResult(commands.createWholesaler(name, cutoff), {
            source: "commands",
            cmd: "create_wholesaler",
          })
        : unwrapResult(commands.updateWholesaler(wholesalerId, name, cutoff), {
            source: "commands",
            cmd: "update_wholesaler",
          });
    },
    onSuccess: async () => {
      await invalidateByContract(queryClient, invalidationContract.wholesalerSave());
    },
  });
}
