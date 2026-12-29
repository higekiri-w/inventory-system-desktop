// 設定の「レジとの接続」の右の面。今の状態を確かめ、Square の鍵を受け取ってつなぐ（58）
import type { MouseEvent } from "react";
import { all } from "../data/goods";
import {
  askJoin,
  askNow,
  reg,
  type Joined,
  type RegisterLinkView,
  type RegisterShop,
} from "../data/config";
import { unsent } from "../data/price";
import { bills } from "../data/sales";
import { held, send } from "../data/send";
import { Btn, Err, H2, Notice, Slim, view } from "../parts";
import { $, focusIn, soon } from "../shared";
import { S, on } from "../state";
import { COMMON, LINK } from "../words";
import { summary } from "./home";
import { lrest, makeLinks } from "./link";
import { goTo } from "./shell";

/** 今の接続。undefined は確かめている途中か、読めなかった。null はまだつないでいない */
let now: RegisterLinkView | null | undefined;
/** 状態を読めなかった訳 */
let bad = "";
/** 「アクセストークンを変更」を押した */
let again = false;
/** 「もう一度試す」を押して、返事を待っている */
let trying = false;
/** つないだ直後だけ。left は、コピーに鍵が残ったかもしれない */
let did: { left: boolean } | null = null;
/** 貼った鍵で見えた店。選ぶまで何も保存しない */
let shops: RegisterShop[] = [];
/** 鍵の欄のすぐ下に出す、断られた訳 */
let no = "";
/** 送っている間に、ボタンの所に出す言葉 */
let busy = "";
/** 面の中身が替わった時刻。0.5 秒は押しを受けない（UI-WRITE-D1） */
let turned = 0;
/** いちばん新しい確かめの番号。前に始めた確かめの返事は使わない */
let asks = 0;
/** 次に確かめる時計。undefined は、確かめが走っているか、もう確かめない */
let timer: ReturnType<typeof setTimeout> | undefined;
export const linkView = view();

// config.tsx の一覧が、読み込む時に受け取る。const だと、互いに読み込む順で、まだ無いことがある
export function linkText(): string {
  if (bad) return "接続状態を確認できません";
  if (now === undefined) return COMMON.checking;
  if (again) return "アクセストークンを変更中です";
  if (!now) return "未接続";
  if (now.problem === "needs_reconnect") return "再接続が必要です";
  return now.problem ? "接続できません" : "接続済みです";
}

const box = () => document.querySelector<HTMLInputElement>("#cpane [data-key]");
/** 欄・店・断りの文を、まとめて始めに戻す。面を作り直す前、画面を離れるとき、つながったときに呼ぶ（UI-LINK-D1） */
export function blank(): void {
  const b = box();
  if (b) b.value = "";
  shops = [];
  no = "";
}
/** Square に 1 回確かめる。quiet は、今の警告を出したまま確かめる。
 *  quiet でなければ、画面を描いて焦点を移す前に呼ぶ。後だと、焦点が前の状態の見出しへ行く（UI-LINK-D2） */
export function probe(quiet = false): void {
  clearTimeout(timer);
  timer = undefined;
  if (!quiet) {
    blank();
    now = undefined;
    bad = "";
    again = trying = false;
    did = null;
  }
  linkView.patch();
  const n = ++asks;
  void askNow().then((r) => {
    if (n !== asks) return;
    const was = trying ? "" : linkText();
    trying = false;
    now = r.v;
    bad = r.no ?? "";
    if (linkText() !== was) turned = Date.now();
    linkView.patch();
    // つながらない間は、この面を出している限り、30 秒ごとに見る
    if (now?.problem === "unreachable")
      timer = setTimeout(() => {
        if (!$("config").hidden && S.cpick === "reg") probe(true);
      }, 30_000);
  });
}
export function toLink(): void {
  const b = document.createElement("button");
  b.dataset.go = "link";
  goTo(b, "in");
}
/** 欄の鍵を送る。shop を渡せば、その店につなぐ */
function join(shop?: RegisterShop) {
  if (held) return;
  const key = box()?.value ?? "";
  const first = now === null;
  no = "";
  busy = shop ? LINK.connecting : COMMON.checking;
  linkView.patch();
  send<Joined>({
    quiet: true,
    // 失敗も返事として受ける。send の帯は、要求を鍵ごと持ち続ける
    ask: () => askJoin(key, shop).then((data) => ({ status: "ok" as const, data })),
    done: (r) => {
      busy = "";
      turned = Date.now();
      shops = r.shops ?? [];
      no = r.no ?? "";
      if (r.shop) {
        now = { seller: r.shop.seller, shop: r.shop.name, problem: null };
        did = { left: r.left };
        again = false;
        blank();
        if (first && on("link")) {
          makeLinks();
          summary();
        }
      }
      linkView.patch();
      if (no) box()?.focus();
      else focusIn("cpane", r.shop ? "h2" : "h3");
      if (r.shop && first && on("link") && lrest()) toLink();
    },
    refused: () => undefined,
  });
}
export function pressLink(act: string, id: string | undefined, e: MouseEvent): void {
  if (soon(e, turned)) return;
  if (act === "linkkey") join();
  if (act === "linkyes") join(shops.find((s) => s.id === id));
  if (act === "linktry") {
    trying = true;
    if (timer) probe(true);
    else linkView.patch(); // もう走っている確かめの返事を待つ
    focusIn("cpane", "h2");
  }
  if (act === "linkagain") {
    again = true;
    did = null;
    turned = Date.now();
    linkView.patch();
    box()?.focus();
  }
}

const Shop = ({ seller, name }: { seller: string; name: string }) => (
  <Slim
    rows={[
      ["事業者", seller],
      ["店舗", name],
    ]}
  />
);
const Form = () => (
  <>
    <p style={{ marginTop: 14 }}>{LINK.guide}</p>
    <div className="ask">
      <label>
        Squareのアクセストークン
        <input
          type="password"
          className={no ? "text bad" : "text"}
          data-key=""
          autoComplete="off"
          onInput={() => {
            shops = [];
            no = "";
            linkView.patch();
          }}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.nativeEvent.isComposing) join();
          }}
        />
      </label>
      {no && <Err>{no}</Err>}
      {busy ? (
        <strong className="busy">{busy}</strong>
      ) : (
        <Btn act="linkkey" cls={shops.length ? "sub2" : "main"}>
          {now ? "再接続する" : "確認"}
        </Btn>
      )}
      {shops.length > 0 && (
        <>
          <h3 tabIndex={-1}>{LINK.askShop}</h3>
          <p>{LINK.shopIsFinal}</p>
          {shops.map(({ id, seller, name }) => (
            <div key={id}>
              <Shop seller={seller} name={name} />
              {!busy && (
                <Btn act="linkyes" cls="main" name={id}>
                  接続する
                </Btn>
              )}
            </div>
          ))}
        </>
      )}
    </div>
  </>
);
/** 前に受け取った分と、まだ届いていない売価 */
function Received() {
  const wait = all().filter(unsent).length;
  return (
    <Slim
      rows={[
        ["最後に受け取った", reg.at],
        ["今日の会計", `${bills.length}件`],
        ...(wait ? [["届いていない売価", `${wait}商品`] as [string, string]] : []),
      ]}
    />
  );
}
/** 売上と、レジの商品をつなぐ PR が使う操作 */
function More({ off }: { off: boolean }) {
  const take = on("sales") && !off;
  const rest = on("link") ? lrest() : 0;
  if (!take && !rest) return null;
  return (
    <div className="ask">
      {take && (
        <Btn act="regtry" cls="main">
          今すぐ受け取る
        </Btn>
      )}
      {rest > 0 && <Btn act="reglinks" cls="sub2">{`レジの商品と合わせる（あと${rest}）`}</Btn>}
    </div>
  );
}
/** 見本の裏側（check/sample/back.ts）の返事を替える */
const Demos = ({ list }: { list: [act: string, t: string][] }) => (
  <div className="ask">
    {list.map(([act, t]) => (
      <Btn act={act} cls="undo" key={act}>{`見本：${t}`}</Btn>
    ))}
  </div>
);
/** 確かめた後の面 */
function State({ x }: { x: RegisterLinkView | null }) {
  const old = x?.problem === "needs_reconnect";
  const off = x?.problem === "unreachable";
  const ok = !!x && !old && !off;
  return (
    <>
      {ok && !did && !again && <p className="lead">{LINK.ok}</p>}
      {off && (
        <Notice
          first={LINK.offline}
          act={
            trying ? (
              <strong className="busy">{COMMON.checking}</strong>
            ) : (
              <Btn act="linktry" cls="undo">
                {COMMON.retry}
              </Btn>
            )
          }
        >
          {COMMON.checkNet}
        </Notice>
      )}
      {old && <Notice first={LINK.reconnect} />}
      {x && <Shop seller={x.seller} name={x.shop} />}
      {did?.left && <Notice first={LINK.keyLeft}>{LINK.copyOther}</Notice>}
      {(old || off) && <p style={{ marginTop: 14 }}>{LINK.othersWork}</p>}
      {x && !again && on("sales") && <Received />}
      {!x || old || again ? <Form /> : <More off={off} />}
      {ok && !again && (
        <p className="bare">
          <Btn act="linkagain" cls="undo">
            アクセストークンを変更
          </Btn>
        </p>
      )}
      {on("all") && (
        <Demos
          list={
            ok
              ? [
                  ["regoff", "接続できないとき"],
                  ["regexp", "期限が切れたとき"],
                  ["regnew", "初めての接続"],
                ]
              : [["regon", "接続できたとき"]]
          }
        />
      )}
    </>
  );
}
export function Connect() {
  linkView.useKey();
  const [first, ...more] = bad.split(/(?<=。)/);
  return (
    <>
      <H2>{did ? LINK.done : now === null ? "Squareに接続" : LINK.title}</H2>
      {bad ? (
        <Notice first={first}>{more}</Notice>
      ) : now === undefined ? (
        <p>{COMMON.checking}</p>
      ) : (
        <State x={now} />
      )}
    </>
  );
}
