// バックアップ（#backup）の骨組み。下絵の静的な HTML の写し

export const Backup = () => (
  <main id="backup" className="split" hidden>
    <div className="left">
      <header>
        <p className="now" id="unow" role="status" />
      </header>
      <div className="sheet">
        <table>
          <colgroup id="ucols" />
          <thead>
            <tr id="uhead" />
          </thead>
          <tbody id="ulist" />
        </table>
      </div>
    </div>
    <section id="upane" className="pane" aria-label="バックアップの決まりと、選んだ控え" />
    <footer>
      <p id="uwill" />
      <button id="ugo">今すぐバックアップ</button>
    </footer>
  </main>
);
