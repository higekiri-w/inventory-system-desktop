// まとめて登録（#bulk）の骨組み。下絵の静的な HTML の写し

export const Bulk = () => (
  <main id="bulk" className="split one" hidden>
    <div className="left">
      <div className="form" id="kcommon">
        <h2>行に入れていないとき、これを使います</h2>
        <div className="row">
          <label>
            メーカー
            <input id="kmaker" list="nmakers" autoComplete="off" />
          </label>
          <label>
            部門
            <select id="kdept" />
          </label>
          <label>
            数え方
            <select id="kunit" />
          </label>
        </div>
      </div>
      <div className="sheet">
        <table id="ktable">
          <colgroup>
            <col className="k1" />
            <col className="km" />
            <col />
            <col className="k3" />
            <col className="k4" />
            <col className="k5" />
            <col className="k5" />
            <col className="ku" />
            <col className="kd" />
            <col className="k6" />
            <col className="kn" />
            <col className="k7" />
          </colgroup>
          <thead>
            <tr>
              <th>JAN</th>
              <th>メーカー</th>
              <th>商品名</th>
              <th>大きさ</th>
              <th>色・柄</th>
              <th className="num">売価</th>
              <th className="num">原価</th>
              <th>数え方</th>
              <th>部門</th>
              <th className="num" id="kqty" />
              <th>備考</th>
              <th />
            </tr>
          </thead>
          <tbody id="klist" />
        </table>
        <p className="kadd">
          <button type="button" id="ksame" className="link">
            ＋ 色違いの行
          </button>
          <button type="button" id="kmore" className="link">
            ＋ 空の行
          </button>
          <span className="quiet">店のシートの行をコピーして、表のどこかに貼れます</span>
        </p>
      </div>
    </div>
    <footer>
      <p id="kwill" />
      <button id="kgo" />
    </footer>
  </main>
);
