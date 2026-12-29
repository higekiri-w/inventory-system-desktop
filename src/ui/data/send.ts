// 裏側へ書く口は、ここ 1 つ。送ってから返事が済むまで、上の帯のほかは何も受けない（UI-WRITE-D1〜D3）
import type { CmdError } from "../../lib/bindings";
import { view } from "../parts";
import { $ } from "../shared";
import { S } from "../state";

export type Reply<T> = { status: "ok"; data: T } | { status: "error"; error: CmdError | string };
interface Job<T> {
  ask: () => Promise<Reply<T>>;
  done: (v: T) => void;
  /** 裏側が、理由を付けて断った */
  refused: (why: string) => void;
  /** 待っていることを、送った面で見せる。上の帯に「保存しています」を出さない（UI-RST-D3） */
  quiet?: boolean;
}

export const lostView = view();
export function lostPaint(): void {
  document.body.classList.toggle("lost", !!S.lostBy);
  lostView.patch();
}
/** 上の帯に出す物。wait 待ちが長い / id 失敗したときの、診断ログと突き合わせる番号（CMD-ERR-D1） */
export const bar = { wait: false, id: "" };
/** 送ってから、書けるか、断られるか、「保存しない」を押すまで */
export let held = false;
export function hold(on: boolean): void {
  held = on;
  for (const e of document.querySelectorAll("nav, main, #bar > :not(#lost)"))
    e.toggleAttribute("inert", on);
  lostPaint();
}

export function send<T>(job: Job<T>): void {
  if (held) return;
  hold(true);
  run(job);
}
/** await にしないのは、検査の見本（check/sample/back.ts）が、その場で返事をするため */
function run<T>(job: Job<T>) {
  const slow = setTimeout(() => {
    bar.wait = !job.quiet;
    lostPaint();
  }, 500);
  const end = () => {
    clearTimeout(slow);
    bar.wait = false;
  };
  const lost = (id = "") => {
    end();
    bar.id = id;
    S.lostBy = () => {
      run(job);
    };
    lostPaint();
    $("lostdo").focus();
  };
  job.ask().then(
    (r) => {
      if (r.status === "error") {
        if (typeof r.error === "string") lost();
        else if (r.error.kind === "internal") lost(r.error.error_id ?? "");
        else {
          end();
          hold(false);
          job.refused(r.error.message);
        }
        return;
      }
      end();
      hold(false);
      job.done(r.data);
    },
    () => {
      lost();
    },
  );
}
