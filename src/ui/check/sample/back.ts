// 検査の見本の裏側。build.mjs が src/lib/bindings と、アプリの窓を閉じる所を差し替える。その場で返事をする。
// 名に「失敗の見本」を入れると失敗する（上の帯を見るため。tour.mjs）
import { reg, saveReg } from "../../data/config";
import { everything, moveStock, saveItem, unmove } from "../../data/goods";
import type { Item, Move } from "../../data/types";
import { R2, have } from "../../shared";
import { S, SCENE } from "../../state";
export { MAX_SELLING_PRICE } from "../../../lib/bindings.ts"; // 数字は写さない。.ts を付けると、差し替わらない

let last = 100;
interface Now {
  then: (done: (r: unknown) => unknown) => Now;
}
/** その場で済む Promise。then をつなげる */
const at = (r: unknown): Now => ({
  then: (done) => {
    const next = done(r);
    return next && typeof next === "object" && "then" in next ? (next as Now) : at(next);
  },
});
const error = { kind: "internal", message: "", error_id: "E-20261226-120000-abcd" };
const reply = (name = "", data: object | string | null = null) =>
  at(name.includes("失敗の見本") ? { status: "error", error } : { status: "ok", data });
const named = (id: number, name: string) => reply(name, { id, name });
const refuse = (kind: string) =>
  at({ status: "error", error: { kind, message: "", error_id: null } });
const baks = (where: string) =>
  ["2026-12-21", "2026-12-20", "2026-12-19"].map((day) => {
    const name = `inventory_backup_${day.replaceAll("-", "")}_160000.db`;
    return { file_name: name, file_path: where + name, created_at: `${day} 16:00:00` };
  });
let time = "16:00";
/** 戻した後の場面。自動でとれず、もう一度戻すと、結果が分からない */
const restored = SCENE === "restored";
// 商品は、画面と同じ物を直す。見本では、ほかの画面が、その動き（moves）と値札の印を読む
const of = (key: string) => {
  const i = everything().find((x) => x.key === key);
  if (!i) throw new Error(`見本に無い商品: ${key}`);
  return i;
};
const size = (i: Item) => (i.unit === "m" ? 100 : 1);
const moved = new Map<number, [Item, Move]>();
const stock = (key: string, w: string, by: (i: Item) => number) => {
  const i = of(key);
  const m = { w, n: R2(by(i)) };
  moveStock(i, m);
  moved.set(++last, [i, m]);
  return reply("", { id: last, record_id: last });
};
const back = (id: number) => {
  const m = moved.get(id);
  if (m) unmove([m]);
  return reply();
};
export const commands = {
  // レジとの接続。鍵は、空でなければ何でも通る
  checkRegisterLink: () => {
    const problem = { off: "unreachable", expired: "needs_reconnect" }[reg.state] ?? null;
    return reply(
      "",
      reg.state === "new" ? null : { seller: "見本の手芸店", shop: "本店", problem },
    );
  },
  checkRegisterKey: ({ key }: { key: string }) => {
    const message =
      "アクセストークンを読み取れませんでした。Squareの画面で、もう一度コピーして貼り付けてください。";
    if (!key.trim())
      return at({ status: "error", error: { kind: "validation", message, error_id: null } });
    const shops = [{ id: "L1", seller: "見本の手芸店", name: "本店" }];
    return reply("", { connected_before: reg.state !== "new", shops });
  },
  connectRegister: () => {
    const left = reg.state !== "new"; // つなぎ直しでは、コピーに鍵が残ったと言う面を出す
    saveReg({ state: "on" });
    return reply("", { key_left_in_clipboard: left });
  },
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
  updateProduct: (key: string, { selling_price: price }: { selling_price: number }) => {
    const i = of(key);
    // 37 の SPEC-RITEM-D3 の表。見本に、範囲の在庫は無い
    const tag = i.tagWait ? i.tag : i.price;
    saveItem(i, { price, tagWait: !!tag && tag !== price && have(i) > 0 });
    return reply();
  },
  setDiscontinued: (key: string, gone: boolean) => {
    saveItem(of(key), { gone });
    return reply();
  },
  saveStockCount: (r: { product_code: string; count_value: number }) =>
    stock(r.product_code, "今日 数を直した", (i) => r.count_value / size(i) - have(i)),
  createDisposal: ({ items: [r] }: { items: { product_code: string; quantity: number }[] }) =>
    stock(r.product_code, "今日 廃棄・破損", (i) => -r.quantity / size(i)),
  cancelStockCount: (id: number) => back(id),
  cancelInventoryRecord: (_: string, id: number) => back(id),
  getProduct: (key: string) => {
    const i = of(key);
    return reply("", {
      stock_quantity: Math.round(i.base * size(i)),
      stock_unit: i.unit === "m" ? "m" : "pcs",
      stock_range_low: null,
      stock_range_high: null,
      selling_price: i.price,
      is_discontinued: !!i.gone,
    });
  },
};
export const getCurrentWindow = () => ({ destroy: () => undefined });
