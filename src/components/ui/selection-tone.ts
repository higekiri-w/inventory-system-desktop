// 現在地と選んだ所の見た目（DSR-21、黒の地に白い太字）。
// TanStack <Link> は元の class と activeProps の class をつなぐだけで merge しない。ring の色・枠の色・字の太さは
// 呼び出し側の共通の class に置かず、選んだ側（ここ）と選んでいない側に分けて置く。
// forced-color-adjust-none: 付けないと Chromium が文字の後ろにテーマの背景色の板を塗り、文字が読めなくなる。

/// メニューの現在地・SegmentedControl・日次と月次の切替・入庫の一覧のボタン用
export const SELECTION_TONE_ACTIVE =
  "border-foreground bg-foreground font-semibold text-background hover:bg-foreground hover:text-background focus-visible:border-ring focus-visible:ring-ring forced-color-adjust-none forced-colors:bg-[Highlight] forced-colors:text-[HighlightText] forced-colors:hover:bg-[Highlight] forced-colors:hover:text-[HighlightText]";

/// 在庫の状態のボタン（ToggleGroup の data-state="on"）用。focus ring は toggle.tsx の不透明な ring を使う
export const SELECTION_TONE_CHIP_ON =
  "data-[state=on]:border-foreground data-[state=on]:bg-foreground data-[state=on]:font-semibold data-[state=on]:text-background data-[state=on]:hover:bg-foreground data-[state=on]:hover:text-background data-[state=on]:forced-color-adjust-none data-[state=on]:forced-colors:bg-[Highlight] data-[state=on]:forced-colors:text-[HighlightText] data-[state=on]:forced-colors:hover:bg-[Highlight] data-[state=on]:forced-colors:hover:text-[HighlightText]";
