// 印刷の紙（#sheet）の骨組み。下絵の静的な HTML の写し

export const Sheet = () => (
  <main id="sheet" className="split one" hidden>
    <div className="left">
      <header id="phead">
        <div className="days">
          <button id="pprev">‹ 前の月</button>
          {/* eslint-disable-next-line jsx-a11y/heading-has-content -- 中身は、組を JSX に替えるまで legacy が書く */}
          <h2 id="ptitle" />
          <button id="pnext">次の月 ›</button>
        </div>
      </header>
      <div className="desk" id="pdesk" tabIndex={-1}>
        <article id="ppaper" aria-label="印刷する紙" />
      </div>
    </div>
    <footer>
      <p id="pwill" />
      <button id="pback" className="back">
        戻る
      </button>
      <button id="pprint" />
    </footer>
  </main>
);
