// 検査の入口。見本を詰めてから、店の版と同じ画面を開く
import "./sample";
import { createRoot } from "react-dom/client";
import { start } from "../start";

const root = document.getElementById("root");
if (!root) throw new Error("#root がない");
start(createRoot(root));
