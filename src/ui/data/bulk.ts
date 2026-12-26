// 取り込むファイル（商品一覧.csv）
import type { FileRow } from "./types";

export const file: FileRow[] = [];
export const saveRow = (f: FileRow, v: Partial<FileRow>) => {
  Object.assign(f, v);
};
