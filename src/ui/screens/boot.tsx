// 開いている途中と、開けないとき（#boot）の骨組み。下絵の静的な HTML の写し

export const Boot = () => (
  <main id="boot" className="split one" hidden>
    <div className="left">
      <div id="bootbox" role="status" />
    </div>
  </main>
);
