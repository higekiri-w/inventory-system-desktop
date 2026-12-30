// バックアップ（#backup）。初めは最新の 1 つだけを出し、確かめてから戻す。何も選んでいなければ、とる時刻を選べる（UI-RST-D1〜D4・D6・D7）
import { Fragment, type MouseEvent } from "react";
import {
  askBackup,
  askTime,
  done,
  forgetDone,
  look,
  merge,
  quit,
  readLists,
  readNow,
  readTime,
  restore,
  type Bak,
  type Look,
} from "../data/backup";
import { everything } from "../data/goods";
import { send } from "../data/send";
import { Btn, H2, List, Pane, Slim, Tall, Words, dataOf, view } from "../parts";
import { dlgopen, focusIn, soon } from "../shared";
import { S, on } from "../state";
import { BACKUP } from "../words";

/** 両方の一覧。読む間は null */
let got: Awaited<ReturnType<typeof readLists>> | null = null;
/** 最後に読めた、今の内容 */
let now: Awaited<ReturnType<typeof readNow>> | null = null;
let loads = 0;
/** 「もっと前に戻す」を押した */
let all = false;
let pick: Bak | null = null;
/** 最後に選んだ 1 回の、確かめた結果。読む間は null */
let seen: Look | null = null;
let asked = 0;
/** 右の面の段。ask 確かめる / keep 残している / none 残せない / back 戻している。null は、選んだ所 */
let step: "ask" | "keep" | "none" | "back" | null = null;
/** 下の帯の文。true は、とれた結果を右の面に出している間 */
let said: string | true = "";
/** 最後に自分でとった物の時刻。一覧に出なくても、同じ分の別の物と見分けるために、結果を閉じた後も持つ */
let made = "";
/** 秒を出すかを決める、在ると分かっている物の時刻。読み直す間も持ち、読めたら入れ替える */
let times: string[] = [];
let why = "";
/** 右の面の押しか返事で、右の面の中身が替わった時。左の押しで替わったら 0 */
let turned = 0;
let timer: ReturnType<typeof setTimeout> | undefined;
const backView = view();
const winView = view();

const isNew = () => !everything().length;
const two = (n: number) => String(n).padStart(2, "0");
const list = () => {
  const t = new Date();
  const clock = `${t.getFullYear()}-${two(t.getMonth() + 1)}-${two(t.getDate())} ${two(t.getHours())}:${two(t.getMinutes())}:${two(t.getSeconds())}`;
  const v = merge(got?.pc ?? [], got?.usb ?? [], clock, isNew());
  return { ...v, full: all || isNew() || (v.rows.length > 0 && !v.top) };
};
const sameMinute = (a: string, b: string) => a.slice(0, 16) === b.slice(0, 16);
/** 「12月20日 16時00分」。twin なら秒も出す */
const say = (at: string, twin: boolean) => {
  const [, y, m, d, h, min, sec] = /^(\d+)-(\d+)-(\d+)[ T](\d+):(\d+):(\d+)/.exec(at) ?? [];
  if (!y) return at;
  const year = +y === new Date().getFullYear() ? "" : `${y}年`;
  return `${year}${+m}月${+d}日 ${+h}時${min}分${twin ? `${sec}秒` : ""}`;
};
/** バックアップの時刻。同じ分に別の物が在るときだけ、秒も出す */
const when = (at: string) =>
  say(
    at,
    times.some((x) => x !== at && sameMinute(x, at)),
  );
/** 今と戻した後の、最後の記録。同じ分で違えば、消える記録が在ると分かるように、両方に秒まで出す */
const pair = (a: string | null | undefined, b: string | null) => {
  const twin = !!a && !!b && a !== b && sameMinute(a, b);
  return [a, b].map((t, k) => <Words t={t ? say(t, twin) : "—"} key={k} />);
};
/** 戻す直前にとった、このパソコンの物。残す日数を過ぎて消えていれば無い */
const before = (): Bak | null => {
  const b = got?.pc.find((x) => x.file_path === done.v?.kept);
  return b
    ? { name: b.file_name, at: b.created_at, places: [{ path: b.file_path, usb: false }] }
    : null;
};

export function upaint(): void {
  backView.redraw();
}
const show = (at = Date.now()) => {
  turned = at;
  upaint();
  focusIn("upane", "h2");
};
const go = (to: typeof step) => {
  step = to;
  show();
};
/** 途中の読取りの返事を使わず、次も見ない */
const stop = () => {
  clearTimeout(timer);
  return ++loads;
};
/** この画面に居るか */
const here = () => !!document.querySelector("#backup:not([hidden])");
/** n 回目の読取りが、まだ要るか。読み直しを始めたか、ほかの画面へ移ったら要らない */
const wanted = (n: number) => n === loads && here();
/** 読み直す。前の一覧と選んだ物は、読む前に捨てる */
async function reload() {
  const n = stop();
  got = null;
  choose(null);
  upaint();
  // 印を先に読む。一覧を読む間に 1 本とれても、次に見たときに分かる
  const v = await readNow();
  if (!wanted(n)) return;
  const lists = await readLists();
  if (!wanted(n)) return;
  now = v;
  got = lists;
  // 読めない一覧が在れば、前の時刻も残す
  const read = [...lists.pc, ...lists.usb].map((b) => b.created_at);
  times = [made, ...(lists.bad ? times : []), ...read];
  backView.patch();
  next(n);
}
/** 印が空の間、5 秒ごとに見る。行を選ぶと止まる（UI-RST-D4） */
function next(n: number) {
  if (now?.mark === null || now?.mark) return;
  timer = setTimeout(() => {
    if (!wanted(n)) return;
    void readNow().then((v) => {
      if (!wanted(n)) return;
      now = v;
      if (v.mark) void reload();
      else next(n);
      backView.patch();
    });
  }, 5000);
}
/** この画面へ移ってきたとき */
export const arrive: (t: HTMLElement) => void = () => {
  all = false;
  said = "";
  void reload();
  show(0);
};

// ---- 決まり（UI-RST-D6）
/** 「16時」「9時30分」 */
const hour = (t: string) => `${+t.slice(0, 2)}時${t.endsWith(":00") ? "" : `${t.slice(3)}分`}`;
function setTime(time: string) {
  said = "";
  backView.patch();
  stop(); // 待つ間の読取りで、欄が先に新しい時刻にならないように
  send<true>({
    what: "毎日とる時刻",
    ask: () => askTime(time).then((r) => (r.status === "error" ? r : { ...r, data: true })),
    look: (reset) =>
      readTime().then((r) => {
        if (r.status === "error") return r;
        const wrote = r.data === time;
        if (!wrote && reset) {
          if (now) now.time = r.data;
          backView.patch();
          next(loads);
        }
        return { status: "ok", data: wrote || null };
      }),
    done: () => {
      said = `毎日${hour(time)}にとります。`;
      void reload();
      show();
    },
    refused: (t) => {
      said = t;
      show();
      next(loads);
    },
  });
}
function Rules() {
  const { time, dir } = (got && now) ?? {};
  const hours = ["12:00", "15:00", "16:00"];
  return (
    <>
      <H2>バックアップの決まり</H2>
      {time !== undefined && (
        <label>
          毎日とる時刻
          <select
            id="utime"
            value={time}
            onChange={(e) => {
              setTime(e.target.value);
            }}
          >
            {(hours.includes(time) ? hours : [time, ...hours]).map((t) => (
              <option value={t} key={t}>
                {t ? hour(t) : "決まった時刻にはとりません"}
              </option>
            ))}
          </select>
        </label>
      )}
      {dir && (
        <>
          <p className="label">このパソコンの保存先</p>
          <p style={{ overflowWrap: "anywhere" }}>{dir}</p>
        </>
      )}
    </>
  );
}

// ---- 戻す
function start(skip: boolean) {
  if (!seen || "no" in seen) return;
  const { path, usb: fromUsb } = seen;
  send({
    quiet: true,
    ask: () => restore(path, { skip, blank: isNew() }, go),
    done: ({ is, why: t }) => {
      why = t;
      if (is === "kept") {
        go("none");
        return;
      }
      if (is === "same") {
        said = `戻せませんでした。データは、元のままです。${t}${fromUsb ? "USBメモリが差さっているか、確かめてください。" : ""}`;
        void reload();
        show();
        return;
      }
      winView.redraw();
      dlgopen("udlg", true);
    },
    refused: () => undefined,
  });
}

// ---- 左の一覧
function choose(b: Bak | null) {
  if (b) {
    stop();
    said = "";
  }
  pick = b;
  step = null;
  seen = null;
  const n = ++asked;
  const still = () => n === asked && here();
  if (b)
    void look(b, still).then((v) => {
      if (!still()) return;
      seen = v;
      backView.patch();
    });
}
function Now() {
  const n = backView.useKey();
  const { rows, top } = list();
  return (
    <>
      <p className="now" id="unow" role="status">
        {n > 0 &&
          (!got
            ? "読んでいます。"
            : got.bad ||
              (now?.bad ?? "") ||
              (top
                ? `最後は、${when(top.at)}です。`
                : isNew() && !got.usb.length
                  ? "USBメモリを差してください。"
                  : rows.length
                    ? ""
                    : "まだバックアップはありません。"))}
      </p>
      <p className="ng" id="uauto" role="status">
        {got && now?.auto}
      </p>
      <p className="ng" id="uoff" role="status">
        {got && now?.off && "毎日の自動バックアップは切ってあります。"}
      </p>
    </>
  );
}
function Rows() {
  const n = backView.useKey();
  const v = list();
  const rows = v.full ? v.rows : v.rows.slice(0, 1);
  return (
    <List
      id="ulist"
      onClick={(e) => {
        const b = list().rows.find((x) => x.name === dataOf(e, "tr")?.k);
        if (!b) return;
        choose(b);
        show(0);
      }}
    >
      {n > 0 && (
        <Fragment key={n}>
          {rows.map((b) => (
            <tr data-k={b.name} className={b.name === pick?.name ? "end cur" : "end"} key={b.name}>
              <td>
                <button className="pick">{when(b.at)}</button>
              </td>
              <td>
                {[...new Set(b.places.map((p) => (p.usb ? "USBメモリ" : "このパソコン")))].join(
                  "・",
                )}
              </td>
            </tr>
          ))}
        </Fragment>
      )}
    </List>
  );
}
function More() {
  backView.useKey();
  return (
    <p className="bare">
      <button
        type="button"
        id="umore"
        className="tlink2"
        onClick={() => {
          all = true;
          void reload();
        }}
      >
        {list().full ? "USBメモリをもう一度見る" : "もっと前に戻す"}
      </button>
    </p>
  );
}

// ---- 右の面
/** 今すぐとれた結果（UI-RST-D7） */
const Took = () => (
  <>
    <H2>{BACKUP.made}</H2>
    <p>
      <Words t={when(made)} />
    </p>
    <div className="ask">
      <Btn act="uclose">{BACKUP.close}</Btn>
    </div>
  </>
);
const Result = ({ v }: { v: NonNullable<typeof done.v> }) => (
  <>
    <H2>{BACKUP.back}</H2>
    <p>
      <Words t={BACKUP.backAt(when(v.at))} />
    </p>
    <p className="label">新しいバックアップ</p>
    <p>
      {!now
        ? "確かめています"
        : now.mark
          ? "とりました"
          : now.auto
            ? "とれません。自動で、とり直します"
            : "この後、自動でとります"}
    </p>
    {!now?.mark && now?.auto && <p className="ng">{now.auto}</p>}
    {v.gone.length > 0 && (
      <>
        <h3>{`消えた商品　${v.gone.length}`}</h3>
        <Slim rows={v.gone} />
      </>
    )}
    {v.blank && (
      <p>
        <Words t={when(v.at)} />
        より後に登録した商品は、このパソコンからは分かりません。
      </p>
    )}
    <p>{BACKUP.label}</p>
    <div className="ask">
      {before() && (
        <Btn act="uundo" cls="sub2">
          戻す前の内容に戻す
        </Btn>
      )}
      <Btn act="uclose">{BACKUP.close}</Btn>
    </div>
  </>
);
const Step = ({ b }: { b: Bak }) => {
  if (step === null)
    return (
      <Btn act="uasks" cls="sub2">
        この時点に戻す
      </Btn>
    );
  if (step === "keep" || step === "back")
    return (
      <strong className="busy">
        {step === "keep" ? "今の内容を残しています" : "戻しています"}
      </strong>
    );
  return (
    <>
      <strong>{step === "ask" ? "この時点に戻しますか" : "今の内容を残せません"}</strong>
      {step === "none" && <p className="ng">{why}</p>}
      <p>
        {step === "ask"
          ? "この後に入れた物は、全部消えます。今の内容は、戻す前に自動で残します。"
          : "このまま戻すと、今の内容は取り返せません。"}
      </p>
      <Btn act={step === "ask" ? "urun" : "ugone"} cls={step === "ask" ? "" : "drop"}>
        {step === "ask" ? <Words t={`${when(b.at)}に戻す`} /> : "残さずに戻す"}
      </Btn>
      <Btn act="ustop" cls="undo drop">
        やめる
      </Btn>
    </>
  );
};
function One({ b }: { b: Bak }) {
  const v = seen;
  return (
    <>
      <H2>
        <Words t={when(b.at)} />
      </H2>
      {!v && <p>確かめています。</p>}
      {v && "no" in v && <p className="ng">{v.no}</p>}
      {v && !("no" in v) && (
        <>
          <Tall
            heads={["", "今", "戻した後"]}
            rows={[
              ["商品の数", everything().length, v.goods ?? "—"],
              ["最後の記録", ...pair(now?.last, v.last)],
            ]}
          />
          <div className="ask">
            <Step b={b} />
          </div>
        </>
      )}
    </>
  );
}
function press(e: MouseEvent) {
  const a = dataOf(e, "button")?.act;
  if (!a || soon(e, turned)) return;
  if (a === "urun" || a === "ugone") {
    start(a === "ugone");
    return;
  }
  if (a === "ufail") S.failNext = true;
  if (a === "uasks") step = "ask";
  if (a === "ustop") {
    choose(null);
    next(stop());
  }
  if (a === "uundo") choose(before());
  if (a === "uclose") {
    if (said === true) said = "";
    else forgetDone();
  }
  show();
}
function Detail() {
  const n = backView.useKey();
  return (
    <Pane id="upane" aria-label="選んだバックアップ" onClick={press}>
      {n > 0 &&
        (pick ? (
          <One b={pick} key={n} />
        ) : said === true ? (
          <Took />
        ) : done.v ? (
          <Result v={done.v} />
        ) : (
          <Rules />
        ))}
      {on("all") && (
        <p className="bare">
          <Btn act="ufail" cls="undo">
            見本：次の保存に失敗する
          </Btn>
        </p>
      )}
    </Pane>
  );
}

// ---- 戻せたか分からないか、窓を読み直せないときの窓。アプリを閉じるほかは、何も受けない
function Unknown() {
  winView.useKey();
  return (
    // Esc でも閉じない。lint の表に closedby がまだ無いので、広げて渡す
    <dialog id="udlg" aria-labelledby="udlgt" {...{ closedby: "none" }}>
      <h2 id="udlgt">アプリを開き直してください</h2>
      <p>{why}</p>
      <p>開き直しても始まらないときは、出てくる案内のとおりにしてください。</p>
      <button type="button" id="uend" className="go" onClick={quit}>
        アプリを閉じる
      </button>
    </dialog>
  );
}

// ---- 下の帯
function Will() {
  backView.useKey();
  return <p id="uwill">{said}</p>;
}
/** 今すぐとる */
function take(e: MouseEvent) {
  if (soon(e, turned)) return;
  said = "";
  backView.patch();
  send({
    ask: askBackup,
    done: (v) => {
      said = true;
      // 一覧を待たず、名から出す（名の形は 71 の §71.4）
      made = v.file_name.replace(/^\D*(....)(..)(..)_(..)(..)(..).*/, "$1-$2-$3 $4:$5:$6");
      times.push(made);
      void reload();
      show();
    },
    refused: (t) => {
      said = t;
      backView.patch();
    },
  });
}
export const Backup = () => (
  <main id="backup" className="split" hidden>
    <div className="left">
      <header>
        <Now />
      </header>
      <div className="sheet">
        <table>
          <colgroup>
            <col className="u1" />
            <col />
          </colgroup>
          <thead>
            <tr id="uhead">
              <th>いつ</th>
              <th>どこに</th>
            </tr>
          </thead>
          <Rows />
        </table>
        <More />
      </div>
    </div>
    <Detail />
    <Unknown />
    <footer>
      <Will />
      <button id="ugo" onClick={take}>
        今すぐバックアップ
      </button>
    </footer>
  </main>
);
