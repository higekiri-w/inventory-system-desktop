import { useBlocker } from "@tanstack/react-router";
import { useEffect, useState } from "react";

import { consumeMainNavScroll } from "@/lib/main-nav-scroll";
import { isBusyKind, useWindowCloseGuard } from "@/lib/window-close-guard";

export interface UnsavedChangesWarning {
  isBlocked: boolean;
  description?: string;
  waiting?: boolean;
  continueEditing: () => void;
  discardAndProceed: () => void;
}

function cancelNavigation(reset: () => void) {
  // onRendered は取り消した遷移では発火しないため、主ナビ marker をここで破棄する。
  consumeMainNavScroll();
  reset();
}

/// UI-USW-D1: feature-local な dirty 判定を TanStack Router の resolver 型 blocker と
/// beforeunload へ接続する。破棄確認の表示は共通 UnsavedChangesDialog が担う。
/// 同じ isDirty で native の window の close の止め（UI-USW-D5）も持つ（確認の窓は RootLayout の WindowCloseDialog）。
export function useUnsavedChangesWarning(
  isDirty: boolean,
  kind: "dirty" | "draft-saving" | "receipt-committing" | "draft-dirty" | "draft-unknown" = "dirty",
): UnsavedChangesWarning {
  const [blockedKind, setBlockedKind] = useState(kind);
  const blocker = useBlocker({
    shouldBlockFn: () => {
      if (isDirty && blockedKind !== kind) setBlockedKind(kind);
      return isDirty;
    },
    withResolver: true,
    enableBeforeUnload: () => isDirty,
  });
  useWindowCloseGuard(kind, isDirty);
  const waiting = isBusyKind(kind);
  const isBlocked = blocker.status === "blocked" && isDirty && kind === blockedKind;

  // 保存中に止めた移動を、保存完了後や失敗後の破棄確認に持ち越さない。
  useEffect(() => {
    if (blocker.status === "blocked" && !isBlocked) cancelNavigation(blocker.reset);
  }, [blocker, isBlocked]);

  return {
    isBlocked,
    waiting,
    description: waiting
      ? "処理が終わってから移動してください。"
      : kind === "draft-dirty"
        ? "移動すると、最後に保存した後の変更だけが失われます。"
        : kind === "draft-unknown"
          ? "保存結果を確認できません。最新の変更が残らない可能性があります。"
          : undefined,
    continueEditing: () => {
      if (isBlocked) cancelNavigation(blocker.reset);
    },
    discardAndProceed: () => {
      if (!waiting && isBlocked) blocker.proceed();
    },
  };
}
