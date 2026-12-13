import { FilePicker, type PickedFile } from "@/components/FilePicker";

export interface ProductImportDropzoneProps {
  onReadStart: () => void;
  onFileSelect: (file: PickedFile) => void;
  disabled?: boolean;
}

export function ProductImportDropzone({
  onReadStart,
  onFileSelect,
  disabled = false,
}: ProductImportDropzoneProps) {
  return (
    <FilePicker
      accept=".csv,.txt"
      ariaLabel="ファイルを選択（商品マスタCSV）"
      buttonLabel="ファイルを選択"
      dialogFilterName="CSV / TXT"
      dropLabel="商品マスタCSVをドラッグ&ドロップ"
      maxSizeLabel="上限 20MB"
      className="min-h-72"
      disabled={disabled}
      onReadStart={onReadStart}
      onSelect={onFileSelect}
    />
  );
}
