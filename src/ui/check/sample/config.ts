import { done } from "../../data/backup";
import { DEPTS, baks, deptLimit, reg } from "../../data/config";
import { SCENE } from "../../state";

DEPTS.push(
  "毛糸",
  "糸",
  "布",
  "手芸等材料",
  "ゴム",
  "ヘア雑貨",
  "バッグ",
  "エプロン",
  "雑貨",
  "その他小物",
  "宅急便",
);
deptLimit.宅急便 = null;
if (SCENE !== "empty") reg.state = "on";
baks.push(
  ...(SCENE === "empty"
    ? []
    : ["12月21日", "12月20日", "12月19日"].map((day) => ({
        day,
        at: "16時00分",
        why: "毎日の自動",
      }))),
);
if (SCENE === "restored")
  done.v = {
    at: "2026-12-20 16:00:00",
    kept: "このパソコンinventory_backup_20261221_160000.db",
    gone: [["見本の消えた商品", "2412000000012"]],
    blank: false,
  };
