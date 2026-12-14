import { useBlocker } from "@tanstack/react-router";
import { useCallback, useEffect, useRef, useState } from "react";

import { consumeMainNavScroll, markMainNavScroll } from "@/lib/main-nav-scroll";
import { isBusyKind, useWindowCloseGuard } from "@/lib/window-close-guard";

export interface UnsavedChangesWarning {
  isBlocked: boolean;
  description?: string;
  waiting?: boolean;
  receiving?: { saving: boolean; saveAndProceed: (() => void) | null; unknown: boolean };
  continueEditing: () => void;
  discardAndProceed: () => void;
}

/// UI-USW-D1: feature-local な dirty 判定を TanStack Router の resolver 型 blocker と
/// beforeunload へ接続する。破棄確認の表示は共通 UnsavedChangesDialog が担う。
/// 同じ isDirty で native の window の close の止め（UI-USW-D5）も持つ（確認の窓は RootLayout の WindowCloseDialog）。
export function useUnsavedChangesWarning(
  isDirty: boolean,
  kind: "dirty" | "draft-saving" | "receipt-committing" | "draft-dirty" | "draft-unknown" = "dirty",
  receiving?: { save: (() => Promise<void>) | null },
): UnsavedChangesWarning {
  const [blockedKind, setBlockedKind] = useState(kind);
  const [saving, setSaving] = useState(false);
  const pending = useRef<{ scroll: string | undefined; saving: boolean } | null>(null);
  // withResolver は後続の移動で最初の resolver を上書きする。入庫だけ先に重複を止める。
  useBlocker({
    disabled: !receiving,
    enableBeforeUnload: false,
    shouldBlockFn: () => {
      if (pending.current) {
        consumeMainNavScroll();
        return true;
      }
      if (isDirty) pending.current = { scroll: consumeMainNavScroll(), saving: false };
      return false;
    },
  });
  const blocker = useBlocker({
    shouldBlockFn: () => {
      if (isDirty && blockedKind !== kind) setBlockedKind(kind);
      return isDirty;
    },
    withResolver: true,
    enableBeforeUnload: () => isDirty || saving,
  });
  useWindowCloseGuard(saving ? "draft-saving" : kind, isDirty || saving);
  const waiting = !saving && isBusyKind(kind);
  const isBlocked = blocker.status === "blocked" && (saving || (isDirty && kind === blockedKind));
  const unknown = kind === "draft-unknown";

  const finish = useCallback(
    (proceed: boolean) => {
      if (blocker.status !== "blocked") return;
      const target = pending.current;
      pending.current = null;
      if (proceed) {
        if (target?.scroll) markMainNavScroll(target.scroll);
        blocker.proceed();
      } else {
        // onRendered は取り消した遷移では発火しないため、主ナビ marker をここで破棄する。
        consumeMainNavScroll();
        blocker.reset();
      }
    },
    [blocker],
  );

  // 通常の保存中に止めた移動を、保存完了後や失敗後の破棄確認に持ち越さない。
  useEffect(() => {
    if (!isBlocked && (!receiving || pending.current)) finish(false);
  }, [finish, isBlocked, receiving]);

  async function saveAndProceed() {
    const target = pending.current;
    if (!isBlocked || !target || target.saving || !receiving?.save || waiting || unknown) return;
    target.saving = true;
    setSaving(true);
    try {
      await receiving.save();
    } catch {
      // 失敗の案内は入力を保持している入庫画面が表示する。
      finish(false);
      return;
    } finally {
      setSaving(false);
    }
    finish(true);
  }

  let description: string | undefined;
  if (waiting) description = "処理が終わってから移動してください。";
  else if (kind === "draft-dirty")
    description = "破棄して移動すると、最後に保存した後の変更だけが失われます。";
  else if (unknown)
    description = receiving
      ? "入力に戻り、「下書きの保存を再試行」を押してください。"
      : "保存結果を確認できません。最新の変更が残らない可能性があります。";

  return {
    isBlocked,
    waiting,
    description,
    receiving:
      receiving && !waiting
        ? {
            saving,
            saveAndProceed: receiving.save && !unknown ? () => void saveAndProceed() : null,
            unknown,
          }
        : undefined,
    continueEditing: () => {
      if (isBlocked && !pending.current?.saving) finish(false);
    },
    discardAndProceed: () => {
      if (!waiting && isBlocked && !pending.current?.saving && !(receiving && unknown))
        finish(true);
    },
  };
}
