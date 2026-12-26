import "./ui/next.css";
import { flushSync } from "react-dom";
import { createRoot } from "react-dom/client";
import { Frame, ROUTES } from "./ui/Frame";
import { init } from "./ui/screens/shell";

// 骨組みを描いてから、動かし始める
const root = document.getElementById("root");
if (!root) throw new Error("#root がない");
flushSync(() => {
  createRoot(root).render(<Frame />);
});
init(ROUTES);
