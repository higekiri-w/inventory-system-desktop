// 見本のデータ。検査だけが使う。並びは、前の物を使う順
import { live, SCENE } from "../../state";
import "./goods";
import "./regist";
import "./config";
import "./box";
import "./take";
import "./sales";
import "./bulk";
import "./hist";

// store は、店の版のままの画面を、見本の裏側（back.ts）で開く場面
if (SCENE !== "store") live.add("all");
