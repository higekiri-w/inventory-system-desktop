// src/features/products/components/JanCandidatesDialog.tsx
//
// UI-01b-D26: 新規登録で入れた元JAN と同じ元JAN の商品があるときの確認（D-188）。
// 候補は商品名と商品コードで示す。同じ商品ならその商品を開き、別の商品なら追加を確認する。
// shadcn AlertDialog を使用（先例: DiscontinueConfirmDialog の UI-01b-D13）。
// 設計: docs/function-design/51-ui-product-form.md UI-01b-D26 / §7.5 Create 5

import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import type { JanCandidate } from "@/lib/bindings";

const SAME_PRODUCT_TEXT =
  "同じ商品なら、下の一覧の「この商品を開く」を押してください（いま入力した内容は登録されません）。";
const OTHER_PRODUCT_TEXT =
  "色やサイズの違う別の商品なら「別の商品として追加する」を押してください。レジで見分けられるように、この商品と、下の一覧のうち店内コードがまだ無い商品に、店内コードを付けます。";

export interface JanCandidatesDialogProps {
  /** BIZ が返した同じ元JAN の商品（書込みロックの下で引いた今の候補）。null は閉じた状態 */
  candidates: JanCandidate[] | null;
  isPending: boolean;
  /** 同じ商品として選んだ候補を開く */
  onOpenProduct: (productCode: string) => void;
  /** 表示した候補を確認したうえで、別の商品として追加する */
  onConfirm: () => void;
  onCancel: () => void;
}

/// 閉じる経路は onConfirm の後の parent と onCancel（戻る / Esc）。
/// 送り直しの間は閉じない（送った結果を parent が受けて閉じる）。
export function JanCandidatesDialog({
  candidates,
  isPending,
  onOpenProduct,
  onConfirm,
  onCancel,
}: JanCandidatesDialogProps) {
  return (
    <AlertDialog
      open={candidates !== null}
      onOpenChange={(next) => {
        if (!next && !isPending) onCancel();
      }}
    >
      {/* 候補は省略せず並べるので、高さを viewport の中に収め、一覧だけを scroll し、
          題と button は scroll の外に固定する（先例: SupplierPickerDialog）。
          一覧の箱は名前の付いた scroll の region（中の button で Tab が入る） */}
      <AlertDialogContent className="flex max-h-[90vh] flex-col">
        <AlertDialogHeader className="flex min-h-0 flex-col">
          <AlertDialogTitle>同じJANコードの商品が登録されています</AlertDialogTitle>
          <AlertDialogDescription asChild>
            <div className="flex min-h-0 flex-col gap-2">
              <p>{SAME_PRODUCT_TEXT}</p>
              <p>{OTHER_PRODUCT_TEXT}</p>
              <ul
                aria-label="同じJANコードの商品"
                className="min-h-0 space-y-2 overflow-y-auto rounded-md border border-input p-2"
              >
                {(candidates ?? []).map((candidate) => (
                  <li
                    key={candidate.product_code}
                    className="flex items-center justify-between gap-3"
                  >
                    <span className="text-foreground">
                      {candidate.name}
                      <span className="ml-2 text-sm text-muted-foreground">
                        商品コード: {candidate.product_code}
                      </span>
                    </span>
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      disabled={isPending}
                      aria-label={`この商品を開く: ${candidate.name}（${candidate.product_code}）`}
                      onClick={() => {
                        onOpenProduct(candidate.product_code);
                      }}
                    >
                      この商品を開く
                    </Button>
                  </li>
                ))}
              </ul>
            </div>
          </AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel disabled={isPending} onClick={onCancel}>
            戻る
          </AlertDialogCancel>
          <AlertDialogAction
            disabled={isPending}
            onClick={(event) => {
              // 送り直しの結果が出るまでダイアログを開いたままにする（Radix の自動の close を止める）
              event.preventDefault();
              onConfirm();
            }}
          >
            別の商品として追加する
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
