import { TriangleAlert } from "lucide-react";
import { useRef } from "react";

import type { UnsavedChangesWarning } from "@/hooks/useUnsavedChangesWarning";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogMedia,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { getWindowCloseDialogKind } from "@/lib/window-close-guard";

interface ReceivingLeaveDialogProps {
  open: boolean;
  saving: boolean;
  description?: string;
  onSave: (() => void) | null;
  onContinue: () => void;
  onDiscard: (() => void) | null;
}

export function ReceivingLeaveDialog({
  open,
  saving,
  description,
  onSave,
  onContinue,
  onDiscard,
}: ReceivingLeaveDialogProps) {
  const cancel = useRef<HTMLButtonElement>(null);
  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!next && !saving && getWindowCloseDialogKind() === null) onContinue();
      }}
    >
      <DialogContent
        showCloseButton={false}
        onOpenAutoFocus={(event) => {
          event.preventDefault();
          cancel.current?.focus();
        }}
        onEscapeKeyDown={(event) => {
          if (saving) event.preventDefault();
        }}
        onPointerDownOutside={(event) => {
          if (saving) event.preventDefault();
        }}
      >
        <DialogHeader aria-live="polite">
          <DialogTitle>
            {saving
              ? "下書きを保存しています"
              : onDiscard
                ? "編集内容が保存されていません"
                : "下書きの保存結果を確認できません"}
          </DialogTitle>
          <DialogDescription>
            {saving
              ? "保存に成功すると移動します。"
              : (description ?? "破棄して移動すると、入力した内容がすべて失われます。")}
          </DialogDescription>
        </DialogHeader>
        <DialogFooter>
          {onSave && (
            <Button variant="secondary" disabled={saving} onClick={onSave}>
              保存して移動
            </Button>
          )}
          <Button ref={cancel} variant="outline" disabled={saving} onClick={onContinue}>
            編集を続ける
          </Button>
          {onDiscard && (
            <Button variant="destructive" disabled={saving} onClick={onDiscard}>
              破棄して移動
            </Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function UnsavedChangesDialog({ warning }: { warning: UnsavedChangesWarning }) {
  if (warning.receiving) {
    return (
      <ReceivingLeaveDialog
        open={warning.isBlocked}
        saving={warning.receiving.saving}
        description={warning.description}
        onSave={warning.receiving.saveAndProceed}
        onContinue={warning.continueEditing}
        onDiscard={warning.receiving.unknown ? null : warning.discardAndProceed}
      />
    );
  }
  return (
    <AlertDialog open={warning.isBlocked}>
      {/* DSR-20 硬化条件 (b): 未保存内容を破棄するか継続するかを明示選択させる。
          外側クリックは Radix AlertDialog primitive 既定で非 dismiss（handler 非提供）。 */}
      <AlertDialogContent
        onEscapeKeyDown={(event) => {
          event.preventDefault();
        }}
      >
        <AlertDialogHeader>
          <AlertDialogMedia>
            <TriangleAlert aria-hidden="true" />
          </AlertDialogMedia>
          <AlertDialogTitle>
            {warning.waiting ? "保存処理の途中です" : "編集内容が保存されていません"}
          </AlertDialogTitle>
          <AlertDialogDescription>
            {warning.description ?? "このまま移動すると、入力した内容は破棄されます。"}
          </AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel onClick={warning.continueEditing}>
            {warning.waiting ? "待つ" : "編集を続ける"}
          </AlertDialogCancel>
          {!warning.waiting && (
            <AlertDialogAction variant="destructive" onClick={warning.discardAndProceed}>
              破棄して移動
            </AlertDialogAction>
          )}
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
