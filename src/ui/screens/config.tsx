// 設定（#config）。1 か所で変えると、使っている所が全部変わる。前の記録は変えない
import { Fragment, type InputHTMLAttributes, type ReactNode } from "react";
import { deliveries, pending } from "../data/box";
import {
  DEPTS,
  TAX,
  addDept,
  deptLimit,
  reg,
  removeDept,
  removeTax,
  saveLimit,
  saveReg,
  saveTax,
} from "../data/config";
import { all, deptName, saveItem } from "../data/goods";
import { unsent } from "../data/price";
import { bills, pace } from "../data/sales";
import type { Item } from "../data/types";
import { fit } from "../fit";
import {
  Btn,
  Err,
  Field,
  H2,
  Pane,
  SearchBox,
  Slim,
  Stepper,
  dataOf,
  useMark,
  view,
} from "../parts";
import { $, digits, focusIn, have, plain } from "../shared";
import { S, SCENE, on } from "../state";
import { summary } from "./home";
import { lrest, makeLinks } from "./link";
import { deptOptions } from "./regist";
import { goTo, regTry } from "./shell";

// ---- 決まりを読む。ほかの画面も使う
const TODAY = "2026-12-22";
export const rateAt = (day: string): number => TAX.filter((x) => x[0] <= day).at(-1)?.[1] ?? NaN;
export const taxOf = (day: string = TODAY): number => rateAt(day);
const deptOf = (d: string) => {
  const r = deptLimit[d];
  return r === undefined ? "pace" : r;
};
/** 商品に決めてあればそれ、なければ部門の決まり */
const ruleOf = (i: Item) => (i.limit !== undefined ? i.limit : deptOf(deptName(i)));
/** 売れて残り1つになったら知らせる。よく売れる商品（3か月に6つ以上）は、2週間ぶんとゆとりを切ったら知らせる */
const lowAt = (i: Item) => {
  const t = (pace(i) / 90) * 14;
  return pace(i) >= 6 ? Math.ceil(t + Math.sqrt(t)) : 1;
};
/** この数以下で知らせる。知らせない商品と、売れ方から決めるのにまだ売れていない商品は -1 */
export const lowLine = (i: Item): number => {
  const r = ruleOf(i);
  return r === null ? -1 : r !== "pace" ? r : pace(i) > 0 ? lowAt(i) : -1;
};
export const coming = (i: Item): boolean =>
  deliveries.some((d) => d.lines.some((l) => l.i === i && pending(l) > 0));
/** 売れ方を読むまでは、少ないと言わない */
export const few = (i: Item): boolean => on("sales") && !i.gone && !i.sale && have(i) <= lowLine(i);
export const isLow = (i: Item): boolean => few(i) && !coming(i);
export const ruleText = (i: Item): string => {
  const r = ruleOf(i);
  if (r === null) return "知らせない";
  if (lowLine(i) < 0) return "売れてから";
  return `${lowLine(i)}${i.unit}以下${r === "pace" ? "（おまかせ）" : ""}`;
};

// ---- 画面
S.cpick = "low";
S.cdept = "";
S.csaid = "";
/** エラーを出す欄の、data-* の名 */
type Box = "rate" | "from" | "newd";
/** 右の面で打った欄のエラー */
let bad: { at: Box; text: string } | null = null;
const confView = view();
const lineView = view(); // 打つたびに、エラー・知らせの商品の数・下の帯だけを描く

const jday = (t: string) => {
  const [y, m, d] = t.split("-").map(Number);
  return `${y}年${m}月${d}日`;
};
const inDept = (d: string) => all().filter((i) => deptName(i) === d).length;
const future = () => TAX.filter((x) => x[0] > TODAY);
const limitText = (d: string) => {
  const r = deptOf(d);
  return r === null ? "知らせない" : r === "pace" ? "おまかせ" : `${r}以下で知らせる`;
};
const SIZES: [id: string, name: string, num: number, text: number][] = [
  ["l", "大きい", 76, 18],
  ["m", "ふつう", 57, 18],
  ["s", "小さい", 51, 16],
];
const regNow = () => {
  if (reg.state === "on") return `つながっています。${reg.at}まで受け取りました`;
  if (reg.state === "off") return `つながりません。${reg.at}までの売上を出しています`;
  if (reg.state === "expired") return `つなぎ直しが要ります。${reg.at}までの売上を出しています`;
  return reg.state === "new" ? "まだつないでいません" : "どの店につなぐかを確かめています";
};
const taxNow = () => {
  const next = future().at(0);
  return `今は${rateAt(TODAY)}%。${next ? `${jday(next[0])}から${next[1]}%になります` : "変わる日が決まったら、先に入れておけます"}`;
};
/** 左の一覧。now は、今の決まりを言う 1 文 */
const CONF: { id: string; sec: string; t: string; now: () => string; icon: ReactNode }[] = [
  {
    id: "size",
    sec: "見た目",
    t: "文字の大きさ",
    now: () =>
      `画面の字と数字の大きさです。今は「${SIZES.find((x) => x[0] === document.body.dataset.size)?.[1]}」`,
    icon: <path d="M3 19 9 5l6 14M5 14h8M15 19l3-8 3 8M16 17h4" />,
  },
  {
    id: "low",
    sec: "商品",
    t: "在庫が少ないときの知らせ",
    now: () =>
      `ホームに出すかを、部門ごとに決めます。今は${all().filter(isLow).length}商品が出ています`,
    icon: <path d="M6 16V11a6 6 0 0 1 12 0v5l2 2H4zM10 21h4" />,
  },
  {
    id: "dept",
    sec: "商品",
    t: "部門",
    now: () => `売上と日報を分ける種類です。今は${DEPTS.length}部門`,
    icon: <path d="M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z" />,
  },
  {
    id: "reg",
    sec: "レジ",
    t: "レジとのつながり",
    now: regNow,
    icon: <path d="M4 13h16v7H4zM7 13V5h10v8M10 9h4" />,
  },
  {
    id: "tax",
    sec: "日報",
    t: "消費税の率",
    now: taxNow,
    icon: (
      <>
        <path d="M6 18 18 6" />
        <circle cx="7.5" cy="7.5" r="2.5" />
        <circle cx="16.5" cy="16.5" r="2.5" />
      </>
    ),
  },
  {
    id: "demo",
    sec: "見本",
    t: "見本の場面",
    now: () => "ふだん見ない場面を出します",
    icon: <path d="M4 5h16v11H4zM9 20h6M12 16v4" />,
  },
];
let hits: typeof CONF = []; // 一覧に出している決まり
export function cpaint(): void {
  bad = null;
  const words = plain($("cq").value);
  hits = CONF.filter((c) => plain(`${c.t} ${c.now()} ${c.sec}`).includes(words));
  confView.redraw();
}
const show = () => {
  cpaint();
  focusIn("cpane", "h2");
};
/** この画面へ移ってきたとき */
export function arrive(t: HTMLElement): void {
  S.cpick = t.dataset.c ?? "low";
  S.csaid = S.cdept = "";
  $("cq").value = "";
  show();
}

// ---- 左の一覧
/** 数を打つたびに、出る商品の数が変わる */
const Live = ({ now }: { now: () => string }) => {
  lineView.useKey();
  return now();
};
function Menu() {
  const n = confView.useKey();
  return (
    <div className="sheet" id="clist">
      <Fragment key={n}>
        {hits.map((c, k) => (
          <Fragment key={c.id}>
            {(!k || hits[k - 1].sec !== c.sec) && <h2>{c.sec}</h2>}
            <button
              data-c={c.id}
              className={c.id === S.cpick ? "on" : ""}
              onClick={() => {
                S.cpick = c.id;
                S.cdept = S.csaid = "";
                show();
              }}
            >
              <svg viewBox="0 0 24 24" aria-hidden="true">
                {c.icon}
              </svg>
              <span>
                <b>{c.t}</b>
                <small>{c.id === "low" ? <Live now={c.now} /> : c.now()}</small>
              </span>
            </button>
          </Fragment>
        ))}
        {n > 0 && !hits.length && <p>見つかりません。</p>}
      </Fragment>
    </div>
  );
}

// ---- 右の面
const Head = ({ t, children }: { t: string; children: ReactNode }) => (
  <>
    <H2>{t}</H2>
    <p className="lead">{children}</p>
  </>
);
/** 打つ欄と、そのすぐ下のエラー */
function Typed({
  at,
  label,
  ...props
}: InputHTMLAttributes<HTMLInputElement> & {
  at: Box;
  label?: string;
}) {
  lineView.useKey();
  const text = bad?.at === at ? bad.text : "";
  const cls = useMark(!!text, "bad");
  const input = <input {...props} {...{ [`data-${at}`]: "" }} className={cls} />;
  return (
    <>
      {label ? (
        <label>
          {label}
          {input}
        </label>
      ) : (
        input
      )}
      {text && <Err>{text}</Err>}
    </>
  );
}
const Size = () => (
  <>
    <Head t="文字の大きさ">押すと、すぐに変わります。</Head>
    {SIZES.map(([id, name, num, text]) => (
      <button
        type="button"
        className="size"
        data-act="csize"
        data-name={id}
        aria-pressed={id === document.body.dataset.size}
        key={id}
      >
        <b>{name}</b>
        <span style={{ fontSize: text }}>
          コットン糸 赤<br />
          店の在庫
        </span>
        <em style={{ fontSize: num }}>12</em>
      </button>
    ))}
  </>
);
const Tax = () => (
  <>
    <Head t="消費税の率">日報の消費税の計算に使います。</Head>
    <p className="big" style={{ fontSize: "calc(60px * var(--k))" }}>
      {rateAt(TODAY)}
      <small>%</small>
    </p>
    {future().length > 0 && (
      <Slim
        rows={future().map(([d, r]) => [
          `${jday(d)}から`,
          <>
            {`${r}% `}
            <button type="button" data-day={d} data-act="cdel" className="tlink drop">
              消す
            </button>
          </>,
        ])}
      />
    )}
    <div className="ask">
      <strong style={{ fontSize: 20 }}>率を変える</strong>
      <div className="row2">
        <Typed at="rate" label="何%" inputMode="numeric" />
        <Typed at="from" label="いつから" type="date" min="2026-12-23" />
      </div>
      <Btn act="cset" cls="main">
        この日から変える
      </Btn>
      <p style={{ marginTop: 10 }} className="quiet">
        前の売上と日報は変わりません。
      </p>
    </div>
  </>
);
const Demo = () => (
  <>
    <Head t="見本の場面">この下絵だけのものです。</Head>
    {[
      ["empty", "使い始めの日"],
      ["loading", "開いている途中"],
      ["broken", "データを開けないとき"],
    ]
      .filter(([v]) => v !== SCENE)
      .map(([v, t]) => (
        <Btn act="scene" name={v} cls="like" key={v}>
          {t}
        </Btn>
      ))}
    <Btn act="many" cls="like">
      レジと違う値段が多いとき
    </Btn>
    {SCENE && (
      <Btn act="scene" name="" cls="like">
        ふだんの見本に戻す
      </Btn>
    )}
  </>
);
const Demos = ({ list }: { list: [act: string, t: string][] }) =>
  list.map(([act, t]) => <Btn act={act} cls="undo" key={act}>{`見本：${t}`}</Btn>);
const Login = () => (
  <div className="ask">
    <Btn act="reglogin" cls="main">
      Squareにログインする
    </Btn>
    <Demos list={[["regon", "つながったとき"]]} />
  </div>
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
const Check = () => (
  <>
    <Head t="この店につなぎますか">
      {reg.from === "new" ? "ほかの店の売上が混ざらないように確かめます。" : "前と同じ店です。"}
    </Head>
    <Slim
      rows={[
        ["事業者", "見本の手芸店"],
        ["店舗", "本店"],
        ["使い道", "本番"],
      ]}
    />
    <div className="ask">
      <Btn act="regyes" cls="main">
        この店につなぐ
      </Btn>
      <Btn act="regno" cls="sub2">
        ちがう店です
      </Btn>
    </div>
  </>
);
function Reg() {
  if (reg.state === "new")
    return (
      <>
        <Head t="Squareにつなぐ">売上を受け取り、商品と売価を送ります。</Head>
        <Login />
      </>
    );
  if (reg.state === "check") return <Check />;
  if (reg.state === "expired")
    return (
      <>
        <Head t="レジとのつながり">
          <span className="ng">つなぎ直しが必要です。</span>
        </Head>
        <Received />
        <p style={{ marginTop: 14 }}>商品や仕入れは、そのまま使えます。</p>
        <Login />
      </>
    );
  return (
    <>
      <Head t="レジとのつながり">
        {reg.ok ? "売上は自動で受け取ります。" : <span className="ng">レジとつながりません。</span>}
      </Head>
      <Received />
      {!reg.ok && <p style={{ marginTop: 14 }}>レジに送り残しがあるかは、レジで確かめます。</p>}
      <div className="ask">
        <Btn act="regtry" cls="main">
          {reg.ok ? "今すぐ受け取る" : "もう一度つなぐ"}
        </Btn>
        {lrest() > 0 && (
          <Btn act="reglinks" cls="sub2">{`レジの商品と合わせる（あと${lrest()}）`}</Btn>
        )}
        <Demos
          list={
            reg.ok
              ? [
                  ["regoff", "つながらないとき"],
                  ["regexp", "期限が切れたとき"],
                  ["regnew", "初めてつなぐとき"],
                ]
              : [["regon", "つながったとき"]]
          }
        />
      </div>
    </>
  );
}
/** 部門の 1 つ。「部門」から開いたときだけ、消せる */
function Dept({ d }: { d: string }) {
  const n = inDept(d);
  const v = deptOf(d);
  const ways: [act: string, t: string, on: boolean][] = [
    ["cpace", "おまかせ（売れ方から）", v === "pace"],
    ["con", "決めた数で知らせる", typeof v === "number"],
    ["coff", "知らせない", v === null],
  ];
  return (
    <>
      <Head t={d}>{`商品 ${n}`}</Head>
      <div className="ask">
        <strong style={{ fontSize: 20 }}>在庫が少ないとき</strong>
        {ways.map(([act, t, on]) => (
          <button type="button" data-act={act} aria-pressed={on} key={act}>
            {t}
          </button>
        ))}
        {v === "pace" && (
          <p style={{ marginTop: 12 }} className="quiet">
            売れて残り1つか、よく売れる商品は2週間ぶんで出します。
          </p>
        )}
        {typeof v === "number" && (
          <>
            <p style={{ margin: "14px 0 6px" }}>この数以下で、ホームに出す</p>
            <Stepper>
              <Field data-low="" inputMode="numeric" first={v} aria-label="この数以下で知らせる" />
            </Stepper>
          </>
        )}
      </div>
      {S.cpick === "dept" && (
        <div className="ask">
          {n ? (
            <p className="quiet">商品があるので、部門は消せません。</p>
          ) : (
            <Btn act="cgone" cls="sub2 drop">
              この部門を消す
            </Btn>
          )}
        </div>
      )}
      <p className="bare">
        <Btn act="cback" cls="undo to">
          部門の一覧へ
        </Btn>
      </p>
    </>
  );
}
/** 部門の一覧。「知らせ」と「部門」の両方で使う */
function Depts() {
  const low = S.cpick === "low";
  return (
    <>
      <Head t={low ? "在庫が少ないときの知らせ" : "部門"}>
        {low ? "部門を押すと、知らせ方を選べます。" : "使わない部門は消せます。"}
      </Head>
      {DEPTS.map((d) => (
        <Btn act="cone" name={d} cls="like" key={d}>
          {d}
          <small>{low ? limitText(d) : `商品 ${inDept(d)}`}</small>
        </Btn>
      ))}
      {low ? (
        <p className="quiet" style={{ marginTop: 12 }}>
          商品の画面で決めた数があれば、そちらを使います。
        </p>
      ) : (
        <div className="ask">
          <Typed at="newd" autoComplete="off" aria-label="新しい部門の名前" />
          <Btn act="cadd" cls="main">
            ＋ 新しい部門
          </Btn>
        </div>
      )}
    </>
  );
}
function Body() {
  if (S.cpick === "size") return <Size />;
  if (S.cpick === "tax") return <Tax />;
  if (S.cpick === "demo") return <Demo />;
  if (S.cpick === "reg") return <Reg />;
  return S.cdept ? <Dept d={S.cdept} /> : <Depts />;
}

// ---- 右の面の操作
const boxOf = (at: string) => $("cpane").querySelector<HTMLInputElement>(`[data-${at}]`);
const refuse = (at: Box, text: string) => {
  bad = { at, text };
  lineView.patch();
  boxOf(at)?.focus();
  return false;
};
function setTax() {
  const v = boxOf("rate")?.value.normalize("NFKC").trim() ?? "";
  const from = boxOf("from")?.value ?? "";
  if (!/^\d{1,2}$/.test(v)) return refuse("rate", "0から99の数");
  if (from <= TODAY) return refuse("from", "明日より後の日");
  saveTax(from, +v);
  S.csaid = `${jday(from)}から${+v}%にします。売価は変えません。`;
  return true;
}
function newDept() {
  const n = boxOf("newd")?.value.normalize("NFKC").trim() ?? "";
  if (!n || DEPTS.includes(n)) return refuse("newd", n ? "もうあります" : "名前を打つ");
  addDept(n);
  S.csaid = `${n}を足しました。`;
  deptOptions();
  return true;
}
function dropDept() {
  removeDept(S.cdept);
  S.csaid = `${S.cdept}を消しました。`;
  S.cdept = "";
  deptOptions();
}
const toLink = () => {
  const b = document.createElement("button");
  b.dataset.go = "link";
  goTo(b, "in");
};
const setReg = (state: string, said: string) => {
  saveReg({ state });
  S.csaid = said;
};
/** レジの操作。ほかの画面へ移ったら false */
function pressReg(act: string) {
  if (act === "regtry") {
    regTry();
    S.csaid = reg.ok
      ? "受け取りました。"
      : "まだつながりません。つながると、残りを自動で受け取ります。";
  }
  if (act === "regon") setReg("on", "");
  if (act === "regoff") setReg("off", "");
  if (act === "regexp") setReg("expired", "");
  if (act === "regnew") {
    setReg("new", "");
    S.links = [];
  }
  if (act === "reglogin") {
    saveReg({ from: reg.state });
    setReg("check", "ログインは、ブラウザーで行います。（見本では省きます）");
  }
  if (act === "regno") setReg(reg.from, "つないでいません。");
  if (act === "regyes") {
    setReg("on", "つなぎました。");
    if (reg.from === "new") {
      makeLinks();
      summary();
    }
  }
  if (act === "reglinks" || (act === "regyes" && reg.from === "new" && lrest())) {
    toLink();
    return false;
  }
  return true;
}
/** 部門の知らせ方 */
function setLimit(act: string) {
  if (act === "cpace") {
    saveLimit(S.cdept, "pace");
    S.csaid = `${S.cdept}は、売れ方から知らせます。`;
  }
  if (act === "con") {
    if (typeof deptOf(S.cdept) !== "number") saveLimit(S.cdept, 1);
    S.csaid = `${S.cdept}は、${deptOf(S.cdept)}以下で知らせます。`;
  }
  if (act === "coff") {
    saveLimit(S.cdept, null);
    S.csaid = `${S.cdept}は、知らせません。`;
  }
}
function typeLimit(text: string) {
  const v = digits(text);
  if (!v || v.length > 3) return;
  saveLimit(S.cdept, +v);
  summary();
  S.csaid = `${S.cdept}は、${+v}以下で知らせます。`;
  lineView.patch();
}
/** 見本: レジと違う値段の商品を 5 つ作る */
function many() {
  for (const i of all()
    .filter((x) => !x.gone && !x.clash)
    .slice(0, 5))
    saveItem(i, { clash: (i.price ?? 0) + 20, reg: (i.price ?? 0) + 20 });
  summary();
  toLink();
}
function press(act: string, { name = "", day = "" }: DOMStringMap) {
  if (act === "scene") {
    window.location.hash = name;
    window.location.reload();
    return;
  }
  if (act === "many") {
    many();
    return;
  }
  if (act === "cset" && !setTax()) return;
  if (act === "cadd" && !newDept()) return;
  if (act.startsWith("reg") && !pressReg(act)) return;
  if (act === "cdel") {
    removeTax(day);
    S.csaid = `${jday(day)}からの変更を消しました。`;
  }
  if (act === "csize") {
    document.body.dataset.size = name;
    fit();
  }
  if (act === "cone") S.cdept = name;
  if (act === "cback") S.cdept = "";
  if (act === "cone" || act === "cback") S.csaid = "";
  setLimit(act);
  if (act === "cgone") dropDept();
  summary();
  show();
}
function Detail() {
  const n = confView.useKey();
  return (
    <Pane
      id="cpane"
      aria-label="選んでいる設定"
      onInput={(e) => {
        const d = dataOf(e) ?? {};
        if (bad && bad.at in d) {
          bad = null;
          lineView.patch();
        }
        if ("low" in d) typeLimit((e.target as HTMLInputElement).value);
      }}
      onClick={(e) => {
        const d = dataOf(e);
        if (d?.act) press(d.act, d);
      }}
    >
      {n > 0 && <Body key={n} />}
    </Pane>
  );
}
function Will() {
  confView.useKey();
  lineView.useKey();
  return <p id="cwill">{S.csaid}</p>;
}
export const Config = () => (
  <main id="config" className="split" hidden>
    <div className="left">
      <div className="find">
        <SearchBox
          id="cq"
          autoComplete="off"
          placeholder="設定を探す"
          aria-label="設定を探す"
          onInput={cpaint}
        />
      </div>
      <Menu />
    </div>
    <Detail />
    <footer>
      <Will />
    </footer>
  </main>
);
