"""UI-FORM-D1 と UI-01b の設計を docs だけの変更でも検査する。"""
import re
from pathlib import Path


def form_text(text):
    # 空行や和文の分かち書きは無視する。英単語・識別子・箇条書きの行境界は残す。
    return "\n".join(
        " ".join(re.findall(r"(?<!`)`[^`]+`(?!`)|[A-Za-z0-9_-]+|\S", line))
        for line in text.splitlines() if line.strip()
    )


def check_form(path, blocks, forbidden):
    text = Path(path).read_text(encoding="utf-8")
    actual = form_text(text)
    for block in blocks:
        expected = form_text(block)
        # 同じ見出しの下に別の判断が書き足されても、正しい記述で隠さない。
        if actual.count(expected.partition("\n")[0]) != 1 or f"\n{expected}\n" not in f"\n{actual}\n":
            raise SystemExit(f"{path}: UI-FORM-D1 の記述が異なるか重複しています。{block.splitlines()[0]}")

    compact = "\n".join("".join(line.split()) for line in text.splitlines())
    for old in forbidden:
        if "".join(old.split()) in compact:
            raise SystemExit(f"{path}: UI-FORM-D1 と異なる旧表現です。{old}")


# 退役前の採用表・部品例・§2.7 の肯定文・第7段階の記述は、現行の記述と併記しても拒否する。
check_form("docs/UI_TECH_STACK.md", [
    "| フォーム | feature-local controlled state + Zod | 19 + 4 | 小さな業務フォームの状態を局所化し、必要な箇所だけschema検証 | §2.7 |",
    """**主要な共通コンポーネント例**（実体正本 = `src/components/ui/`）:
`Button` `Input` `Label` `Dialog` `AlertDialog` `Select` `Checkbox` `Tabs` `Card` `Table`（TanStack Table ラップ）`Toast`（Sonner）`Badge` `Skeleton` `Separator` `ScrollArea`""",
    """**UI-FORM-D1（現行採用境界）**:

- 業務フォームは各feature内の `useState` と field error record で状態・表示を局所管理する。
- 複数fieldの相関、数値範囲、設定値などschema検証が有効な箇所では Zod 4 を併用する。schemaは利用するfeature配下に置き、CMD DTOとの概念整合を保つ。
- React Hook Form と shadcn/ui `Form` wrapper は現行repoでは採用しない。DropdownMenu / RadioGroup wrapperもproduction consumerがないため標準部品として残さない。
- 複雑な動的反復fieldや再レンダ問題が実測された場合だけ、対象画面のDesign Phaseでフォームlibrary導入を再評価する。将来候補を先にdependency/wrapperとして常設しない。""",
], [
    "| フォーム | React Hook Form + Zod |",
    "**導入コンポーネント（Phase 1 当初）**:",
    "### 2.7 Forms — React Hook Form + Zod 4",
    "- **React Hook Form**:",
    "- **shadcn/ui Form**:",
])
check_form("docs/ARCHITECTURE.md", [
    "技術スタック導入（Tailwind CSS 4 + shadcn/ui + TanStack + Zustand + feature-local controlled state + Zod）",
], [
    "技術スタック導入（Tailwind CSS 4 + shadcn/ui + TanStack + Zustand + RHF/Zod）",
])


# UI-01b-D3・PRODUCT-PATCH-D1。型とコマンドの実在は Vitest で検査する。
COMMANDS = {"createProduct", "updateProduct", "toggleDiscontinue", "listSuppliers"}
COMMAND = re.compile(r"(?<!`)`commands\.(\w+)(?:\([^`()]*\))?`(?!`)")
GENERATED = r"(?:生成済み|generated\s*済み)"


def sections(path, *headings):
    lines = Path(path).read_text(encoding="utf-8").splitlines()
    boundaries = []
    for heading in headings:
        title = re.compile(re.escape(heading) + r"(?:\s|$)")
        matches = [i for i, line in enumerate(lines) if title.match(" ".join(line.split()))]
        if len(matches) != 1 or (boundaries and matches[0] <= boundaries[-1]):
            raise SystemExit(f"{path}: UI-01b の節の境界を確認してください。{heading}")
        boundaries.append(matches[0])

    # 旧試験の禁止表現は 7.2・7.3 を含む元の範囲で検出する。
    for i in range(boundaries[0], boundaries[-1]):
        if re.search(r"generated\s*未対応|実装\s*PR.*(?:追加|binding)", lines[i]):
            raise SystemExit(f"{path}:{i + 1}: UI-01b のコマンドを未対応・追加予定としています")
    return [lines[start + 1:end] for start, end in zip(boundaries, boundaries[1:])]


def check_notes(path, lines):
    # 一覧の外に追記した補足も見る。別の文や欄で使う「未対応」は拾わない。
    for line in lines:
        for clause in re.split(r"[。|]", line):
            if COMMANDS.intersection(COMMAND.findall(clause)) and re.search(
                r"未対応|未生成|追加予定|済み\s*では(?:ない|ありません)", clause
            ):
                raise SystemExit(f"{path}: UI-01b の生成状況が矛盾しています。{clause.strip()}")


def check_list(path, lines):
    # 「生成済みの」に続くスラッシュ区切りのコード表記だけが根拠。
    missing = COMMANDS.copy()
    for line in lines:
        names = re.search(rf"{GENERATED}\s*の\s*(`commands\.\w+`(?:\s*/\s*`commands\.\w+`)*)(?!`)", line)
        if names:
            missing.difference_update(COMMAND.findall(names[1]))
    if missing:
        raise SystemExit(f"{path}: UI-01b の生成済みの記載がありません。{', '.join(sorted(missing))}")


def table_rows(lines):
    for line in lines:
        if line.lstrip().startswith("|"):
            yield [cell.strip() for cell in line.split("|")[1:]]


product = "docs/function-design/51-ui-product-form.md"
decisions, other, contract = sections(product, "## 7.1", "## 7.2", "## 7.4", "## 7.5")
check_notes(product, decisions + other + [line for line in contract if not line.lstrip().startswith("|")])
d3 = [row[2] for row in table_rows(decisions) if len(row) >= 3 and row[1] == "UI-01b-D3"]
if len(d3) != 1:
    raise SystemExit(f"{product}: 7.1 の UI-01b-D3 の決定は1行に記載してください。")
check_list(product, d3)

# 7.4 はコマンド名と生成状況の列を組で見る。用途の欄は判定に使わない。
missing = COMMANDS.copy()
for row in table_rows(contract):
    code = COMMAND.fullmatch(row[0])
    if code and code[1] in COMMANDS:
        if len(row) < 2 or not re.fullmatch(GENERATED, row[1]):
            raise SystemExit(f"{product}: 7.4 の {code[1]} が生成済みではありません。")
        missing.discard(code[1])
if missing:
    raise SystemExit(f"{product}: 7.4 に生成済みの記載がありません。{', '.join(sorted(missing))}")

screen = "docs/SCREEN_DESIGN.md"
screen_lines, = sections(screen, "### 商品登録・修正画面", "### 商品一括インポート画面")
check_notes(screen, screen_lines)
check_list(screen, screen_lines)
