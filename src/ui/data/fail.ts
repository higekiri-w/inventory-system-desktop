// 画面の側の例外を、診断ログに残す（70 の MNT-04-D4）。種類と場所だけを送り、例外の文は送らない
import { commands } from "../../lib/bindings";

const KINDS = ["Error", "TypeError", "ReferenceError", "RangeError", "SyntaxError"];
/** 跡の行の終わりに在る、file の名と行と桁 */
const PLACE = /^\s+at .*?([\w.-]+\.(?:js|tsx?)):(\d+):(\d+)\)?$/;
/** 呼び出しの跡から送る場所の数 */
const PLACES = 5;
/** 窓を読み直すまでに送る数。描くたびに落ちる誤りで、file を埋めない */
const MOST = 50;
/** 送った字。同じ字は 1 回だけ */
const told = new Set<string>();
const placesOf = (stack?: string | null) =>
  (stack ?? "").split("\n").flatMap((l) => PLACE.exec(l)?.slice(1).join(":") ?? []);
/** 跡は、名と文の後ろに在る。どちらも場所と読み違えないよう、いちばん後ろの文より後ろだけを見る。文が空か、見つからなければ、場所は無い */
const traceOf = (e: Error) => {
  const stack = e.stack ?? "";
  const at = stack.lastIndexOf(e.message);
  return at < 0 ? "" : stack.slice(at + e.message.length);
};

/** 送るのは例外だけ。裏側の断りは送らない。例外は投げない */
export async function tell(where: string, e: unknown, parts?: string | null): Promise<void> {
  console.error(e);
  if (!(e instanceof Error)) return;
  try {
    const text = [
      where,
      document.querySelector("main:not([hidden])")?.id,
      KINDS.includes(e.name) ? e.name : "other",
      ...placesOf(traceOf(e)).slice(0, PLACES),
      ...placesOf(parts).slice(0, 1),
    ].join(" ");
    if (told.has(text) || told.size >= MOST) return;
    told.add(text);
    await commands.recordUiFailure(text);
  } catch {
    // 残せないだけで、アプリは続ける
  }
}
