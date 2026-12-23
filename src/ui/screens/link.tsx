// レジの商品と合わせる（#link）の骨組み。下絵の静的な HTML の写し

export const Link = () => (
  <main id="link" className="split" hidden>
    <div className="left">
      <header>
        <p className="now" id="lnow" role="status" />
      </header>
      <div className="sheet">
        <table>
          <colgroup>
            <col />
            <col />
            <col className="h1" />
            <col className="h1" />
            <col className="h2" />
          </colgroup>
          <thead>
            <tr>
              <th>レジの商品</th>
              <th>店の商品</th>
              <th className="num">レジ</th>
              <th className="num">アプリ</th>
              <th className="word quiet">状態</th>
            </tr>
          </thead>
          <tbody id="llist" />
        </table>
      </div>
    </div>
    <section id="lpane" className="pane" aria-label="選んでいる商品" />
    <footer>
      <p id="lwill" />
      <button id="lundo" className="back" hidden>
        元に戻す
      </button>
      <button id="lgo">全部アプリの売価にする</button>
    </footer>
  </main>
);
