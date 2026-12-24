// 移した先と、ほかの組の欄の操作。集めるときに消す
import { onceReset, prod, saveItem } from "../data/goods";
import { addNew } from "../screens/goods";
import { $, focusIn } from "../shared";
import { S } from "../state";
import { summary } from "./home";
export {
  arrive,
  choose,
  gfoot,
  gpaint,
  narrow,
  refind,
  setFind,
  showGone,
  shown,
  wide,
} from "../screens/goods";
export function init() {
  $("more").addEventListener("click", addNew);
  $("todo").addEventListener("click", (e) => {
    const n = (e.target as HTMLElement).dataset.once;
    if (!n) return;
    if (n === "undo") {
      if (S.onceBack) saveItem(S.onceBack.i, S.onceBack.was);
      S.onceBack = null;
    } else {
      const i = prod(n);
      if (i) S.onceBack = { i, was: onceReset(i) };
    }
    summary();
    focusIn("todo", "[data-once]");
  });
}
