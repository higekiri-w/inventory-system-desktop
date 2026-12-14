"""UI-FORM-D1 と UI-01b の設計を docs だけの変更でも検査する。"""
import re
from pathlib import Path


def form_text(text):
    # 空行や和文の分かち書きは無視する。英単語・識別子・箇条書きの行境界は残す。
    return "\n".join(
        " ".join(re.findall(r"`[^`]+`|[A-Za-z0-9_-]+|\S", line))
        for line in text.splitlines() if line.strip()
    )


def check_form(path, blocks, forbidden):
    text = Path(path).read_text(encoding="utf-8")
    actual = form_text(text)
    for block in blocks:
        expected = form_text(block)
        if actual.count(expected) != 1 or f"\n{expected}\n" not in f"\n{actual}\n":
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


def check_commands(path, headings):
    lines = Path(path).read_text(encoding="utf-8").splitlines()
    boundaries = []
    for heading in headings:
        title = re.compile(re.escape(heading) + r"(?:\s|$)")
        matches = [i for i, line in enumerate(lines) if title.match(" ".join(line.split()))]
        if len(matches) != 1 or (boundaries and matches[0] <= boundaries[-1]):
            raise SystemExit(f"{path}: UI-01b の節の境界を確認してください。{heading}")
        boundaries.append(matches[0])

    for start, end in zip(boundaries, boundaries[1:]):
        missing = {"createProduct", "updateProduct", "toggleDiscontinue", "listSuppliers"}
        for i in range(start, end):
            line = lines[i]
            commands = re.findall(r"(?<![a-zA-Z0-9_$.])commands\.([a-zA-Z0-9_$]+)", line)
            if re.search(r"generated\s*未対応|実装\s*PR.*(?:追加|binding)", line) or (
                commands and re.search(r"未対応|未生成|済み\s*ではない", line)
            ):
                raise SystemExit(f"{path}:{i + 1}: UI-01b のコマンドを未対応・追加予定としています")
            if re.search(r"生成済み|generated\s*済み", line):
                missing.difference_update(commands)
        if missing:
            raise SystemExit(f"{path}: {lines[start]} に生成済みの記載がありません。{', '.join(sorted(missing))}")


# UI-01b-D3・PRODUCT-PATCH-D1。型とコマンドの実在は Vitest で検査する。
check_commands("docs/function-design/51-ui-product-form.md", ["## 7.1", "## 7.4", "## 7.5"])
check_commands("docs/SCREEN_DESIGN.md", ["### 商品登録・修正画面", "### 商品一括インポート画面"])
