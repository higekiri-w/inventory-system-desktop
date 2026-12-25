// 枠: 左の目次、上の帯（道筋と、保存に失敗したときの帯）、画面の行き来
import { Fragment, type ReactNode } from "react";
import {
  arrive as boxesAt,
  boxWin,
  boxlist,
  brows,
  newBox,
  openBox,
  paint,
  priceWin,
} from "../box";
import { confirm, retry, type Win } from "../confirm";
import { deliveries } from "../data/box";
import { reg, saveReg } from "../data/config";
import type { Delivery } from "../data/types";
import { ICON, Svg, view } from "../parts";
import { $, NAV, R2, amount, clock, digits } from "../shared";
import { S, SCENE } from "../state";
import { arrive as backupAt, upaint } from "./backup";
import { arrive as bulkAt, bulkWin, kadd, kdraw } from "./bulk";
import { arrive as configAt, cpaint } from "./config";
import { arrive as fileAt, fileWin, ipaint } from "./file";
import { addNew, arrive as goodsAt, gpaint, tagWin } from "./goods";
import { arrive as homeAt, summary } from "./home";
import { arrive as registAt, rpaint } from "./regist";
import { arrive as salesAt, spaint } from "./sales";
import { pkind, sheetDraw } from "./sheet";
import { arrive as takeAt, tfind, tpaint, zeroWin } from "./take";
import { boot } from "./boot";
import { arrive as histAt, wpaint } from "./hist";
import { arrive as linkAt, lpaint, regWin } from "./link";
import { arrive as repriceAt, repriceWin, xpaint } from "./reprice";
import { arrive as vendorAt, vpaint } from "./vendor";

interface At {
  go: string;
  d?: Delivery;
}

S.failNext = false;
S.lostBy = null;
S.leaving = null;
/** 道筋。左の目次から入ると始めからになり、画面の中で移ると後ろに足す。同じ画面へ戻れば、そこまで縮める */
let trail: At[] = [];
let here = ""; // 左の目次で印を付けるボタン（keyOf）
const barView = view();
const lostView = view();

const title = ({ go, d }: At) => {
  const names: Record<string, string> = {
    link: "レジの商品と合わせる",
    boot: "店の在庫",
    home: "ホーム",
    boxes: "仕入れ",
    box: d ? `${d.house} ${d.day}` : "",
    goods: S.adding ? "商品を登録" : "商品",
    regist: S.redit ? "登録の内容を直す" : "1つずつ登録",
    bulk: S.kfrom ? "商品を登録" : "まとめて登録",
    file: "商品一覧.csv",
    sheet: pkind === "take" ? "棚卸しの一覧" : "仕入れと廃棄の紙",
    sales: "売上",
    take: "2026年の棚卸し",
    hist: "在庫の履歴",
    vendor: "取引先",
    config: "設定",
    backup: "バックアップ",
    reprice: "売価の一括変更",
  };
  return names[go];
};

// ---- 左の目次
/** 同じ画面へ行くボタンが 2 つあるので、data-* の 3 つで見分ける */
const keyOf = ({ go, add, c }: DOMStringMap) => [go, add, c].join();
const ADD = { go: "goods", add: "1" };
/** 左の目次に無い画面で、印を付けるボタン */
const NAVOF: Partial<Record<string, DOMStringMap>> = {
  link: { go: "config" },
  box: { go: "boxes" },
  regist: ADD,
  bulk: ADD,
  file: ADD,
};
function Go({
  go,
  add,
  c,
  cls,
  icon,
  children,
}: {
  go: string;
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
    <nav aria-label="店の在庫" inert={trail.at(-1)?.go === "boot"}>
      <Go go="home" icon={<path d="M3 11 12 4l9 7v9h-6v-6H9v6H3z" />}>
        ホーム
      </Go>
      <Go go="boxes" icon={ICON.box}>
        仕入れ
      </Go>
      <Go go="goods" icon={ICON.tag}>
        商品
      </Go>
      <Go go="goods" add="1" cls="sub">
        商品を登録
      </Go>
      <Go go="reprice" cls="sub">
        売価の一括変更
      </Go>
      <Go go="sales" icon={ICON.receipt}>
        売上
      </Go>
      <Go go="take" icon={ICON.list}>
        棚卸し
      </Go>
      <Go
        go="hist"
        icon={
          <>
            <circle cx="12" cy="12" r="9" />
            <path d="M12 7v5l4 2" />
          </>
        }
      >
        在庫の履歴
      </Go>
      <Go go="vendor" cls="low push">
        取引先
      </Go>
      <Go go="backup" cls="low">
        バックアップ
      </Go>
      <Go go="config" cls="low">
        設定
      </Go>
      <Go go="config" c="size" cls="low">
        文字の大きさ
      </Go>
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
  REPAINT[x.go]();
}
export function Bar() {
  const n = barView.useKey();
  const at = trail.at(-1);
  return (
    <div id="bar">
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
      <button
        type="button"
        id="bnewbox"
        className="go"
        hidden={at?.go !== "boxes"}
        onClick={newBox}
      >
        ＋ 新しい仕入れ
      </button>
      <button
        type="button"
        id="bnew"
        className="go"
        hidden={at?.go !== "box" || !!at.d?.old}
        onClick={() => {
          kadd(S.dv);
        }}
      >
        ＋ 商品を登録
      </button>
      <button
        type="button"
        id="more"
        className="go"
        hidden={at?.go !== "goods" || S.adding}
        onClick={addNew}
      >
        ＋ 商品を登録
      </button>
      <LostBar />
    </div>
  );
}
/** 保存に失敗したとき。画面はそのまま残し、上の帯で言う。移ろうとしたら、先に聞く */
function LostBar() {
  lostView.useKey();
  return (
    <div id="lost" role="alert" hidden={!S.lostBy}>
      <span className="ng">保存できませんでした。</span>
      <span id="lostkeep" hidden={!!S.leaving}>
        打った内容は残っています。
      </span>
      <button
        type="button"
        id="lostgo"
        className="tlink2"
        hidden={!S.leaving}
        onClick={() => {
          const t = S.leaving;
          S.lostBy = S.leaving = S.draft = null;
          lostPaint();
          t?.click();
        }}
      >
        保存しないで移る
      </button>
      <button
        type="button"
        id="lostdo"
        className="go"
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
        もう一度保存
      </button>
    </div>
  );
}
export function lostPaint(): void {
  document.body.classList.toggle("lost", !!S.lostBy);
  lostView.patch();
}
/** 保存するボタンと、先に出す確認の窓。null なら窓を出さない。tag だけは、仕入れの面のボタン */
const winOf = (b: HTMLElement): (() => Win | null) | undefined => {
  const saves: Record<string, () => Win | null> = {
    go: boxWin,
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
/** どの画面の操作よりも先に、確認の窓と、保存の失敗と、保存しないまま移ろうとしたことを受ける */
function guard(e: MouseEvent) {
  const t = e.target as HTMLElement;
  const b = t.closest("button");
  const stop = () => {
    e.preventDefault();
    e.stopImmediatePropagation();
    lostPaint();
  };
  const win = b && winOf(b);
  if (win && confirm(b, win)) {
    e.preventDefault();
    e.stopImmediatePropagation();
  } else if (b && isSave(b)) {
    if (S.failNext) {
      S.failNext = false;
      S.lostBy = retry(b);
      stop();
    } else if (S.lostBy) {
      S.lostBy = S.leaving = null;
      lostPaint();
    }
  } else if (
    S.lostBy &&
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
}
export function enter(x: At, way: "in" | "nav", by?: HTMLElement): void {
  const k = trail.findIndex((y) => y.go === x.go && y.d === x.d);
  trail = way === "nav" ? [x] : [...trail.slice(0, k < 0 ? undefined : k), x];
  here = keyOf(by?.dataset ?? NAVOF[x.go] ?? { go: x.go });
  document.querySelectorAll("main").forEach((m) => {
    m.hidden = m.id !== x.go;
  });
  crumbs();
}
export function goTo(t: HTMLElement, way: "in" | "nav"): void {
  const go = t.dataset.go ?? "";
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
  arriveOf(go)(t);
}
// 画面の file はこの file も読むので、2 つの表とも、関数は呼ぶときに引く
/** その画面へ移ってきたときにすること */
const arriveOf = (go: string) => {
  const screens: Record<string, (t: HTMLElement) => void> = {
    home: homeAt,
    link: linkAt,
    reprice: repriceAt,
    hist: histAt,
    bulk: bulkAt,
    backup: backupAt,
    config: configAt,
    vendor: vendorAt,
    regist: registAt,
    boxes: boxesAt,
    sales: salesAt,
    take: takeAt,
    goods: goodsAt,
    file: fileAt,
  };
  return screens[go];
};
/** 道筋で戻ったときの描き直し */
export const REPAINT: Record<string, () => void> = {
  link: () => {
    lpaint();
  },
  home: () => {
    summary();
  },
  boxes: () => {
    boxlist();
  },
  goods: () => {
    gpaint();
  },
  regist: () => {
    rpaint();
  },
  bulk: () => {
    kdraw();
  },
  file: () => {
    ipaint();
  },
  sales: () => {
    spaint();
  },
  take: () => {
    tfind();
    tpaint();
  },
  hist: () => {
    wpaint();
  },
  sheet: () => {
    sheetDraw();
  },
  vendor: () => {
    vpaint();
  },
  config: () => {
    cpaint();
  },
  backup: () => {
    upaint();
  },
  reprice: () => {
    xpaint();
  },
};
export const regTry = (): void => {
  if (reg.ok) saveReg({ at: clock() });
  summary();
};

/** −＋ と上下の矢印で、数の欄を増減する。m の商品だけは 0.1 ずつ */
function bump(box: HTMLInputElement, n: number) {
  const v = box.dataset.u === "m" ? (amount(box.value, "m") ?? 0) + n / 10 : +digits(box.value) + n;
  box.value = String(R2(Math.max(0, v)));
  box.dispatchEvent(new window.Event("input", { bubbles: true }));
}
/** どの画面にもある操作を受け始め、始めの画面を開く */
export function init() {
  lostPaint();
  document.addEventListener("click", guard, true);
  document.addEventListener("click", (e) => {
    const t = e.target as HTMLElement;
    const box = t.dataset.step && t.closest(".step")?.querySelector("input");
    if (box) bump(box, Number(t.dataset.step));
    if (t.dataset.go) goTo(t, t.closest("nav") ? "nav" : "in");
  });
  document.addEventListener("keydown", (e) => {
    const t = e.target as HTMLElement;
    if (!(e.key === "ArrowUp" || e.key === "ArrowDown") || !t.matches(".step input")) return;
    e.preventDefault();
    bump(t as HTMLInputElement, e.key === "ArrowUp" ? 1 : -1);
  });
  brows();
  paint();
  if (SCENE === "loading") {
    boot("loading");
    setTimeout(() => {
      goTo(NAV("home"), "nav");
    }, 4000);
  } else if (SCENE === "broken") boot("broken");
  else goTo(NAV("home"), "nav");
}
