// 確認の窓を通す。n は、答えるまで決められないことの数。どれも、前からの動きになる方（「いいえ」「まだ」）で答える
import assert from "node:assert";

export function yes($, n = 0) {
  const all = (css) => [...$("cdlg").querySelectorAll(css)];
  assert.ok($("cdlg").open, "確認の窓が出ていない");
  assert.equal(all(".need").length, n, $("cleft").textContent);
  assert.equal($("cgo").disabled, n > 0);
  for (const k of all("[data-v=no]").keys()) all("[data-v=no]")[k].click();
  for (const k of all("[data-ok]").keys()) all("[data-ok]")[k].click();
  assert.equal($("cgo").disabled, false);
  $("cgo").click();
  assert.equal($("cdlg").open, false);
}
