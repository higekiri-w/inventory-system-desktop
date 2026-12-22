// src/components/patterns/WorkFrame.tsx
//
// 一覧と選んだ 1 件を同時に見る画面の枠（81 の UI-06d-D9）。上に画面の名と絞り込み、左に一覧、右に選んだ 1 件、
// 下に件数や結果の文を置く。左と右は別々に動く。窓の高さが足りないときは、上と下の帯も含めて画面全体が動く。
// 左の箱の印は data-list-scroll-container だけにする（scrollPageToTop とメニューからの入り直しが先頭へ戻す）。
// data-scroll-restoration-id を足すと router が位置を復元し、選んだ行を見える所に出す処理（UI-06d-D7）と争う。
// 設計: docs/function-design/59-ui-shared-patterns.md §59.1

import type { ReactNode } from "react";

export interface WorkFrameProps {
  /** 画面の名。h1 になる */
  title: string;
  /** 画面の名の下に置く絞り込み */
  filters: ReactNode;
  /** 左の箱。窓が狭いときは、この箱の中だけが横にも動く */
  list: ReactNode;
  /** 右の箱の、読み上げの名（何の 1 件かは画面が決める） */
  detailLabel: string;
  /** 右の箱。幅は変わらない */
  detail: ReactNode;
  /** 下の帯の文。role="status" で読まれる */
  status: ReactNode;
}

export function WorkFrame({ title, filters, list, detailLabel, detail, status }: WorkFrameProps) {
  return (
    <div className="flex h-full flex-col">
      <header className="shrink-0 space-y-3 border-b px-6 py-4">
        <h1 className="text-2xl font-semibold">{title}</h1>
        {filters}
      </header>
      {/* 表示を大きくして上の帯が折り返しても、真ん中の高さは残す（足りない分は <main> が動く） */}
      <div className="flex min-h-60 flex-1">
        {/* 表の部品が持つ横 scroll の箱を外し、列見出しをこの箱の上端に留める。scroll-pt は列見出しの高さ */}
        <div
          data-list-scroll-container
          className="min-w-0 flex-1 scroll-pt-10 overflow-auto [&_[data-slot=table-container]]:overflow-visible [&_thead_th]:sticky [&_thead_th]:top-0 [&_thead_th]:z-10 [&_thead_th]:bg-list-head"
        >
          {list}
        </div>
        <section
          aria-label={detailLabel}
          className="w-80 shrink-0 overflow-y-auto border-l bg-card p-4"
        >
          {detail}
        </section>
      </div>
      <div role="status" className="shrink-0 border-t px-6 py-2">
        {status}
      </div>
    </div>
  );
}
