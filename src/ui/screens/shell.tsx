// 枠: 左の目次、上の帯（道筋と、保存に失敗したときの帯）、画面の行き来
import { Fragment, type ComponentType, type ReactNode } from "react";
import { brows, openBox, paint, priceWin } from "../box";
import { confirm, retry, type Win } from "../confirm";
import { done } from "../data/backup";
import { deliveries } from "../data/box";
import { reg, saveReg } from "../data/config";
import { bar, closeWhen, held, lostPaint, lostView, send } from "../data/send";
import type { Delivery } from "../data/types";
import { closeMenu, fit, toggleMenu, watchFit } from "../fit";
import { ICON, Svg, view } from "../parts";
import { $, NAV, afterShut, clock, dlgopen, typedIn } from "../shared";
import { S, SCENE, on } from "../state";
import { boot } from "./boot";
import { bulkWin } from "./bulk";
import { fileWin } from "./file";
import { tagWin } from "./goods";
import { summary } from "./home";
import { regWin } from "./link";
import { repriceWin } from "./reprice";
import { zeroWin } from "./take";

/** 画面の名。ここに足すと、Frame.tsx の表に書くまで型で止まる */
export type Go =
  | "home"
  | "boxes"
  | "box"
  | "goods"
  | "take"
  | "file"
  | "sales"
  | "regist"
  | "vendor"
  | "config"
  | "reprice"
  | "hist"
  | "bulk"
  | "backup"
  | "sheet"
  | "link"
  | "boot";
export interface Route {
  title: string | ((d?: Delivery) => string);
  View: ComponentType;
  /** その画面へ移ってきたとき。null の画面は、openBox・openSheet・boot が開く */
  arrive: ((t: HTMLElement) => void) | null;
  /** 道筋で戻ったときの描き直し */
  back: (() => void) | null;
  /** 打ちかけを post で積む。読めなければ、その欄へ焦点を移して false */
  take?: () => boolean;
  /** 画面を離れるとき。入り直すときも */
  leave?: () => void;
  /** 左の目次に無い画面で、印を付けるボタン */
  nav?: DOMStringMap;
}
/** init で受け取る。画面の file はこの file を読むので、ここからは読み込まない */
let routes: Record<Go, Route>;
interface At {
  go: Go;
  d?: Delivery;
}

S.failNext = false;
S.lostBy = null;
S.leaving = null;
/** 道筋。左の目次から入ると始めからになり、画面の中で移ると後ろに足す。同じ画面へ戻れば、そこまで縮める */
let trail: At[] = [];
let here = ""; // 左の目次で印を付けるボタン（keyOf）
const barView = view();

// ---- 左の目次
/** 同じ画面へ行くボタンが 2 つあるので、data-* の 3 つで見分ける */
const keyOf = ({ go, add, c }: DOMStringMap) => [go, add, c].join();
function Item({
  go,
  add,
  c,
  cls,
  icon,
  children,
}: {
  go: Go;
  add?: string;
  c?: string;
  cls?: string;
  icon?: ReactNode;
  children: string;
}) {
  return (
    <button
      data-go={go}
      data-add={add}
      data-c={c}
      className={cls}
      aria-current={here === keyOf({ go, add, c }) ? "page" : undefined}
    >
      {icon && <Svg>{icon}</Svg>}
      {children}
    </button>
  );
}
export function Nav() {
  barView.useKey();
  return (
    <nav id="menu" aria-label="店の在庫" inert={trail.at(-1)?.go === "boot"}>
      <Item go="home" icon={<path d="M3 11 12 4l9 7v9h-6v-6H9v6H3z" />}>
        ホーム
      </Item>
      <Item go="boxes" icon={ICON.box}>
        仕入れ
      </Item>
      <Item go="goods" icon={ICON.tag}>
        商品
      </Item>
      <Item go="goods" add="1" cls="sub">
        商品を登録
      </Item>
      <Item go="reprice" cls="sub">
        売価の一括変更
      </Item>
      <Item go="sales" icon={ICON.receipt}>
        売上
      </Item>
      <Item go="take" icon={ICON.list}>
        棚卸し
      </Item>
      <Item
        go="hist"
        icon={
          <>
            <circle cx="12" cy="12" r="9" />
            <path d="M12 7v5l4 2" />
          </>
        }
      >
        在庫の履歴
      </Item>
      <Item go="vendor" cls="low push">
        取引先
      </Item>
      <Item go="backup" cls="low">
        バックアップ
      </Item>
      <Item go="config" cls="low">
        設定
      </Item>
      <Item go="config" c="size" cls="low">
        文字の大きさ
      </Item>
    </nav>
  );
}

// ---- 上の帯
/** 道筋で戻ったときは、絞り込みや打ちかけをそのまま残す */
function back(x: At) {
  if (x.d) {
    openBox(x.d);
    return;
  }
  enter(x, "in");
  repaint(x.go);
}
const title = ({ go, d }: At) => {
  const t = routes[go].title;
  return typeof t === "string" ? t : t(d);
};
export function Bar() {
  const n = barView.useKey();
  const at = trail.at(-1);
  return (
    <div id="bar">
      <button
        type="button"
        id="menub"
        aria-label="メニュー"
        title="メニュー"
        aria-controls="menu"
        onClick={toggleMenu}
      >
        <Svg>
          <path d="M4 7h16M4 12h16M4 17h16" />
        </Svg>
      </button>
      <ol id="trail" aria-label="ここまでの道筋">
        <Fragment key={n}>
          {trail.map((x, k) => (
            <li key={k}>
              {x === at ? (
                <h1>{title(x)}</h1>
              ) : (
                <button
                  type="button"
                  data-crumb={k}
                  title={title(x)}
                  onClick={() => {
                    back(x);
                  }}
                >
                  {title(x)}
                </button>
              )}
            </li>
          ))}
        </Fragment>
      </ol>
      <LostBar />
    </div>
  );
}
/** 一覧のすぐ上の右端に置く、足すボタン。出すかどうかは、今いる所で決まる */
export function Add({
  id,
  when,
  onClick,
  children,
}: {
  id: string;
  when: (at: At) => boolean;
  onClick: () => void;
  children: string;
}) {
  barView.useKey();
  const at = trail.at(-1);
  return (
    <button type="button" id={id} className="go add" hidden={!!at && !when(at)} onClick={onClick}>
      {children}
    </button>
  );
}
/** 保存に失敗したとき。画面はそのまま残し、上の帯で言う。移ろうとしたら、先に聞く */
function LostBar() {
  lostView.useKey();
  if (bar.wait && held)
    return (
      <div id="lost" role="status">
        {bar.read ? "読んでいます" : "保存しています"}
      </div>
    );
  return (
    <div id="lost" role="alert" hidden={!S.lostBy}>
      <span className="ng">
        {bar.on && bar.what && `${bar.what}を`}
        {bar.on && bar.read
          ? "読めませんでした。"
          : bar.on && bar.unsure
            ? "保存できたか分かりません。"
            : "保存できませんでした。"}
      </span>
      <span id="lostkeep" hidden={!!S.leaving || (bar.on && bar.read && !bar.why && !bar.id)}>
        {(bar.on && (bar.why || (bar.id && `（${bar.id}）`))) || "打った内容は残っています。"}
      </span>
      <button
        type="button"
        id="lostgo"
        className="tlink2 drop"
        hidden={bar.on ? !bar.drop : !S.leaving}
        onClick={() => {
          if (bar.on) {
            // 打ちかけも積んでから捨てる。読み直した値が、打った物を消さないように
            if (!take()) return;
            const { drop } = bar;
            S.lostBy = null;
            lostPaint();
            drop?.();
            return;
          }
          const t = S.leaving;
          S.lostBy = S.leaving = S.draft = null;
          lostPaint();
          t?.click();
        }}
      >
        {!bar.on ? "保存しないで移る" : bar.read ? "やめる" : "保存しない"}
      </button>
      <button
        type="button"
        id="lostdo"
        className="go"
        hidden={bar.on && !!bar.why}
        onMouseDown={(e) => {
          e.preventDefault();
        }}
        onClick={() => {
          const again = S.lostBy;
          S.lostBy = S.leaving = null;
          lostPaint();
          again?.();
        }}
      >
        {bar.on && bar.read ? "もう一度読む" : "もう一度保存"}
      </button>
    </div>
  );
}
/** 保存するボタンと、先に出す確認の窓。null なら窓を出さない。tag だけは、仕入れの面のボタン */
const winOf = (b: HTMLElement): (() => Win | null) | undefined => {
  const saves: Record<string, () => Win | null> = {
    kgo: bulkWin,
    igo: fileWin,
    xgo: repriceWin,
    ggo: tagWin,
    lgo: regWin,
    rgo: () => null,
    tgo: zeroWin,
    tag: priceWin,
  };
  return saves[b.id || (b.dataset.act ?? "")];
};
const isSave = (b: HTMLElement) =>
  b.id === "tgo" ? S.draft === null && (S.tzero || S.closing) : !!b.id && !!winOf(b);

// ---- 移る前と、閉じる前（UI-WRITE-D11 の 3・4）
/** 直前の × を、読めない打ちかけで欄へ戻した */
let stuck = false;
/** 今の画面の打ちかけを積む。読めない字が在れば、その欄へ焦点を移して false */
function take() {
  const ok = routes[trail.at(-1)?.go ?? "home"].take?.() !== false;
  if (ok) stuck = false;
  return ok;
}
/** 打ちかけを積み、列が空になってから go。決めるボタンが使う */
export function leave(go: () => void): void {
  if (take()) send({ done: go });
}
/** 消える数を見せて選んでもらっている間の、窓を閉じる物と、その数 */
let asking: { bye: () => void; n: number } | null = null;
const byeView = view();
/** 窓の ×。書き終えてから bye を呼ぶ。待つ間か、欄へ戻した後にもう一度押したら、選ぶ窓を出す */
export function close(bye: () => void): void {
  if (asking) return;
  const was = stuck;
  const ok = take();
  stuck = !ok;
  if (bar.bye || (was && !ok)) {
    asking = { bye, n: bar.left + (ok ? 0 : 1) };
    closeWhen(null); // 答えるまでは、書く物が空になっても閉じない
    byeView.redraw();
    dlgopen("bdlg", true);
  } else if (ok) closeWhen(bye);
}
export function Bye() {
  byeView.useKey();
  if (!asking) return null;
  const { bye, n } = asking;
  return (
    <dialog id="bdlg" aria-labelledby="bdlgt" {...{ closedby: "none" }}>
      <h2 id="bdlgt">{n}件が消えることがあります</h2>
      <button
        type="button"
        id="bwait"
        className="go"
        onClick={() => {
          dlgopen("bdlg", false);
          asking = null;
          stuck = false; // 1 回目の × と同じに始める
          byeView.redraw();
          close(bye);
        }}
      >
        待つ
      </button>
      <button type="button" id="bbye" className="link" onClick={bye}>
        閉じる
      </button>
    </dialog>
  );
}

/** どの画面の操作よりも先に、確認の窓と、保存の失敗と、保存しないまま移ろうとしたことを受ける */
function guard(e: MouseEvent) {
  const t = e.target as HTMLElement;
  const b = t.closest("button");
  const stop = () => {
    e.preventDefault();
    e.stopImmediatePropagation();
    lostPaint();
  };
  if (!held && t.closest("nav button, [data-go], [data-crumb]")) {
    const ok = take();
    if (!ok || bar.left) {
      stop();
      if (ok)
        send({
          done: () => {
            t.click();
          },
        });
      return;
    }
  }
  const win = b && winOf(b);
  if (win && confirm(b, win)) {
    e.preventDefault();
    e.stopImmediatePropagation();
  } else if (b && isSave(b)) {
    if (S.failNext) {
      S.failNext = false;
      S.lostBy = retry(b);
      stop();
    } else if (S.lostBy && !bar.on) {
      S.lostBy = S.leaving = null;
      lostPaint();
    }
  } else if (
    S.lostBy &&
    !bar.on &&
    t.closest("nav button, [data-go], [data-crumb], tr[data-name]:not(.cur)")
  ) {
    S.leaving = t;
    stop();
    $("lostdo").focus();
  }
}

// ---- 画面の行き来
/** 道筋と、左の目次の印を描き直す */
export function crumbs(): void {
  barView.redraw();
  fit();
}
export function enter(x: At, way: "in" | "nav", by?: HTMLElement): void {
  // 表を先に引く。無い画面の名なら、道筋も画面も変えずに、ここで例外になる
  const { nav } = routes[x.go];
  routes[trail.at(-1)?.go ?? x.go].leave?.();
  here = keyOf(by?.dataset ?? nav ?? { go: x.go });
  const k = trail.findIndex((y) => y.go === x.go && y.d === x.d);
  trail = way === "nav" ? [x] : [...trail.slice(0, k < 0 ? undefined : k), x];
  document.querySelectorAll("main").forEach((m) => {
    m.hidden = m.id !== x.go;
  });
  crumbs();
}
export function goTo(t: HTMLElement, way: "in" | "nav"): void {
  const go = t.dataset.go as Go;
  S.onceBack = null;
  if (go === "box") {
    openBox(deliveries[Number(t.dataset.d)]);
    return;
  }
  if (go === "bulk" && !t.closest("#todo")) S.kfrom = null;
  if (go === "goods") S.adding = !!t.dataset.add;
  enter(
    { go },
    way === "nav" || go === "home" || go === "boxes" ? "nav" : "in",
    way === "nav" ? t : undefined,
  );
  routes[go].arrive?.(t);
  closeMenu(); // 焦点を取らない画面（まだ使えません）へ移っても閉じる
}
/** 道筋で戻ったときと同じに描き直す */
export const repaint = (go: Go) => {
  routes[go].back?.();
};
export const regTry = (): void => {
  if (reg.ok) saveReg({ at: clock() });
  summary();
};

/** −＋ と上下の矢印で、数の欄を増減する。m の商品だけは 0.1 ずつ。受けない字は、動かさない */
function bump(box: HTMLInputElement, n: number) {
  const m = box.dataset.u === "m";
  const { whole, why } = typedIn(box);
  const to = String(m ? Math.max(0, whole + n * 10) / 100 : Math.max(0, whole + n));
  if (why || to === box.value) return; // 0 から減らしただけで input を送ると、打ったことになる
  box.value = to;
  box.dispatchEvent(new window.Event("input", { bubbles: true }));
  // 続けて打つ数が、後ろにつながらない。select は、browser によって焦点も移す
  box.setSelectionRange(0, to.length);
}
/** どの画面にもある操作を受け始め、始めの画面を開く */
export function init(all: Record<Go, Route>) {
  routes = all;
  lostPaint();
  document.addEventListener("mousedown", afterShut, true);
  document.addEventListener("click", afterShut, true);
  document.addEventListener("click", guard, true);
  document.addEventListener("click", (e) => {
    const t = e.target as HTMLElement;
    const box = t.dataset.step && t.closest(".step")?.querySelector("input");
    if (box) bump(box, Number(t.dataset.step));
    if (t.dataset.go) goTo(t, t.closest("nav") ? "nav" : "in");
  });
  // 窓を読み直すキー。× と同じに打ちかけを積み、書く物が残っている間は読み直させない（UI-WRITE-D11 の 4）
  document.addEventListener(
    "keydown",
    (e) => {
      if (e.key !== "F5" && !(e.ctrlKey && e.key.toLowerCase() === "r")) return;
      if (!take() || bar.left) e.preventDefault();
    },
    true,
  );
  document.addEventListener("keydown", (e) => {
    const t = e.target as HTMLElement;
    if (!(e.key === "ArrowUp" || e.key === "ArrowDown") || !t.matches(".step input")) return;
    if (e.isComposing) return; // 変換の候補を選んでいる
    e.preventDefault();
    bump(t as HTMLInputElement, e.key === "ArrowUp" ? 1 : -1);
  });
  watchFit();
  brows();
  paint();
  if (SCENE === "loading") {
    boot("loading");
    setTimeout(() => {
      goTo(NAV("home"), "nav");
    }, 4000);
  } else if (SCENE === "broken") boot("broken");
  else goTo(NAV(done.v ? "backup" : on("home") ? "home" : "goods"), "nav");
}
