// src/features/daily-sales/components/PrintUnsupportedNotice.tsx
//
// UI-09a-D18 Ctrl+P の案内。印刷では #root を隠す（globals.css）ので、紙を描かずに印刷すると
// 白紙になる。理由と直し方を印刷の紙に 1 行で出す（D-127）。#root の外（document.body の直下）へ portal で描き、
// 画面には出さず印刷のときだけ出す（hidden print:block）。紙（日報、店内コードの表とラベル）を描いている間は描かない。
// 設計: docs/function-design/56-ui-daily-sales.md UI-09a-D18

import { useSyncExternalStore } from "react";
import { createPortal } from "react-dom";

/// 描いている紙の印。紙ごとに 1 つで、1 つでもあれば案内を描かない
const printingSheets = new Set<symbol>();
const listeners = new Set<() => void>();

function notify() {
  for (const listener of listeners) listener();
}

/// 紙を描く前に呼び、印刷の後か画面を離れるときに返り値を呼ぶ。同じ紙の終わりは 2 度呼んでも 1 度だけ減る
export function markSheetPrinting(): () => void {
  const sheet = Symbol("printing-sheet");
  printingSheets.add(sheet);
  notify();
  return () => {
    if (printingSheets.delete(sheet)) notify();
  };
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

function getSnapshot() {
  return printingSheets.size > 0;
}

export function PrintUnsupportedNotice() {
  const printing = useSyncExternalStore(subscribe, getSnapshot);
  if (printing) return null;
  return createPortal(
    <p className="hidden p-4 text-[11pt] text-black print:block">
      この画面の印刷には対応していません。日報は日次売上の画面の「日報を印刷」から、店内コードの表とラベルは商品検索・一覧の画面から印刷してください。
    </p>,
    document.body,
  );
}
