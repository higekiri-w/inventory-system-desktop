// 店の版の入口
import { createRoot } from "react-dom/client";
import { start } from "./ui/start";

const root = document.getElementById("root");
if (!root) throw new Error("#root がない");
start(createRoot(root));
