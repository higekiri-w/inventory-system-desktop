import {
  Component,
  Fragment,
  useState,
  useSyncExternalStore,
  type HTMLAttributes,
  type InputHTMLAttributes,
  type OptionHTMLAttributes,
  type ReactNode,
} from "react";
import { flushSync } from "react-dom";
import { $ } from "./shared";

/** 下絵の「描き直す関数」1 つ分。redraw は中身を作り直し（欄の値と焦点も新しくなる）、patch は作り直さずに描く。
 *  下絵は描いた直後に focus を動かすので、どちらもその場で DOM へ反映する。 */
export function view() {
  let key = 0;
  let version = 0;
  const subs = new Set<() => void>();
  const subscribe = (f: () => void) => {
    subs.add(f);
    return () => subs.delete(f);
  };
  const patch = () => {
    version++;
    flushSync(() => {
      subs.forEach((f) => {
        f();
      });
    });
  };
  return {
    useKey: () => {
      useSyncExternalStore(subscribe, () => version);
      return key;
    },
    patch,
    redraw: () => {
      key++;
      patch();
    },
  };
}

/** 中身を出せない画面。hidden は enter() が付け外しする */
export const Shut = ({ id, title, children }: { id: string; title: string; children: string }) => (
  <main id={id} className="split one" hidden>
    <div className="left">
      <div className="shutpage">
        <h2>{title}</h2>
        <p>{children}</p>
      </div>
    </div>
  </main>
);
/** 描く間の例外を、その画面だけで受ける。ほかの画面は使える */
export class Catch extends Component<
  { go: string; broke: () => void; children: ReactNode },
  { bad: boolean }
> {
  state = { bad: false };
  static getDerivedStateFromError = () => ({ bad: true });
  componentDidCatch() {
    this.props.broke();
    // 描き直した main は隠れている。今開いている画面なら出す
    if (![...document.querySelectorAll("main")].some((m) => !m.hidden))
      document.querySelector(`main#${this.props.go}`)?.removeAttribute("hidden");
  }
  render() {
    if (!this.state.bad) return this.props.children;
    return (
      <Shut id={this.props.go} title="この画面を開けません">
        アプリを閉じて、開き直してください。
      </Shut>
    );
  }
}

/** 右の面と、一覧の中身。中のボタン・欄・行の操作を、ここでまとめて受ける */
export const Pane = (props: HTMLAttributes<HTMLElement>) => <section {...props} className="pane" />;
export const List = (props: HTMLAttributes<HTMLTableSectionElement>) => <tbody {...props} />;
/** 押した所の data-*。css を渡せば、押した所を囲むその要素の data-* */
export const dataOf = (e: { target: EventTarget }, css?: string) => {
  const t = e.target as HTMLElement;
  return (css ? t.closest<HTMLElement>(css) : t)?.dataset;
};
export const H2 = ({ children, cls }: { children: ReactNode; cls?: string }) => (
  <h2 tabIndex={-1} className={cls}>
    {children}
  </h2>
);
/** 探すか絞って、1 つも無いときの一覧の文。id は探す欄 */
export const noHit = (id: string, what: string) => {
  const typed = $(id).value.trim();
  return `${typed && `「${typed}」に`}合う${what}はありません。`;
};
/** そのときの右の面。番号の読み違いに気づけるよう、探す欄 id に打った字も出す */
export function Missing({ id, title }: { id: string; title: string }) {
  const typed = $(id).value;
  return (
    <>
      <H2>{title}</H2>
      {typed.trim() && <p style={{ overflowWrap: "anywhere" }}>{typed}</p>}
    </>
  );
}
/** 付けた印を外した後は、下絵と同じく空の class が残る */
export function useMark(on: boolean, name: string) {
  const [was, setWas] = useState(on);
  if (on && !was) setWas(true);
  return on ? name : was ? "" : undefined;
}
/** 打つ欄。始めの値は作ったときのまま持つ（描き直しで変えると、React が value の属性まで書き替える） */
export function Field({
  first = "",
  cls,
  ...props
}: Omit<InputHTMLAttributes<HTMLInputElement>, "defaultValue" | "className"> & {
  first?: string | number;
  cls?: string;
}) {
  const [value] = useState(first);
  return <input {...props} className={cls} defaultValue={value} />;
}
/** 選ばれている印を、下絵と同じく属性でも持つ選択肢。selected も渡すのは、select に入る前に選んでおくため（後から選ぶと、happy-dom の値が下絵とずれる） */
export const Opt = ({
  on,
  ...props
}: OptionHTMLAttributes<HTMLOptionElement> & { on: boolean }) => (
  <option {...props} selected={on} ref={(e) => void e?.toggleAttribute("selected", on)} />
);

/** select の change を、欄で直に受ける（ref に渡す）。下絵の検査は上へ伝わらない change を送り、React の onChange には届かない */
export const heard = (set: (v: string) => void) => (e: HTMLSelectElement) => {
  const f = () => {
    set(e.value);
  };
  e.addEventListener("change", f);
  return () => {
    e.removeEventListener("change", f);
  };
};

/** 左の目次・ホーム・商品で使う絵 */
export const ICON = {
  box: (
    <>
      <path d="M3 8l9-4 9 4v9l-9 4-9-4z" />
      <path d="M3 8l9 4 9-4M12 12v9" />
    </>
  ),
  tag: (
    <>
      <path d="M3 12V4h8l10 10-8 8z" />
      <circle cx="7.5" cy="8.5" r="1.3" />
    </>
  ),
  receipt: (
    <>
      <path d="M6 3h12v18l-3-2-3 2-3-2-3 2z" />
      <path d="M9 8h6M9 12h6" />
    </>
  ),
  list: (
    <>
      <path d="M5 5h14v16H5zM9 3h6v4H9z" />
      <path d="M9 13l2 2 4-4" />
    </>
  ),
};
export const Svg = ({ children }: { children: ReactNode }) => (
  <svg viewBox="0 0 24 24" aria-hidden="true">
    {children}
  </svg>
);

export function SearchBox(props: InputHTMLAttributes<HTMLInputElement>) {
  return (
    <span className="sbox">
      <input {...props} type="search" />
      <button
        type="button"
        className="clr"
        aria-label="探す言葉を消す"
        onClick={(e) => {
          const b = e.currentTarget.previousElementSibling as HTMLInputElement;
          b.value = "";
          b.dispatchEvent(new window.Event("input", { bubbles: true }));
          b.focus();
        }}
      >
        ×
      </button>
    </span>
  );
}

const MARK = /(足りない|多い|返す|替える|数え直す|上がった|まだ|もう一度数える|ですか|違う)$/;
/** 店主が決めることにだけ印を付ける */
export const mark = (t: string) => (MARK.test(t) ? <span className="mk">{t}</span> : t);
export const Btn = ({
  act,
  cls = "",
  children,
  name,
}: {
  act: string;
  cls?: string;
  children: ReactNode;
  name?: string;
}) => (
  <button type="button" data-name={name} data-act={act} className={cls}>
    {children}
  </button>
);
export const Undo = ({ act = "undo" }: { act?: string }) => (
  <Btn act={act} cls="undo">
    選び直す
  </Btn>
);
export const Ask = ({ title, children }: { title: string; children: ReactNode }) => (
  <div className="ask">
    <strong>{mark(title)}</strong>
    {children}
  </div>
);
export const Told = ({ text, children }: { text: string; children?: ReactNode }) => (
  <div className="ask">
    <p>{text}</p>
    {children}
  </div>
);
export const Cap = ({
  t,
  cls = "",
  children,
}: {
  t: string;
  cls?: string;
  children: ReactNode;
}) => (
  <span className={`n ${cls}`}>
    <span className="cap">{t}</span>
    {children}
  </span>
);
/** 前と後の数。同じときに 1 つだけ出す所は、呼ぶ側で分ける */
export const Pair = ({
  a,
  b,
  before,
  after,
}: {
  a: ReactNode;
  b: ReactNode;
  before: string;
  after: string;
}) => (
  <>
    <Cap t={before} cls="from">
      {a}
    </Cap>
    <span className="ar" aria-hidden="true">
      →
    </span>
    <Cap t={after}>{b}</Cap>
  </>
);
/** 打った欄のすぐ下に出すエラー */
export const Err = ({ children }: { children: ReactNode }) => (
  <p className="err" role="alert">
    <span className="ng">{children}</span>
  </p>
);
/** 店の人がすることの在る知らせ。起きたことの 1 文 first を赤い太字の 1 行目にし、することは次の行に出す。その場で直すボタン act は中に置く（UI_TECH_STACK） */
export const Notice = ({
  first,
  act,
  children,
}: {
  first: string;
  act?: ReactNode;
  children?: ReactNode;
}) => (
  <div className="nt warn">
    <svg viewBox="0 0 24 24" role="img" aria-label="警告">
      <circle cx="12" cy="12" r="11" fill="#b3261e" />
      <path d="M12 6v7M12 16.6v1" stroke="#fff" strokeWidth="3" strokeLinecap="round" />
    </svg>
    <p>
      <b>{first}</b>
      {children}
    </p>
    {act}
  </div>
);
/** 額が 3 つ並ぶ結果の表。右の面に横 1 列では入らないので、名を上の段に置く */
const Tall = ({ heads, rows }: { heads: string[]; rows: [string, ...ReactNode[]][] }) => (
  <table className="res tall">
    <thead>
      <tr>
        {heads.slice(1).map((h) => (
          <th key={h}>{h}</th>
        ))}
      </tr>
    </thead>
    {rows.map(([name, ...v], n) => (
      <tbody key={n}>
        <tr>
          <th scope="rowgroup" colSpan={v.length}>
            {name}
          </th>
        </tr>
        <tr>
          {v.map((x, k) => (
            <td key={k}>{x}</td>
          ))}
        </tr>
      </tbody>
    ))}
  </table>
);
/** 結果の表。行の値が見出しより少ないときは、1 つ目の値を右の端まで広げる */
export const Table = ({ heads, rows }: { heads: string[]; rows: [string, ...ReactNode[]][] }) =>
  heads.length > 3 ? (
    <Tall heads={heads} rows={rows} />
  ) : (
    <table className="res">
      <colgroup>
        <col />
        {heads.slice(1).map((h) => (
          <col className="r2" key={h} />
        ))}
      </colgroup>
      <thead>
        <tr>
          {heads.map((h) => (
            <th key={h}>{h}</th>
          ))}
        </tr>
      </thead>
      <tbody>
        {rows.map(([name, ...v], n) => (
          <tr key={n}>
            <th scope="row">{name}</th>
            {v.length < heads.length - 1 ? (
              <td colSpan={heads.length - 1}>{v[0]}</td>
            ) : (
              v.map((x, k) => <td key={k}>{x}</td>)
            )}
          </tr>
        ))}
      </tbody>
    </table>
  );
export const Slim = ({ rows }: { rows: [string, ReactNode][] }) => (
  <dl className="slim">
    {rows.map(([a, b], k) => (
      <div key={k}>
        <dt>{a}</dt>
        <dd>{b}</dd>
      </div>
    ))}
  </dl>
);
export const Stepper = ({ children }: { children: ReactNode }) => (
  <span className="step">
    <button type="button" data-step="-1" aria-label="1減らす">
      −
    </button>
    {children}
    <button type="button" data-step="1" aria-label="1増やす">
      ＋
    </button>
  </span>
);
/** 大きさは言葉の切れ目で折る。列に入り切らない 1 語だけは、語の途中で折る */
export const Words = ({ t }: { t?: string }) =>
  (t ?? "").split(" ").map((x, k) => (
    <Fragment key={k}>
      {k > 0 && " "}
      <span className="nw">{x}</span>
    </Fragment>
  ));
