// 裏側へ書く口。書く物は 1 本の列に並び、前の返事が来てから次を送る（UI-WRITE-D11）
import type { CmdError } from "../../lib/bindings";
import { view } from "../parts";
import { $ } from "../shared";
import { S } from "../state";
import { tell } from "./fail";

export type Reply<T> = { status: "ok"; data: T } | { status: "error"; error: CmdError | string };
/** 列の 1 件。相手と送る値は、積む時に決めて、ask の中に持つ */
export interface Job<T> {
  /** 書く相手。同じ相手の物が後ろに在るかを、列が見る */
  to?: unknown;
  /** 帯で名指しする物。post では必ず書く */
  what?: string;
  /** 読むだけ */
  read?: true;
  /** 待っていることを、送った面で見せる。上の帯に「保存しています」を出さない（UI-RST-D3） */
  quiet?: true;
  ask: () => Promise<Reply<T>>;
  /** 相手を読み直す。この 1 件が書けていれば返事と同じ物、いなければ null。reset なら、画面の値を、読んだ値に替えてよい */
  look?: (reset: boolean) => Promise<Reply<T | null>>;
  /** last は、同じ相手の物が後ろに無いとき */
  done: (v: T, last: boolean) => void;
  /** 裏側が、理由を付けて断った。send だけ。無ければ、理由を帯に出す */
  refused?: (why: string) => void;
}

export const lostView = view();
export function lostPaint(): void {
  document.body.classList.toggle("lost", !!S.lostBy);
  lostView.patch();
}
/** 上の帯に出す物。wait 待ちが長い / on 列の先頭が失敗した（S.lostBy が「もう一度」） / id 診断ログと突き合わせる番号（CMD-ERR-D1） / why 断られた訳 /
 *  read 読んでいるか、読めなかった / unsure 書けたか分からない / drop 「保存しない」。無ければ「もう一度読む」だけ / left まだ書けていない数 / bye 空になったら閉じる */
export const bar = {
  wait: false,
  on: false,
  what: "",
  id: "",
  why: "",
  read: false,
  unsure: false,
  drop: null as (() => void) | null,
  left: 0,
  bye: null as (() => void) | null,
};
/** 窓を止めている間。send か、捨てて読み直している物が列に在るか、閉じるのを待っている */
export let held = false;
function hold(on: boolean): void {
  held = on;
  for (const e of document.querySelectorAll("nav, main, #bar > :not(#lost)"))
    e.toggleAttribute("inert", on);
  lostPaint();
}

interface Entry {
  to?: unknown;
  /** 窓を止める */
  stop: boolean;
  write: boolean;
  go: () => void;
}
/** 先頭が、送っている物か、失敗して止まっている物 */
const queue: Entry[] = [];
let busy = false;
/** 断られた物は、同じ物を送っても断られるので「もう一度保存」が無い */
const lostFocus = () => {
  if (bar.on && S.lostBy) $(bar.why ? "lostgo" : "lostdo").focus();
};
const stopped = () => !!bar.bye || queue.some((x) => x.stop);
/** 数え直して、窓を止めるかを決める。書く物が無くなり、閉じるのを待っていれば、閉じる */
function count() {
  bar.left = queue.filter((x) => x.write).length;
  const bye = bar.left ? null : bar.bye;
  if (bye) bar.bye = null;
  hold(stopped());
  bye?.();
}
/** 書く物が空になったら閉じる印。null なら消す */
export function closeWhen(bye: (() => void) | null): void {
  bar.bye = bye;
  count();
  if (held) lostFocus();
}
function push(x: Entry) {
  queue.push(x);
  count();
  if (x.stop) lostFocus();
  next();
}
function next() {
  if (busy || !queue.length) return;
  busy = true;
  queue[0].go();
}
/** 先頭の 1 件を外してから then を呼び、次へ進む */
function end(then: () => void) {
  if (bar.on) S.lostBy = null;
  bar.on = false;
  bar.drop = null;
  queue.shift();
  hold(stopped());
  try {
    then();
  } finally {
    busy = false;
    count(); // then が積んだ物も数えてから、閉じるかを決める
    next();
  }
}

/** 止める書込み。書けるか、断られるか、「保存しない」を押すまで、上の帯のほかは何も受けない（UI-WRITE-D1〜D3）。
 *  ask の無い物は、前に積んだ物が済むのを待って done を呼ぶ（移る・決める前） */
export function send<T>(job: Job<T> | { done: () => void }): void {
  if (!("ask" in job)) {
    const go = () => {
      end(job.done);
    };
    push({ stop: true, write: false, go });
  } else if (!queue.some((x) => x.stop)) push(entry(job, true));
}
/** 止めない書込み。失敗しても、窓も焦点も動かさない */
export function post<T>(job: Job<T>): void {
  push(entry(job, false));
}
function entry<T>(job: Job<T>, stop: boolean): Entry {
  const me: Entry = {
    to: job.to,
    stop,
    write: !job.read,
    go: () => {
      run(job, me);
    },
  };
  return me;
}

const title = () => document.querySelector<HTMLElement>("main:not([hidden]) .pane h2")?.focus();
/** await にしないのは、検査の見本（check/sample/back.ts）が、その場で返事をするため */
function run<T>(job: Job<T>, me: Entry) {
  const { look } = job;
  const refused = me.stop ? job.refused : undefined;
  let unsure = false; // 返事を失い、書けたかをまだ確かめていない
  const last = () => job.to === undefined || !queue.some((x) => x !== me && x.to === job.to);
  const wrote = (v: T) => {
    const l = last();
    end(() => {
      job.done(v, l);
    });
  };
  const wait = <R>(ask: () => Promise<Reply<R>>, then: (r: Reply<R>) => void, lost: () => void) => {
    const slow = setTimeout(() => {
      bar.wait = !job.quiet;
      bar.read = !!job.read;
      lostPaint();
    }, 500);
    const over = () => {
      clearTimeout(slow);
      bar.wait = false;
    };
    ask().then(
      (r) => {
        over();
        then(r);
      },
      (e: unknown) => {
        over();
        void tell("lost", e);
        lost();
      },
    );
  };
  /** 列を止めて、帯に出す。error が無ければ、返事を失った */
  const fail = (again: () => void, error?: CmdError | string) => {
    const e = typeof error === "string" ? undefined : error;
    unsure ||= error === undefined;
    Object.assign(bar, {
      on: true,
      what: job.what ?? "",
      id: e?.error_id ?? "",
      why: e && e.kind !== "internal" ? e.message : "",
      read: !!job.read,
      unsure,
      drop,
    });
    S.lostBy = again;
    lostPaint();
    if (held) lostFocus();
  };
  /** 「保存しない」。この 1 件だけを捨て、相手を読み終えるまで窓を止める。もう送らない。書けていたら、書けた時と同じに進む */
  const drop = () => {
    if (!look) {
      if (!unsure || job.read) {
        end(title);
        return;
      }
      // 書けたか分からないまま捨てる。画面の値がどれも確かでなくなるので、窓を読み直す。閉じる印も、選ぶ窓も要らない
      bar.bye = null;
      me.stop = true;
      count();
      window.location.reload();
      return;
    }
    me.stop = true;
    count();
    const reset = last();
    const again = () => {
      fail(read);
      Object.assign(bar, { read: true, drop: null });
      lostPaint();
    };
    const read = () => {
      wait(
        () => look(reset),
        (r) => {
          if (r.status === "error") again();
          else if (r.data !== null) wrote(r.data);
          else end(title);
        },
        again,
      );
    };
    read();
  };
  /** 返事を失った後。相手を読み、書けていなければ、同じ物を送り直す */
  const check = () => {
    if (!look) {
      ask();
      return;
    }
    const again = () => {
      fail(check);
    };
    wait(
      () => look(false),
      (r) => {
        if (r.status === "error") again();
        else if (r.data !== null) wrote(r.data);
        else {
          unsure = false;
          ask();
        }
      },
      again,
    );
  };
  let first = true;
  const ask = () => {
    wait(
      job.ask,
      (r) => {
        if (r.status === "ok") wrote(r.data);
        else if (refused && typeof r.error !== "string" && r.error.kind !== "internal") {
          const why = r.error.message;
          end(() => {
            refused(why);
          });
        } else fail(ask, r.error);
      },
      () => {
        // 自動で読み直すのは 1 度だけ
        if (first && look) {
          first = false;
          check();
        } else fail(check);
      },
    );
  };
  ask();
}
