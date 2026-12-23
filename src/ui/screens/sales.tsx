// 売上（#sales）の骨組み。下絵の静的な HTML の写し
import { SearchBox } from "../parts";

export const Sales = () => (
  <main id="sales" className="split" hidden>
    <ol id="steps" aria-label="閉店の流れ" />
    <div className="left" id="sleft">
      <header>
        <div className="days">
          <button id="sprev" />
          {/* eslint-disable-next-line jsx-a11y/heading-has-content -- 中身は、組を JSX に替えるまで legacy が書く */}
          <h2 id="stitle" />
          <span id="ym">
            <select id="cyear" aria-label="年" />
            <select id="cmonth" aria-label="月" />
          </span>
          <button id="snext" />
          <button id="ssum">内訳</button>
          <div className="seg" id="sspan">
            <button id="sday">日</button>
            <button id="smonth">月</button>
            <button id="smode">年</button>
          </div>
        </div>
        <p className="now" id="snow" role="status" />
      </header>
      <div className="find">
        <SearchBox
          id="sq"
          autoComplete="off"
          placeholder="商品、金額、日付、番号"
          aria-label="売上を探す"
        />
        <div className="seg" id="sview">
          <button id="stime" />
          <button id="sgoods">商品ごと</button>
        </div>
        <select id="ssort" aria-label="並び" />
      </div>
      <div id="cal" hidden />
      <div className="sheet" id="stable">
        <table>
          <colgroup id="scols" />
          <thead>
            <tr id="shead" />
          </thead>
          <tbody id="slist" />
        </table>
      </div>
    </div>
    <section id="spane" className="pane" aria-label="選んでいる会計" />
    <div id="desk" className="desk" hidden tabIndex={-1}>
      <article id="paper" aria-label="日報の紙" />
    </div>
    <footer>
      <p id="swill" />
      <button id="sback" className="back">
        会計へ戻る
      </button>
      <button id="sgo" />
    </footer>
  </main>
);
