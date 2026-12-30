// バックアップの一覧と確かめ、とる、戻す、とる時刻を選ぶ。戻した結果は、窓を読み直しても残る所に置く（UI-RST-D1〜D4・D6）
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  commands,
  type BackupInfo,
  type BackupScreenState,
  type CmdError,
} from "../../lib/bindings";
import { tell } from "./fail";
import { read } from "./load";

interface Place {
  path: string;
  usb: boolean;
}
/** 1 つの時点。同じ名の物は、置き場をまとめて 1 つにする */
export interface Bak {
  name: string;
  /** 2026-12-20 16:00:00 */
  at: string;
  places: Place[];
}
/** 新しい順。今より先の名の物は終わりに置く。商品が 1 つも無ければ、USB メモリの物を先にする。
 *  top は、いちばん新しいと言ってよい物 */
export function merge(pc: BackupInfo[], usb: BackupInfo[], now: string, blank: boolean) {
  const all = new Map<string, Bak>();
  const lists = [[pc, false] as const, [usb, true] as const];
  for (const [list, isUsb] of blank ? lists.reverse() : lists)
    for (const b of list) {
      const x = all.get(b.file_name) ?? { name: b.file_name, at: b.created_at, places: [] };
      x.places.push({ path: b.file_path, usb: isUsb });
      all.set(b.file_name, x);
    }
  const last = (b: Bak) => +(b.at > now) * 2 + +(blank && !b.places.some((p) => p.usb));
  const rows = [...all.values()].sort((a, b) => last(a) - last(b) || (a.name < b.name ? 1 : -1));
  return { rows, top: rows.find((b) => !last(b)) };
}

const textOf = (e: unknown) => (e instanceof Error ? e.message : String(e));
/** 確かめた結果。使う置き場と中身か、戻せない理由 */
export type Look = (Place & { goods: number | null; last: string | null }) | { no: string };
/** 置き場の順に確かめ、こわれているか読めないときだけ、次の置き場へ進む（UI-RST-D2）。still が偽になれば、続きを読まない */
export async function look(b: Bak, still: () => boolean): Promise<Look> {
  let no = "";
  for (const p of b.places) {
    if (!still()) break;
    if (!p.usb && p !== b.places[0]) break; // USB メモリの物の代わりに、このパソコンの物は使わない
    try {
      const v = await read(commands.inspectBackup({ backup_path: p.path }));
      if (v.newer_than_app)
        return {
          no: "新しい版のアプリで作ったバックアップです。新しい版のアプリを入れると、戻せます。",
        };
      if (v.quick_check_ok) return { ...p, goods: v.product_count, last: v.last_operation_at };
      no ||= "このバックアップは、こわれています。別のバックアップを選んでください。";
    } catch (e) {
      no ||= textOf(e);
    }
  }
  return { no };
}
/** 読めた値か、読めない理由 */
const or = <T>(ask: Promise<T>, none: T) =>
  ask.then(
    (v) => ({ v, no: "" }),
    (e: unknown) => ({ v: none, no: textOf(e) }),
  );
/** とらなければ空。自動を切ってあれば undefined */
const timeOf = (s: BackupScreenState) => (s.auto_backup ? (s.backup_time ?? "") : undefined);
/** 今の内容と、バックアップの決まり。last は最後の記録、mark は戻した後のバックアップの印（MNT-01-D17。空ならまだ、読めなければ undefined）、auto は自動でとれていない理由、
 *  off は毎日の自動を切ってあるか、time は毎日とる時刻（とらなければ空。切ってあるか、読めなければ undefined）、dir はこのパソコンの保存先（読めなければ空） */
export async function readNow() {
  const [s, auto, dir] = await Promise.all([
    or(read(commands.getBackupScreenState()), null),
    or(read(commands.getAutoBackupFailure()), null),
    or(read(commands.getEffectiveBackupDir()), ""),
  ]);
  return {
    last: s.v?.last_operation_at ?? null,
    mark: s.v?.restored_backup,
    auto: auto.v?.message ?? "",
    off: s.v?.auto_backup === false,
    time: s.v ? timeOf(s.v) : undefined,
    dir: dir.v,
    bad: s.no || auto.no || dir.no,
  };
}
/** 両方の一覧。読めない物は空にする */
export async function readLists() {
  const [pc, usb] = await Promise.all([
    or(read(commands.listBackups()), []),
    or(read(commands.listMediumBackups()), []),
  ]);
  return { pc: pc.v, usb: usb.v, bad: pc.no || usb.no };
}
export const askBackup = () => commands.createBackup();
/** 毎日とる時刻を書く。time は「16:00」の形 */
export const askTime = (time: string) =>
  commands.updateSetting({ key: "backup_time", value: time });
/** 今の、毎日とる時刻。readNow は失敗を飲み込むので、書けたかを見る所では使わない */
export const readTime = () =>
  commands
    .getBackupScreenState()
    .then((r) => (r.status === "ok" ? { status: "ok" as const, data: timeOf(r.data) } : r));

/** アプリを閉じる。戻せたか分からないときと、戻したのに窓を読み直せないときに使う。どちらも、画面に残った物を書いてはいけないので、閉じる前に何もしない */
export const quit = () => void getCurrentWindow().destroy();

/** 戻した結果。kept は戻す前に残した物の path、gone は消えた商品の [名前, 番号]、blank は戻す前のこのパソコンに商品が 1 つも無かったか */
interface Done {
  at: string;
  kept: string | null;
  gone: [name: string, no: string][];
  blank: boolean;
}
const KEY = "restored";
const saved = (): Done | null => {
  try {
    return JSON.parse(window.sessionStorage.getItem(KEY) ?? "null") as Done | null;
  } catch (e) {
    void tell("restore", e);
    return null;
  }
};
export const done = { v: saved() };
/** 消せなければ false */
export const forgetDone = () => {
  done.v = null;
  try {
    window.sessionStorage.removeItem(KEY);
    return true;
  } catch (e) {
    void tell("restore", e);
    return false;
  }
};

type Reply<T> = { status: "ok"; data: T } | { status: "error"; error: CmdError | string };
/** 返事を、値か、断りか、読めない物（null）にそろえる */
async function ask<T>(f: () => Promise<Reply<T>>): Promise<{ v: T } | { e: CmdError | null }> {
  try {
    const r = await f();
    if (r.status === "ok") return { v: r.data };
    return { e: typeof r.error === "string" ? null : r.error };
  } catch (e) {
    void tell("restore", e);
    return { e: null };
  }
}
/** 窓を読み直さずに終わったとき。kept 今の内容を残せない / same 元のまま / stuck 戻せたか分からないか、戻したのに窓を読み直せない */
export interface Failed {
  is: "kept" | "same" | "stuck";
  why: string;
}
/** 復元 1 回の番号。Tauri は、返事を読めないと、同じ要求をもう 1 度送る。裏側が番号で見分け、2 度は戻さない（MNT-01-D19） */
const newId = () => {
  try {
    return crypto.randomUUID();
  } catch (e) {
    void tell("restore", e);
    return "";
  }
};
/** 今の内容を残してから、戻す。戻せたら窓を読み直し、返事をしない（窓は止めたまま） */
export async function restore(
  path: string,
  { skip, blank }: { skip: boolean; blank: boolean },
  step: (now: "keep" | "back") => void,
): Promise<{ status: "ok"; data: Failed }> {
  const end = (is: Failed["is"], e: CmdError | null, text = "") => {
    const why = `${text}${e?.error_id ? `（${e.error_id}）` : ""}`;
    return { status: "ok" as const, data: { is, why } };
  };
  let kept: string | null = null;
  if (!skip) {
    step("keep");
    const r = await ask(askBackup);
    if ("e" in r) return end("kept", r.e, r.e?.message);
    kept = r.v.file_path;
  }
  // 前の結果を、次の結果として出さない。消せないか、番号を作れなければ、戻さない
  const id = forgetDone() && newId();
  if (!id) return end("same", null);
  step("back");
  const r = await ask(() => commands.restoreBackup({ backup_path: path, request_id: id }));
  if ("e" in r) {
    // 元のままと言えるのは、この 2 つだけ（MNT-01-D4）
    const same = r.e?.kind === "internal" || r.e?.kind === "restore_failed_recovered";
    return same ? end("same", r.e) : end("stuck", r.e, "戻せたかを、確かめられませんでした。");
  }
  try {
    const gone = r.v.missing_products.map(({ previous: p, instore_code: no }): [string, string] => [
      p ? `${p.name}${p.is_discontinued ? "（廃番）" : ""}` : "名前が分からない商品",
      p?.jan_code ?? no ?? "番号なし",
    ]);
    const now: Done = { at: r.v.backup_created_at, kept, gone, blank };
    window.sessionStorage.setItem(KEY, JSON.stringify(now));
  } catch (e) {
    void tell("restore", e); // 結果を見せられないだけで、データは戻っている
  }
  try {
    window.location.reload();
  } catch (e) {
    // ここで受けないと、古い画面へ戻れて、戻したデータへ書ける
    void tell("restore", e);
    return end("stuck", null, "戻しました。窓を読み直せませんでした。");
  }
  return new Promise<never>(() => undefined);
}
