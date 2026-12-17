// src/features/products/paper/label-papers.ts
//
// 67 §67.12a: 店のラベルの 2 つの用紙（TD-1514・TD-1517）。値はメーカーの書式図（F65A4-1・F200A4-1）から取った。
// 面は左上を 1 とし、左から右へ、段を上から下へ数える。

export type LabelPaperId = "60265" | "31297";

export interface LabelPaper {
  id: LabelPaperId;
  label: string;
  columns: number;
  rows: number;
  widthMm: number;
  heightMm: number;
  topMm: number;
  leftMm: number;
  columnGapMm: number;
  rowGapMm: number;
  /** 1 片に品名を描くか（31297 は試し刷りの候補で、品名を描かない。S4 の 4） */
  withName: boolean;
  /** バーの module の幅（mm）。60265 は GS1 の最小 0.264 mm 以上 */
  moduleMm: number;
}

export const LABEL_PAPERS: readonly LabelPaper[] = [
  {
    id: "60265",
    label: "60265（65 面）",
    columns: 5,
    rows: 13,
    widthMm: 38.1,
    heightMm: 21.2,
    topMm: 10.92,
    leftMm: 4.75,
    columnGapMm: 2.5,
    rowGapMm: 0,
    withName: true,
    moduleMm: 0.3,
  },
  {
    id: "31297",
    label: "31297（200 面）",
    columns: 8,
    rows: 25,
    widthMm: 20,
    heightMm: 8,
    topMm: 12.5,
    leftMm: 14.5,
    columnGapMm: 3,
    rowGapMm: 3,
    // ponytail: 31297 の 1 片の中身は owner が L3 で 3 つの候補から決める（packet S4 の 4）。今は試し刷りの
    // 「縮めた形」（品名なし・規格の最小を下回るバー）。決まったら 67 §67.12a とこの値を合わせて直す
    withName: false,
    moduleMm: 0.17,
  },
];

export function labelPaperOf(id: LabelPaperId): LabelPaper {
  return LABEL_PAPERS.find((paper) => paper.id === id) ?? LABEL_PAPERS[0];
}

export function facesOf(paper: LabelPaper): number {
  return paper.columns * paper.rows;
}

/** 刷り始める面の欄の値を読む。1 以上で面数以下の整数だけを受け、ほかは null（全角の数字も受ける） */
export function parseStartFace(value: string, paper: LabelPaper): number | null {
  const text = value.normalize("NFKC").trim();
  if (!/^\d+$/.test(text)) return null;
  const face = Number(text);
  return face >= 1 && face <= facesOf(paper) ? face : null;
}

export function startFaceMessage(paper: LabelPaper): string {
  return `1 から ${String(facesOf(paper))} までの数を入れてください`;
}

export interface LabelPlace {
  /** 1 始まりの紙の番号 */
  sheet: number;
  /** 1 始まりの面の番号 */
  face: number;
  /** 紙の左上からの位置（mm） */
  xMm: number;
  yMm: number;
}

/** `count` 片を、選んだ面から面の番号の順に置く。最後の面を越えたら次の紙の 1 面目から（1 片を 2 枚にまたがせない） */
export function placeLabels(count: number, paper: LabelPaper, startFace: number): LabelPlace[] {
  const faces = facesOf(paper);
  return Array.from({ length: count }, (_, index) => {
    const position = startFace - 1 + index;
    const faceIndex = position % faces;
    const row = Math.floor(faceIndex / paper.columns);
    const column = faceIndex % paper.columns;
    return {
      sheet: Math.floor(position / faces) + 1,
      face: faceIndex + 1,
      xMm: paper.leftMm + column * (paper.widthMm + paper.columnGapMm),
      yMm: paper.topMm + row * (paper.heightMm + paper.rowGapMm),
    };
  });
}
