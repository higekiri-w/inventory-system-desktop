// CSV の取込み（#file）の骨組み。下絵の静的な HTML の写し

export const File = () => (
  <main id="file" className="split" hidden>
    <div className="left">
      <header>
        <p className="now" id="inow" role="status" />
      </header>
      <div className="sheet">
        <table>
          <colgroup>
            <col className="f1" />
            <col className="f2" />
            <col className="f3" />
            <col className="f4" />
            <col />
          </colgroup>
          <thead>
            <tr>
              <th />
              <th>商品</th>
              <th className="kind">大きさ・色</th>
              <th className="num">売価</th>
              <th className="word quiet">どうする</th>
            </tr>
          </thead>
          <tbody id="ilist" />
        </table>
      </div>
    </div>
    <section id="ipane" className="pane" aria-label="選んでいる商品" />
    <footer>
      <p id="iwill" />
      <button id="igo">この内容で取り込む</button>
      <button id="ibye" data-go="goods">
        商品へ戻る
      </button>
    </footer>
  </main>
);
