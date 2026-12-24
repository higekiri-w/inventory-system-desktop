# 移した画面を JSX に書き替え、下絵のままの code を無くす

## Workflow State

- Risk: R3
- Plan Commit: 4ee2150deaf40fecb15ad9602e862b1396f1b319
- Amendments: 510f4054c29ce302fa9ba269e7d0562050119d78

## Risk

Risk: R3

全部の画面の code を書き替え、比べる検査も直すので、R3 にする。Rust・DB・command・依存・見た目の CSS は変えない。

## Goal

画面の入れ替え（D-200）の B に当たる。A で機械的に移した `src/ui/legacy/` を JSX に書き替えて無くし、後の PR が画面を 1 つずつ本物のデータにつなげる形にする。

Goal Invariant:

### 最小完了条件

全部の画面が、A と同じ見た目・言葉・操作の順で動く。`src/ui/legacy/` が無く、HTML を文字で組み立てて入れる所も無い。

### 失敗定義

- A の packet の失敗定義に当たる違いが出る。許す違いは「下絵と違ってよい所」の 1 つだけ。
- 違いを通すために、下絵か検査を変える。
- 書き替えの途中の写しや、使わない関数が残る。

### 非目的

- 見た目・言葉・使い勝手の直し。「null円」のような見苦しい表示も、下絵のまま残す。
- 本物のデータにつなぐこと。A の packet のつなぐ段の決まりは、そのまま続く。

## Scope

`src/ui/` と `src/main.tsx`、`eslint.config.js`（全角の空白を文に使えるようにする 1 行と、`legacy/` を外していた 1 行）だけを変える。`src/ui/check/mock/`・`view.mjs`・`build.mjs`・`next.css` は変えない。

A の packet にある「B の決まり」の 1〜4 は、試しの結果に合わせて次の 3 つの段に置き換える。

### 1. 土台（1 人、3 commit。ほかの担当より先）

1. **検査の道具。** 書き替える前の画面で、全部の検査の違いが 0 になるのを見てから、次へ進む。
   - `steps.mjs` に、どの検査も通っていなかった操作を足す: 右の面で打って Enter、選び直し、取り消し、部門とメーカーを足す、保存に失敗した後の保存、消した仕入れを戻す、道筋で戻る、開いている途中の終わり。
   - `record.mjs` は、style の `0px` と `0` を同じに見て、値の間の空白は残す。読み直しの記録に、次に開く場面の名も入れる。
   - `walk.mjs` に、左の目次に無い 4 つの画面（`link`・`file`・`regist`・`sheet`）から始まる種 24〜27 を足す。
   - `compare.ts` を足し、`port.test.ts` もこれで比べる。
   - 足した操作と種 27 が見つけた違いを直す。`box.tsx` の 3 か所（一覧の行、行の名、右の面の売価）が、作り直す前に変わる。
2. **型と共通の部品。** `legacy/base.ts` の、文字列の HTML を作らない関数を、`shared.ts`・`data/goods.ts`・`data/sales.ts`・`data/config.ts` へ型を付けて移す。`base.ts` は読み直すだけにする。`legacy/` の関数のうち、ほかの組が呼ぶものに、引数と返す値の型を付ける。`parts.tsx` に、書き方の型が使う部品（`Pane`・`List`・`Field`・`Opt`・`useMark`・`H2`・`dataOf`）を足す。
3. **試しで書いた 4 画面。** `reprice`（窓を含む）・`hist`・`link`・`vendor` を入れる。

### 2. 組ごとの書き替え（7 人が同時）

土台の最後の commit から、組ごとに branch を切る。担当が変えるのは、自分の画面の `screens/<画面>.tsx` と `legacy/<画面>.ts` だけ。画面の中身は全部 `screens/<画面>.tsx` に置く。

| 組 | 画面 | 大きさ（byte） | `state.ts` の欄 | 短い検査 | 乱数の種 |
|---|---|---|---|---|---|
| 商品 | `goods` | 34,204 | 「商品」 | 3b 4b 5 8 9 10 11 12 13 14 15 16 17 18 20 21 22 steps | 3 14 15 2 |
| 棚卸しと紙 | `take`・`sheet` | 27,967 | 「棚卸しと紙」 | 5 7 8 19 20 21 steps | 6 18 10 27 |
| まとめて・CSV | `bulk`・`file` | 27,227 | `kfrom`・`started`・`iresult` | 3b 9 17 22 steps | 13 1 0 25 |
| 登録とホーム | `regist`・`home` | 30,956 | `redit` から `keepForm` まで | 3b 5 9 12 14 19 20 21 22 steps | 26 2 7 0 12 |
| 売上 | `sales` | 35,131 | 無し（自分の file の中） | 11 13 19 20 22 steps | 5 17 15 20 |
| 設定とバックアップ | `config`・`backup` | 28,102 | 「設定とバックアップ」 | 13 16 22 steps | 11 22 23 9 21 |
| 枠 | 左の目次・道筋・保存の帯・`boot`、`base`・`box`・`port`・`shell` | 23,421 | 「保存の失敗」、`dv`・`cur`・`result`・`bgone`・`onceBack` | 全部 | 12 0 6 24 |

大きさは、`9ebad6fb` に土台を入れた後の `legacy/` と `screens/`（枠は `Frame.tsx` も）の `wc -c` の和。売上は 1 つの画面が 1 つの状態を共有するので、2 人に分けない。枠の担当は最後に集めもするので、軽くした。

ぶつからないための決まりは 4 つ。

1. **ほかの組が呼ぶ関数は、名・引数・返す値を変えない。** 使わない引数も残す。`legacy/<画面>.ts` には、その関数を `screens/<画面>.tsx` から読み直す行と、ほかの組がまだ使う文字列の版だけを残す。一覧は土台が付けた型。足りないと、画面をまとめる build か typecheck が止まる。
2. **ほかの組の HTML を作る関数を使わない。** 数や行だけを読み、自分の画面の JSX を書く。たとえばホームは、`xopen()` の文字列でなく `xrows` と `xsum()` を読む。ほかの組の欄に値を入れるときは、`prefill()`・`setFind()`・`showGone()` を呼ぶ。
3. **自分の組に無い欄の操作を受ける所**（`more`・`todo`・`wpaper`・`bnew`・`bnewbox`・`hq`）は、`legacy/<画面>.ts` の `init()` に `addEventListener` のまま残す。欄の持ち主の担当は、そのことを `onClick` で書かない。
4. **共有の file を直さない**（`parts.tsx`・`shared.ts`・`state.ts`・`data/`・`check/`）。足りない物は自分の file に置き、頭に「集めるときに移す」と書く。`Frame.tsx`・`main.tsx` は、枠の担当だけが直す。

### 3. 集める（枠の担当、1 人）

- 先に、`record.mjs` へ 1 か所だけ足す（1 つの commit）。検査に使う happy-dom の `insertAdjacentHTML` は、足す先を見ずに読むので、下絵が `tbody` の終わりに足す行から `tr` と `td` が消える。本物の browser と同じく残るように、`tbody` の `beforeend` のときだけ、`tbody` を作って読んでから移す。
- 枠のほかの 6 組は、変える file が重ならないので、できた順に入れる。最後に枠を入れる。1 組入れるたびに、その組の行の検査を流す。
- そのあと、`../legacy/<画面>` を読む所を `./<画面>` に替え、決まり 3 の操作を欄の持ち主へ移し、`legacy/` を消す。`cross.ts` は、名指しの一覧に残った名を `screens/` の path に替え、`TEAM` を上の組の表に合わせる。土台で入れた 4 画面は、表のどの組とも別の 1 つの組にする。「集めるときに移す」の印も 0 件にする。
- `names.mjs` と、それを流す `names.test.ts` を足す（「下絵と違ってよい所」）。下絵のままの画面では落ちるので、ここで入れる。最後に全部の検査を流す。

### 書き方の型

手本は、土台に入れた `reprice`（窓、1 字ごとの入力、`scrollIntoView`）、`vendor`（欄の下のエラー）、`hist`・`link`（一覧と右の面）。

| こと | 書き方 |
|---|---|
| 描き直し | 下絵が `innerHTML` を入れる所は `view().redraw()`、一部だけ書き換える所は `patch()`。描いた後の `focus()` は、下絵と同じ順でそのまま呼ぶ |
| まだ描いていない間 | 下絵は、その画面を開くまで空。`useKey()` が 0 の間は、骨組みの HTML と同じ物だけを出す |
| 状態 | `S` か、file の中の変数。`useState` は、作ったときの値を覚える所だけに使う。探す欄の言葉は、描く関数の中で 1 回読んで変数に置き、部品の中からは読まない |
| 打つ欄 | 中身は欄が持つ。下絵に `value` がある欄だけ `Field` を使い、ほかはふつうの `input` にする。無い欄に付けると、下絵に無い属性が増える。描き直しで `defaultValue` を変えると、React が属性まで書き替え、下絵とずれる |
| `patch()` で描く部品 | 下絵が書き換えない所は、作ったときの値を持つ |
| 印の class | 付けたり外したりする所は `useMark`。外した後に空の class が残るところまで同じにする |
| 選択肢 | 下絵が `selected` を書いている所は `Opt`。それ以外はふつうの `option` |
| 操作 | `Pane`・`List` でまとめて受け、`dataOf(e)` で押した物を見る。変換中の Enter は `e.nativeEvent.isComposing` で外す |
| 窓・scroll・選択 | `dlgopen`・`scrollIntoView`・`scrollTop`・`select()` を、描いた後にそのまま呼ぶ |
| 空のことがある数 | 文字に入れて書く（`` `${i.price}円` ``）。`{i.price}円` では、売価が空のときに下絵と文字が変わる |

### 組ごとの速い確かめ

```bash
CARGO=node ~/.cargo/bin/cargo-slot src/ui/check/compare.ts check16 check18 steps 4 19
```

名は短い検査、数は乱数の種。1 本ずつ流し、初めに違った操作と、その違う行を出す。書いている間は短い検査と種 1 つ、渡す前に自分の行の全部、typecheck、lint を流す。`npm test` の全部は、土台・集めた後だけで流す。

### 下絵と違ってよい所

下絵は、取引先や商品の名を HTML として読む。そのため、名に `"`・`<`・`&` があると、字が欠けたり、行を選べなくなったりする。書き替えた後は、打ったとおりに出て選べる。違ってよいのは、名前を HTML として読んだために起きていた字の欠けと、選べないことだけ。`check/names.mjs` が、下絵と比べずにアプリだけを流して確かめる。下絵が自分で字を抜いている 2 か所（仕入れの「店にない商品です」の下の言葉と、商品の絞り込みの印）は、そのまま抜く。

## Acceptance Criteria

- AC1: `npm test` が exit 0。検査 19 本、`steps.mjs`、乱数 28 通りの操作のたびに、下絵との違いが 0。`git diff --exit-code origin/main -- src/ui/check/mock src/ui/check/view.mjs src/ui/check/build.mjs src/ui/next.css src-tauri package.json package-lock.json` と、`git diff --exit-code <土台の 1 つ目の commit> -- src/ui/check/steps.mjs src/ui/check/walk.mjs src/ui/check/compare.ts src/ui/check/port.test.ts` と、`git diff --exit-code <record.mjs に足した commit> -- src/ui/check/record.mjs` が exit 0。土台の 1 つ目の commit からその commit までの `src/ui/check/record.mjs` の差分は、Scope 3 に書いた 1 か所の追加だけ。
- AC2: `src/ui/legacy/` が無い。`rg -n 'legacy|集めるときに' src eslint.config.js` と、`rg -n 'innerHTML|outerHTML|insertAdjacentHTML|dangerouslySetInnerHTML|@ts-nocheck' src/ui -g '!src/ui/check/**'` が、どちらも何も出さない。
- AC3: `names.mjs` が、問屋・メーカー・商品・部門・大きさ・備考に、`"` と `<` の入った名と、`&amp;` だけの名を入れて、左の目次の全部の画面、「まとめて登録」、紙の 2 種を開く。打ったとおりの字が出て、選んだ物と、結ばれた物・登録した値が同じで、余分な要素が 0。
- AC4: 集めた後の code に、A の packet の AC3 の 16 種と、次の 5 種を 1 つずつ入れると、`npm test` が落ちる: `Field` の始めの値を描き直しで変える、`useMark` の空の class を消す、まだ開いていない画面を先に描く、`patch()` で行の名まで描き直す、`names.mjs` の通る 1 か所を `innerHTML` に戻す。
- AC5: `npm run typecheck`・`npm run lint`・`npm run format:check`・`npm run build`・`bash scripts/doc-consistency-check.sh` が exit 0。A の packet の AC6・AC7・AC8 の test が、通ったまま残る。
- AC6: `view.mjs` の page を headless の Chrome か Edge で流し、3 つの大きさのどれも、比べた数が 0 でなく、違いが 0。
- AC7: `## L3` が PASS。

## Design Readiness

- 引用する設計正本: D-200、D-196、D-198、`docs/UI_TECH_STACK.md` の「画面の技術」。
- 必要な設計成果物: existing sufficient。画面の正本は、この PR が終わるまで下絵と検査（D-200 の 4）。書き方の型は `parts.tsx` の部品の comment に残るので、設計書を足さない。
- 前提・制約: main から切った branch にこの packet だけを置き、審査の確認を受ける。A（PR #434）が main に入ったら `origin/main` を merge して固定し、そのあと push する。確認の後に A の中身が変わったら、確認をやり直す。
- 絶対保証の抜け道: 検査は、流した操作の間だけ同じと言える。下絵の script で一度も動かないのは 574 字、43 か所。
- 延期した gap: 見苦しい表示の直しは、画面を育てる段で行う。
- 判定: ready。

### 試しの結果

隔離した copy（`0832294f`）で、土台の 3 つを書いた。

- 書き替える前の画面で、直した検査の全部（59 件）が通った。足した操作は `box.tsx` の違いを 2 つ見つけ、直した。
- 4 画面を入れた後も、全部（`names.mjs` を含む 60 件）と typecheck・lint が通った。`names.mjs` は取引先の画面だけを見た。
- 誤りを 1 つずつ入れた。審査が壊した 15 か所は足した操作だけで、AC4 の初めの 4 種は速い確かめで、どれも落ちた。

### 検査の道具を直す理由

売上の一覧の「ほかの日に…件あります。」の行は、書き替えた後の画面では `tr` と `td` の中に出る。下絵の側では、上の happy-dom の誤りで `tr` と `td` が消え、文字とボタンだけになる。書き替える前の画面も同じ `insertAdjacentHTML` で足していたので、両方が同じように壊れて一致していた。

アプリを検査に合わせると、本物の browser で表の崩れた画面になる。下絵は変えられないので、道具の側を直す。乱数の検査は、残るようになった `td` も押すので、同じ種でも前と違う所を押すことがある。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| D-200 | decision-log D-200 の 1・3・4 | 全部の画面を JSX に書き替える。library は足さない | T1・T2 | L3-1、AC6 |
| D-200 | 同 5（見本の版の印と止め） | 変えない | A が置いた test（command を呼ばない、配布の build が止まる） | L3-1 |
| D-196 | decision-log D-196 | 下絵のまま動く | T1・T2 | AC6 |
| D-198 | decision-log D-198 | `next.css` と窓の設定を変えない | A が置いた CSS の test | AC6 |
| D-030 | npm の供給網 | 依存を変えない | AC1 の差分 | 非対象 |

除外: REQ の対応表は変えない。見本で動く画面は要求を満たしていないので、test に REQ の番号を付けない。

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| D-200・D-196 | 書き替えで動きを落とす | integration | T1 `port.test.ts`「検査 19 本を直さずに流し、操作のたびに同じ」と「19 本と乱数が通らない操作のたびに同じ」 | `showModal` を `show` にする、比べる表の太字の条件を変える |
| D-200・D-196 | 検査の通らない操作でずれる | integration（乱数） | T2 同「乱数の操作のたびに同じ」（種 0〜27） | 変換中の Enter を通す、`patch()` で行の名まで描き直す |
| D-200 | 名の字で画面が壊れる | integration | T3 `names.test.ts`「名前の字は、下絵と違って打ったとおりに出る」 | 名を `innerHTML` で入れる |
| D-200 | 2 つの組が同じ欄を書く | unit | T4 `port.test.ts`「別の組の欄へ値を入れる・中身を作り直す所が無い」 | 枠から `hq` に値を入れる |
| D-200・D-196 | 同じ名の商品の 2 行目を押すと 1 行目が動く。取り消していないのに「取り消しました。」と出る。登録の誤りの焦点の順が変わる | integration | T5 `twins.test.ts`「ほかの検査が通らない操作のたびに同じ」 | 押した行でなく名で欄を引く、`vback` を戻す物が無くても通す、焦点を 1 回だけ移す |

状態の移り変わりは、A の packet の Test Plan と同じ範囲を T1・T2 が通す（使い始めの日、開いている途中、開けないとき、保存の失敗ともう一度、入れた後の再訪、復元の後）。AC4 は書き替えた code で流し直す。

## L3

- L3-1 アプリの窓 / 開発用の Windows の、合成のデータだけの環境で `npm run tauri dev` を動かす。左の「仕入れ」を押し、途中の仕入れを 1 件開く。「届いた商品のバーコードを読む、名前を打つ」の欄に日本語で「かぎ針」と打ち、変換を Enter で確定する。左の「仕入れ」で一覧へ戻り、「＋ 新しい仕入れ」を押す。窓の後ろの左の目次を押してから、Esc を押し、続けて Enter を押す / 上の端に「作りかけの版です。データは見本で、保存されません」と出ている。変換の Enter では商品が増えない。窓が出ている間は、後ろを押しても画面が移らない。Esc で窓が閉じ、続く Enter で同じ窓がもう一度出る。
