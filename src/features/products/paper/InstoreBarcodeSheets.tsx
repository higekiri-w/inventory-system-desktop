// src/features/products/paper/InstoreBarcodeSheets.tsx
//
// 67 §67.12a: 店内コードの表（A4 の縦。globals.css の今の @page）とラベル（名前つきの @page `label-sheet`、余白 0）。
// 画面には出さず印刷のときだけ出す（hidden print:block、UI-09a-D18）。表もラベルも品名・人が読める番号・
// 同じ番号の EAN-13 のバーを持ち、バーと番号の文字は encodeEan13 の 1 つの関数から作る。色は使わない。

import { createPortal } from "react-dom";

import type { InstoreBarcodeVerified } from "@/lib/bindings";

import { EAN13_TOTAL_MODULES, QUIET_LEFT, encodeEan13 } from "./ean13";
import { placeLabels, type LabelPaper } from "./label-papers";

/** 表のバーの module の幅（GS1 の目標 0.330 mm） */
export const TABLE_MODULE_MM = 0.33;

/** 1 の続く所ごとに 1 本の rect。x と幅は module の単位（左の空きの分だけずらす） */
function bars(modules: string): { x: number; width: number }[] {
  const runs: { x: number; width: number }[] = [];
  for (const match of modules.matchAll(/1+/g)) {
    runs.push({ x: QUIET_LEFT + match.index, width: match[0].length });
  }
  return runs;
}

export function Ean13Barcode({
  code,
  moduleMm,
  heightMm,
}: {
  code: string;
  moduleMm: number;
  heightMm: number;
}) {
  const { modules } = encodeEan13(code);
  return (
    <svg
      role="img"
      aria-label={`バーコード ${code}`}
      data-testid="ean13-barcode"
      viewBox={`0 0 ${String(EAN13_TOTAL_MODULES)} 1`}
      preserveAspectRatio="none"
      shapeRendering="crispEdges"
      width={`${(EAN13_TOTAL_MODULES * moduleMm).toFixed(3)}mm`}
      height={`${String(heightMm)}mm`}
      className="block"
    >
      {bars(modules).map((bar) => (
        <rect key={bar.x} x={bar.x} y={0} width={bar.width} height={1} fill="#000" />
      ))}
    </svg>
  );
}

/** 表（1 品 1 行）。並びは BIZ の並び（元JAN の仲間ごと）のまま */
export function InstoreCodeTableSheet({ items }: { items: InstoreBarcodeVerified[] }) {
  return createPortal(
    <div
      data-testid="instore-code-table-sheet"
      className="hidden bg-white text-[10pt] text-black print:block"
    >
      <h1 className="mb-2 text-[11pt] font-bold">店内コードの表</h1>
      <table className="w-full border-collapse">
        <thead>
          <tr>
            <th className="border border-black px-2 py-1 text-left">品名</th>
            <th className="border border-black px-2 py-1 text-left">店内コード</th>
            <th className="border border-black px-2 py-1 text-left">バーコード</th>
          </tr>
        </thead>
        <tbody>
          {items.map((item) => (
            <tr key={item.product_code} className="break-inside-avoid">
              <td className="border border-black px-2 py-1">{item.name}</td>
              <td className="border border-black px-2 py-1 font-mono tabular-nums">
                {encodeEan13(item.instore_code).text}
              </td>
              <td className="border border-black px-2 py-2">
                <Ean13Barcode code={item.instore_code} moduleMm={TABLE_MODULE_MM} heightMm={12} />
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>,
    document.body,
  );
}

/** ラベル（照合できた 1 品ごとに 1 片）。紙ごとに A4 の 1 枚を描き、片を紙の左上からの mm で置く */
export function InstoreLabelSheet({
  items,
  paper,
  startFace,
}: {
  items: InstoreBarcodeVerified[];
  paper: LabelPaper;
  startFace: number;
}) {
  const places = placeLabels(items.length, paper, startFace);
  const sheets = Math.max(0, ...places.map((place) => place.sheet));
  const barHeightMm = paper.withName ? 9 : 4.6;
  return createPortal(
    <div data-testid="instore-label-sheet" className="label-sheet hidden text-black print:block">
      {Array.from({ length: sheets }, (_, sheetIndex) => (
        <div
          key={sheetIndex}
          data-testid="label-paper-page"
          className="label-page relative overflow-hidden bg-white"
        >
          {items.map((item, index) => {
            const place = places[index];
            if (place.sheet !== sheetIndex + 1) return null;
            return (
              <div
                key={item.product_code}
                data-testid="label-piece"
                data-face={place.face}
                className="absolute flex flex-col items-center justify-center overflow-hidden"
                style={{
                  left: `${String(place.xMm)}mm`,
                  top: `${String(place.yMm)}mm`,
                  width: `${String(paper.widthMm)}mm`,
                  height: `${String(paper.heightMm)}mm`,
                }}
              >
                {paper.withName && (
                  <div className="w-full truncate px-1 text-center text-[9pt] leading-tight">
                    {item.name}
                  </div>
                )}
                <Ean13Barcode
                  code={item.instore_code}
                  moduleMm={paper.moduleMm}
                  heightMm={barHeightMm}
                />
                <div
                  className={`font-mono leading-none tabular-nums ${paper.withName ? "text-[9pt]" : "text-[5pt]"}`}
                >
                  {encodeEan13(item.instore_code).text}
                </div>
              </div>
            );
          })}
        </div>
      ))}
    </div>,
    document.body,
  );
}
