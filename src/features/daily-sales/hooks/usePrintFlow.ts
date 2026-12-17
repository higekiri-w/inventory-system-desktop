// src/features/daily-sales/hooks/usePrintFlow.ts
//
// 紙を刷る手順（日報の紙 UI-09a-D17、店内コードの表とラベル 67 §67.12a）。押すたびに読み直し、
// 読み直した値で紙を描き、DOM に出た後で window.print() を 1 回呼ぶ。
// - 読み直しを待つ間は、もう一度押しても受けない
// - 読み直しを待つ間に画面を離れたら、結果を採らず刷らない
// - 読み直しが null（失敗・刷る物なし）なら刷らない。前の紙は印刷の間だけ描くので残らない
// - 紙を描く前に Ctrl+P の案内を消す印を立て、印刷の後・画面を離れたとき・window.print() が throw したときに外す（UI-09a-D18）
// 設計: docs/function-design/56-ui-daily-sales.md UI-09a-D17・D18、67 §67.12a

import { useEffect, useRef, useState } from "react";

import { markSheetPrinting } from "../components/PrintUnsupportedNotice";

export interface PrintFlow<T> {
  /// 印刷の間だけ値がある。呼出し側はこの値で紙を描く
  printing: T | null;
  /// 読み直しを待っている
  isLoading: boolean;
  /// 押したときに呼ぶ。`load` は押した時点の値で読み直し、刷る物を返す（刷らないなら null）
  print: (load: () => Promise<T | null>) => Promise<void>;
}

export function usePrintFlow<T>(): PrintFlow<T> {
  const [printing, setPrinting] = useState<T | null>(null);
  const [isLoading, setIsLoading] = useState(false);
  const loading = useRef(false);
  const mounted = useRef(false);
  const endSheet = useRef<(() => void) | null>(null);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      endSheet.current?.();
    };
  }, []);

  useEffect(() => {
    if (printing === null) return;
    try {
      window.print();
    } finally {
      setPrinting(null);
      endSheet.current?.();
      endSheet.current = null;
    }
  }, [printing]);

  const print = async (load: () => Promise<T | null>) => {
    if (loading.current) return;
    loading.current = true;
    setIsLoading(true);
    let next: T | null = null;
    try {
      next = await load();
    } finally {
      loading.current = false;
      if (mounted.current) setIsLoading(false);
    }
    if (!mounted.current || next === null) return;
    endSheet.current = markSheetPrinting();
    setPrinting(next);
  };

  return { printing, isLoading, print };
}
