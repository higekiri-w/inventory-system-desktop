// 検査の見本の裏側。build.mjs が src/lib/bindings と、アプリの窓を閉じる所を差し替える。その場で返事をする。
// 名に「失敗の見本」を入れると失敗する（上の帯を見るため。tour.mjs）
import { S, SCENE } from "../../state";

let last = 100;
const reply = (name = "", data: object | string | null = null) => ({
  then: (done: (r: unknown) => void) => {
    const error = { kind: "internal", message: "", error_id: "E-20261226-120000-abcd" };
    done(name.includes("失敗の見本") ? { status: "error", error } : { status: "ok", data });
  },
});
const named = (id: number, name: string) => reply(name, { id, name });
const refuse = (kind: string) => ({
  then: (done: (r: unknown) => void) => {
    done({ status: "error", error: { kind, message: "", error_id: null } });
  },
});
const baks = (where: string) =>
  ["2026-12-21", "2026-12-20", "2026-12-19"].map((day) => {
    const name = `inventory_backup_${day.replaceAll("-", "")}_160000.db`;
    return { file_name: name, file_path: where + name, created_at: `${day} 16:00:00` };
  });
let time = "16:00";
/** 戻した後の場面。自動でとれず、もう一度戻すと、結果が分からない */
const restored = SCENE === "restored";
export const commands = {
  createSupplier: (name: string) => named(++last, name),
  createWholesaler: (name: string) => named(++last, name),
  renameSupplier: named,
  updateWholesaler: named,
  setSupplierDefaultWholesaler: () => reply(),
  mergePartners: () => reply(),
  undoPartnerMerge: () => reply(),
  listBackups: () => reply("", SCENE === "empty" ? [] : baks("このパソコン")),
  listMediumBackups: () => reply("", SCENE === "empty" ? [] : baks("USBメモリ")),
  inspectBackup: () =>
    reply("", {
      quick_check_ok: true,
      product_count: 13,
      last_operation_at: "2026-12-20T15:58:00",
    }),
  getBackupScreenState: () =>
    reply("", {
      last_operation_at: "2026-12-20T18:00:00",
      restored_backup: restored ? "" : null,
      auto_backup: true,
      backup_time: time,
    }),
  getEffectiveBackupDir: () =>
    reply("", "C:\\Users\\mise\\AppData\\Roaming\\com.inventory-system.desktop\\backups"),
  updateSetting: ({ value }: { value: string }) => {
    time = value;
    return reply();
  },
  getAutoBackupFailure: () =>
    reply("", restored ? { message: "自動のバックアップをとれませんでした" } : null),
  // 「見本：次の保存に失敗する」の後は、残せない
  createBackup: () => {
    const bad = S.failNext;
    S.failNext = false;
    return reply(bad ? "失敗の見本" : "", { file_path: "" });
  },
  restoreBackup: ({ backup_path }: { backup_path: string }) =>
    restored
      ? refuse("restore_durability_unknown")
      : reply("", {
          backup_created_at: baks("").find((b) => backup_path.endsWith(b.file_name))?.created_at,
          missing_products: [],
        }),
};
export const getCurrentWindow = () => ({ destroy: () => undefined });
