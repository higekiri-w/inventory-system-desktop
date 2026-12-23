// 棚卸し（#take）の骨組み。下絵の静的な HTML の写し
import { SearchBox } from "../parts";

export const Take = () => (
  <main id="take" className="split" hidden>
    <div className="left">
      <header className="hrow">
        <p className="now" id="tnow" role="status" />
        <button type="button" id="tzerob" className="tlink2">
          在庫なしをまとめて選ぶ
        </button>
      </header>
      <div className="find">
        <SearchBox
          id="tq"
          autoComplete="off"
          placeholder="読む、名前か番号を打つ"
          aria-label="数える商品を探す"
        />
        <select id="tmaker" aria-label="メーカーで絞る" />
        <div className="seg">
          <button id="tleft" aria-pressed="true">
            まだの商品
          </button>
          <button id="tall" aria-pressed="false">
            全部
          </button>
        </div>
      </div>
      <div className="sheet">
        <table>
          <colgroup>
            <col className="t1" />
            <col className="t2" />
            <col className="t3" />
            <col className="t6 opt" />
            <col className="t4" />
            <col className="t5" />
            <col />
          </colgroup>
          <thead>
            <tr>
              <th>商品</th>
              <th>大きさ</th>
              <th>色・柄</th>
              <th className="num opt">前回</th>
              <th className="num">アプリ</th>
              <th className="num">数えた数</th>
              <th className="word quiet">状態</th>
            </tr>
          </thead>
          <tbody id="tlist" />
        </table>
      </div>
    </div>
    <section id="tpane" className="pane" aria-label="選んでいる商品" />
    <footer>
      <p id="twill" />
      <button id="tgo" />
      <button id="tbye" data-go="home">
        ホームへ戻る
      </button>
    </footer>
  </main>
);
