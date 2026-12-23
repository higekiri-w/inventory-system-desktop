import "./ui/next.css";
import { flushSync } from "react-dom";
import { createRoot } from "react-dom/client";
import { Frame } from "./ui/Frame";
import { init as base } from "./ui/legacy/base";
import { init as box } from "./ui/legacy/box";
import { init as home } from "./ui/legacy/home";
import { init as goods } from "./ui/legacy/goods";
import { init as take } from "./ui/legacy/take";
import { init as file } from "./ui/legacy/file";
import { init as config } from "./ui/legacy/config";
import { init as regist } from "./ui/legacy/regist";
import { init as vendor } from "./ui/legacy/vendor";
import { init as sales } from "./ui/legacy/sales";
import { init as reprice } from "./ui/legacy/reprice";
import { init as hist } from "./ui/legacy/hist";
import { init as bulk } from "./ui/legacy/bulk";
import { init as link } from "./ui/legacy/link";
import { init as sheet } from "./ui/legacy/sheet";
import { init as backup } from "./ui/legacy/backup";
import { init as shell } from "./ui/legacy/shell";

// 骨組みを描いてから、下絵と同じ順に動かし始める
const root = document.getElementById("root");
if (!root) throw new Error("#root がない");
flushSync(() => {
  createRoot(root).render(<Frame />);
});
for (const init of [
  base,
  box,
  home,
  goods,
  take,
  file,
  config,
  regist,
  vendor,
  sales,
  reprice,
  hist,
  bulk,
  link,
  sheet,
  backup,
  shell,
])
  init();
