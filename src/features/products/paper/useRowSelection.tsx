// src/features/products/paper/useRowSelection.tsx
//
// 50 §50.6（TD-1499・TD-1501・TD-1502）: 印刷する品を行で選ぶ部品。商品一覧の表と PLU書出しの未反映の一覧が使い、
// 選択は画面ごとに別々に持つ。選択は URL に持たない。商品一覧は商品修正へ移って戻っても残すので、画面の外の store に持つ。
// - 行を押すとその 1 品だけ、Ctrl を押しながらで 1 品ずつ足し外し、Shift を押しながらで起点の行から押した行までの範囲を、
//   同じ起点から前に Shift で作った範囲と置き換える（TD-1546。Ctrl で足した品・ほかのページの品・起点を作る前の品は残す）
// - 押したまま引っ張ると、なぞった行を選ぶ
// - キーボードは行で Space が足し外し、Shift と上下の矢印で範囲を広げる
// 起点は最後に普通に押した行・Ctrl で押した行・Space の行、起点の無いときに Shift で押した行。範囲は今の行の中だけで、
// ページ（番号・表示件数）が変わったら起点を消し（起点の行が新しいページに見えていても）、条件や並びの変更では
// 起点の行が今の行に無くなったら起点を消す。起点の無い Shift は押した行を足して起点にする。
// 選んだ行は aria-selected と、色に頼らない印（SelectionMark）で示す（EjReceiptsPage の行の選択の形）。

import { Check } from "lucide-react";
import {
  useEffect,
  useRef,
  useState,
  useSyncExternalStore,
  type KeyboardEvent,
  type MouseEvent,
  type ReactNode,
} from "react";

/** 行の中の操作の部品（「修正」など）を押しても選択を変えない */
const INTERACTIVE = "a, button, input, select, textarea";

export interface RowSelectionProps {
  "aria-selected": boolean;
  "data-state": "selected" | undefined;
  tabIndex: number;
  className: string;
  onMouseDown: (event: MouseEvent<HTMLTableRowElement>) => void;
  onMouseEnter: (event: MouseEvent<HTMLTableRowElement>) => void;
  onKeyDown: (event: KeyboardEvent<HTMLTableRowElement>) => void;
  onFocus: () => void;
}

/** 選んだキーの置き場。画面を離れても選択を残す画面は、module に 1 つ作って渡す */
export interface SelectionStore {
  get: () => readonly string[];
  set: (next: readonly string[]) => void;
  subscribe: (listener: () => void) => () => void;
}

export function createSelectionStore(): SelectionStore {
  let keys: readonly string[] = [];
  const listeners = new Set<() => void>();
  return {
    get: () => keys,
    set: (next) => {
      if (next === keys) return;
      keys = next;
      for (const listener of listeners) listener();
    },
    subscribe: (listener) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
  };
}

/**
 * 商品一覧の印刷する品の選択。ページ・検索の条件を変えても、商品修正から戻っても残し、
 * DB を入れ替える復元が成功したら消す（TD-1502、50 §50.6、68 UI-11b-D4）
 */
export const productListSelection = createSelectionStore();

export interface RowSelection {
  selectedKeys: readonly string[];
  isSelected: (key: string) => boolean;
  clear: () => void;
  rowProps: (key: string) => RowSelectionProps;
}

/**
 * `visibleKeys` は今見えている行のキー（並びのとおり）。読込み中で行が無いときは undefined にする。
 * `keepOnlyVisible` は全件を出す一覧（PLU書出しの未反映）で、一覧に無くなった品を選択から外す。
 * `store` を渡さなければ、選択は画面にいる間だけ持つ。`page` はページを分ける一覧の今のページ（番号と表示件数）で、
 * 変わったら起点を消す
 */
export function useRowSelection(
  visibleKeys: readonly string[] | undefined,
  {
    keepOnlyVisible = false,
    store,
    page,
  }: { keepOnlyVisible?: boolean; store?: SelectionStore; page?: string } = {},
): RowSelection {
  const [ownStore] = useState(() => store ?? createSelectionStore());
  const selected = useSyncExternalStore(ownStore.subscribe, ownStore.get);
  const setSelected = (update: (current: readonly string[]) => readonly string[]) => {
    ownStore.set(update(ownStore.get()));
  };
  const [anchor, setAnchor] = useState<string | null>(null);
  const [focusKey, setFocusKey] = useState<string | null>(null);
  const dragFrom = useRef<string | null>(null);
  /** 今の起点から最初に Shift で範囲を作る前の選択。Shift の範囲はこれに足して作り直す（起点を置き直したら空にする） */
  const shiftBase = useRef<readonly string[] | null>(null);
  const rows = visibleKeys ?? [];
  const rowsKey = visibleKeys?.join("\n");

  // 行の並びが変わったときだけ見直す（visibleKeys の配列は描くたびに作り直されるので、つないだ文字列で比べる）
  useEffect(() => {
    if (rowsKey === undefined) return;
    const keys = rowsKey.split("\n");
    setAnchor((current) => (current !== null && !keys.includes(current) ? null : current));
    if (keepOnlyVisible) {
      const current = ownStore.get();
      const kept = current.filter((key) => keys.includes(key));
      if (kept.length !== current.length) ownStore.set(kept);
    }
  }, [rowsKey, keepOnlyVisible, ownStore]);

  // 50 §50.6: ページを移ったら、起点の行が新しいページにあっても起点を消す（選択は残す）
  useEffect(() => {
    setAnchor(null);
  }, [page]);

  useEffect(() => {
    const end = () => {
      dragFrom.current = null;
    };
    window.addEventListener("mouseup", end);
    return () => {
      window.removeEventListener("mouseup", end);
    };
  }, []);

  const shown = keepOnlyVisible ? selected.filter((key) => rows.includes(key)) : selected;
  const liveAnchor = anchor !== null && rows.includes(anchor) ? anchor : null;
  const focusable = focusKey !== null && rows.includes(focusKey) ? focusKey : rows[0];

  const rangeOf = (from: string, to: string): string[] => {
    const a = rows.indexOf(from);
    const b = rows.indexOf(to);
    if (a < 0 || b < 0) return [to];
    return rows.slice(Math.min(a, b), Math.max(a, b) + 1);
  };
  const add = (keys: readonly string[]) => {
    setSelected((current) => [...current, ...keys.filter((key) => !current.includes(key))]);
  };
  const toggle = (key: string) => {
    setSelected((current) =>
      current.includes(key) ? current.filter((held) => held !== key) : [...current, key],
    );
  };
  const startAt = (key: string) => {
    shiftBase.current = null;
    setAnchor(key);
  };
  /** 起点 `from` から `key` までの範囲を、同じ起点から前に Shift で作った範囲と置き換える。ほかの選択は残す */
  const extendFrom = (from: string, key: string) => {
    setSelected((current) => {
      shiftBase.current ??= current;
      // 一覧の読み直しで外れた品は戻さない
      const kept = shiftBase.current.filter((held) => current.includes(held));
      return [...kept, ...rangeOf(from, key).filter((held) => !kept.includes(held))];
    });
  };

  const rowProps = (key: string): RowSelectionProps => {
    const isSelected = shown.includes(key);
    return {
      "aria-selected": isSelected,
      "data-state": isSelected ? "selected" : undefined,
      tabIndex: key === focusable ? 0 : -1,
      className:
        "cursor-pointer select-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none",
      onMouseDown: (event) => {
        if (event.button !== 0) return;
        if (event.target instanceof Element && event.target.closest(INTERACTIVE)) return;
        // 引っ張る間に文字を選ばない。フォーカスはここで行に置く
        event.preventDefault();
        event.currentTarget.focus();
        setFocusKey(key);
        if (event.ctrlKey || event.metaKey) {
          toggle(key);
          startAt(key);
        } else if (event.shiftKey) {
          if (liveAnchor === null) {
            // 起点の無いときは、押した行を足して起点にする
            add([key]);
            startAt(key);
          } else {
            extendFrom(liveAnchor, key);
          }
        } else {
          setSelected(() => [key]);
          startAt(key);
          dragFrom.current = key;
        }
      },
      onMouseEnter: (event) => {
        if (dragFrom.current === null) return;
        if ((event.buttons & 1) === 0) {
          dragFrom.current = null;
          return;
        }
        const from = dragFrom.current;
        setSelected(() => rangeOf(from, key));
      },
      onKeyDown: (event) => {
        if (event.target !== event.currentTarget) return;
        if (event.key === " ") {
          event.preventDefault();
          toggle(key);
          startAt(key);
          return;
        }
        const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
        if (step === 0) return;
        const nextIndex = rows.indexOf(key) + step;
        if (nextIndex < 0 || nextIndex >= rows.length) return;
        const next = rows[nextIndex];
        event.preventDefault();
        const sibling =
          step === 1
            ? event.currentTarget.nextElementSibling
            : event.currentTarget.previousElementSibling;
        if (sibling instanceof HTMLElement) sibling.focus();
        setFocusKey(next);
        if (event.shiftKey) {
          // 起点の無いときは、フォーカスのあった行を起点にする
          if (liveAnchor === null) startAt(key);
          extendFrom(liveAnchor ?? key, next);
        }
      },
      onFocus: () => {
        setFocusKey(key);
      },
    };
  };

  return {
    selectedKeys: shown,
    isSelected: (key) => shown.includes(key),
    clear: () => {
      setSelected(() => []);
      shiftBase.current = null;
      setAnchor(null);
    },
    rowProps,
  };
}

/** 選んだ行の、色に頼らない印（読み上げは行の aria-selected が担う） */
export function SelectionMark({ selected, children }: { selected: boolean; children: ReactNode }) {
  return (
    <span className="inline-flex items-center gap-1">
      <span className="inline-flex w-4 shrink-0 justify-center" aria-hidden="true">
        {selected && <Check data-testid="row-selected-mark" className="size-4" strokeWidth={3} />}
      </span>
      {children}
    </span>
  );
}
