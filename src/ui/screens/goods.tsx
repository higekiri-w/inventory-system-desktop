// 商品（#goods）の骨組み。下絵の静的な HTML の写し
import { SearchBox } from "../parts";

export const Goods = () => (
  <main id="goods" className="split" hidden>
    <div className="left">
      <div className="find">
        <SearchBox
          id="q"
          autoComplete="off"
          placeholder="名前、色、番号、備考で探す"
          aria-label="商品を探す"
        />
        <button id="nopen" type="button" aria-pressed="false" aria-controls="npane">
          絞り込み・並び
        </button>
        <div id="nchips" />
      </div>
      <div className="sheet">
        <table>
          <colgroup>
            <col className="g1" />
            <col className="g2" />
            <col className="g5" />
            <col className="g6 wide" />
            <col className="g7 wide" />
            <col className="g3" />
            <col className="g4" />
            <col />
          </colgroup>
          <thead>
            <tr>
              <th>商品</th>
              <th className="kind">大きさ</th>
              <th>色・柄</th>
              <th className="wide">メーカー</th>
              <th className="wide">JAN</th>
              <th className="num">店の在庫</th>
              <th className="num">売価</th>
              <th className="word quiet">状態</th>
            </tr>
          </thead>
          <tbody id="list" />
        </table>
      </div>
    </div>
    <section id="gpane" className="pane" aria-label="選んでいる商品" />
    <section id="npane" className="pane" aria-label="絞り込みと並び" hidden>
      <h2 tabIndex={-1}>絞り込みと並び</h2>
      <label>
        問屋
        <select id="nhouse" />
      </label>
      <label>
        メーカー
        <input id="nmaker" list="nmakers" autoComplete="off" placeholder="名前を打つ" />
      </label>
      <datalist id="nmakers" />
      <label>
        部門
        <select id="ndept" />
      </label>
      <label>
        在庫
        <select id="nstock">
          <option value="">すべて</option>
          <option value="low">少ない</option>
          <option value="zero">0</option>
        </select>
      </label>
      <div className="duo">
        <label>
          売価
          <input id="nmin" inputMode="numeric" autoComplete="off" placeholder="いくらから" />
        </label>
        <label>
          {"　"}
          <input
            id="nmax"
            inputMode="numeric"
            autoComplete="off"
            placeholder="いくらまで"
            aria-label="売価、いくらまで"
          />
        </label>
      </div>
      <label>
        売れ方
        <select id="nsold">
          <option value="">すべて</option>
          <option value="no">3か月売れていない</option>
        </select>
      </label>
      <label>
        廃番
        <select id="ngone">
          <option value="">廃番は出さない</option>
          <option value="all">廃番も出す</option>
          <option value="only">廃番だけ</option>
        </select>
      </label>
      <label>
        処分価格
        <select id="nsale">
          <option value="">すべて</option>
          <option value="only">処分価格だけ</option>
          <option value="no">処分価格は出さない</option>
        </select>
      </label>
      <label>
        値札
        <select id="ntag">
          <option value="">すべて</option>
          <option value="yet">値札がまだ</option>
        </select>
      </label>
      <div className="sort">
        <label>
          並び
          <select id="gsort">
            <option value="name">名前の順</option>
            <option value="low">在庫が少ない順</option>
            <option value="house">問屋ごと</option>
            <option value="fold">色違いをまとめる</option>
          </select>
        </label>
      </div>
      <div className="ask">
        <button type="button" id="nclose" className="main">
          閉じる
        </button>
      </div>
    </section>
    <footer>
      <p id="gwill" />
      <button id="ggo" />
    </footer>
  </main>
);
