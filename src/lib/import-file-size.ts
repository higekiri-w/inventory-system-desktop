import { CSV_IMPORT_FILE_SIZE_LIMIT } from "@/lib/bindings";

export function importFileSizeText() {
  const limit = `${String(CSV_IMPORT_FILE_SIZE_LIMIT / (1024 * 1024))}MB`;
  return {
    label: `上限 ${limit}`,
    tooLarge: `ファイルサイズが上限(${limit})を超えています`,
  };
}
