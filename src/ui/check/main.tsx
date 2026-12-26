// 検査の入口。見本を詰めてから、店の版と同じ画面を開く
import "./sample";
import { createRoot } from "react-dom/client";
import { shut, start } from "../start";

const root = document.getElementById("root");
if (!root) throw new Error("#root がない");
start(createRoot(root));
// 窓の × の代わり。tour.mjs が送る
window.addEventListener("cross", () => {
  shut(() => undefined);
});
