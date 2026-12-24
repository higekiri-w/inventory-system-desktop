// 移した先と、履歴の画面のボタンを受ける所。集めるときに消す
import { openSheet } from "../screens/sheet";
import { $ } from "../shared";
export { pkind, sheetDraw } from "../screens/sheet";
export function init() {
  $("wpaper").addEventListener("click", () => {
    openSheet("hist");
  });
}
