// src/features/backup-restore/RestorePeelGuidance.tsx
//
// 控えの採番表から再開した復元の後の案内（68 §68.4 手順 7、43 §43.9）。
// ホームの成功の Alert と、ホームへ遷移できなかったときの復元画面が同じ文を出す。

import type { RestoreBackupResult } from "@/lib/bindings";

export function RestorePeelGuidance({ result }: { result: RestoreBackupResult }) {
  if (!result.used_backup_allocation) return null;
  return (
    <p>
      戻した控えは {result.backup_created_at}{" "}
      のものです。それより後に発行したラベルは以前からある商品も含めて剥がしてください。消えた商品を登録し直し、画面に「番号を照合できました」と出た品だけラベルを刷り直してください
    </p>
  );
}
