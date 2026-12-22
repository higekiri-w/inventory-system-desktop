// src/components/ui/segmented-control.test.tsx
//
// UI-WF-2026-05-22: app-wide two-choice controls share the same segmented
// visual primitive while exposing a non-color selected state.
// SC6（Gated Amendment 2 S9、Final Review round 1 owner L3 FAIL-1）: 操作群の
// affordance として群 wrapper に border-border-strong の 1 枠を持つこと（DSR-22
// の segmented 対象化）と、file から stone-300 直書きが 0 になっていること。

import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, it, expect, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { SegmentedControl } from "./segmented-control";
import { SELECTION_TONE_ACTIVE, SELECTION_TONE_CHIP_ON } from "./selection-tone";

const REPO_ROOT = join(__dirname, "../../..");
const SOURCE = readFileSync(join(REPO_ROOT, "src/components/ui/segmented-control.tsx"), "utf8");

describe("SegmentedControl (UI-WF-2026-05-22 shared two-choice control)", () => {
  const options = [
    { value: "daily", label: "日次" },
    { value: "monthly", label: "月次" },
  ] as const;

  it("SPEC-FILTER-LABEL-RT-1 D-RT2: showLabel は可視 span だけで群を識別する", () => {
    render(
      <SegmentedControl
        showLabel
        ariaLabel="廃番表示"
        value="daily"
        options={options}
        onValueChange={vi.fn()}
      />,
    );
    const group = screen.getByRole("group", { name: "廃番表示" });
    const label = screen.getByText("廃番表示");
    expect(label.tagName).toBe("SPAN");
    expect(label).toBeVisible();
    expect(label).toHaveClass("text-sm", "text-muted-foreground");
    expect(group).toHaveAttribute("aria-labelledby", label.id);
    expect(group).not.toHaveAttribute("aria-label");
    expect(group.parentElement).toHaveClass("grid", "gap-1");
    expect(group.previousElementSibling).toBe(label);
  });

  it("SPEC-FILTER-LABEL-RT-1 D-RT2: showLabel 省略時は従来の root と aria-label を維持する", () => {
    const { container } = render(
      <SegmentedControl
        ariaLabel="廃番表示"
        value="daily"
        options={options}
        onValueChange={vi.fn()}
      />,
    );
    const group = screen.getByRole("group", { name: "廃番表示" });
    expect(container.firstElementChild).toBe(group);
    expect(group).toHaveAttribute("aria-label", "廃番表示");
    expect(group).not.toHaveAttribute("aria-labelledby");
    expect(screen.queryByText("廃番表示")).not.toBeInTheDocument();
    expect(Array.from(group.children).map((child) => child.tagName)).toEqual(["BUTTON", "BUTTON"]);
  });

  it("exposes the selected option through aria-pressed, data-state, and shared active tone", () => {
    render(
      <SegmentedControl
        ariaLabel="売上レポート切替"
        value="daily"
        options={options}
        onValueChange={vi.fn()}
      />,
    );

    expect(screen.getByRole("group", { name: "売上レポート切替" })).toBeInTheDocument();

    const activeButton = screen.getByRole("button", { name: "日次", pressed: true });
    const inactiveButton = screen.getByRole("button", { name: "月次", pressed: false });

    expect(activeButton).toHaveAttribute("data-state", "active");
    // SidebarLink と同じ共有の見た目（DSR-21、黒の地に白い太字）
    expect(activeButton).toHaveClass(
      "border-foreground",
      "bg-foreground",
      "font-semibold",
      "text-background",
    );
    expect(inactiveButton).toHaveAttribute("data-state", "inactive");
    expect(inactiveButton).toHaveClass("text-foreground/60", "hover:text-foreground");
  });

  it("emits only direct changes to a different option", async () => {
    const user = userEvent.setup();
    const onValueChange = vi.fn();
    render(
      <SegmentedControl
        ariaLabel="売上レポート切替"
        value="daily"
        options={options}
        onValueChange={onValueChange}
      />,
    );

    await user.click(screen.getByRole("button", { name: "日次", pressed: true }));
    await user.click(screen.getByRole("button", { name: "月次", pressed: false }));

    expect(onValueChange).toHaveBeenCalledTimes(1);
    expect(onValueChange).toHaveBeenCalledWith("monthly");
  });
});

describe("SC6: SegmentedControl group wrapper has border-border-strong and the source contains no stone-300 literal", () => {
  it("group wrapper（role=group）は border-border-strong の 1 枠を持つ", () => {
    const options = [
      { value: "active", label: "表示中" },
      { value: "all", label: "すべて" },
    ] as const;
    render(
      <SegmentedControl
        ariaLabel="廃番表示"
        value="active"
        options={options}
        onValueChange={vi.fn()}
      />,
    );
    const group = screen.getByRole("group", { name: "廃番表示" });
    expect(group).toHaveClass(
      "rounded-md",
      "border",
      "border-border-strong",
      "bg-background",
      "p-0.5",
    );
  });

  it("未選択肢は button のまま border-transparent を保つ", () => {
    const options = [
      { value: "active", label: "表示中" },
      { value: "all", label: "すべて" },
    ] as const;
    render(
      <SegmentedControl
        ariaLabel="廃番表示"
        value="active"
        options={options}
        onValueChange={vi.fn()}
      />,
    );
    const inactiveButton = screen.getByRole("button", { name: "すべて", pressed: false });
    expect(inactiveButton.tagName).toBe("BUTTON");
    expect(inactiveButton).toHaveClass("border-transparent");
  });

  it("fs literal oracle: segmented-control.tsx に stone-300 の直書きが残らない", () => {
    expect(SOURCE).not.toContain("stone-300");
  });
});

describe("DSR-21: 共有の class", () => {
  // コントラスト テーマで forced-color-adjust-none が無いと、文字の後ろに背景色の板が塗られて読めなくなる。
  // forced-colors: は hover: より詳細度が低いので、触れたときの色も forced-colors:hover: で書く。
  it.each([
    ["SELECTION_TONE_ACTIVE", SELECTION_TONE_ACTIVE, ""],
    ["SELECTION_TONE_CHIP_ON", SELECTION_TONE_CHIP_ON, "data-[state=on]:"],
  ])("DSR-21: 選んだ所は触れたときも forced-colors でも同じ色（%s）", (_name, tone, prefix) => {
    expect(tone.split(" ")).toEqual(
      expect.arrayContaining(
        [
          "bg-foreground",
          "text-background",
          "font-semibold",
          "hover:bg-foreground",
          "hover:text-background",
          "forced-color-adjust-none",
          "forced-colors:bg-[Highlight]",
          "forced-colors:text-[HighlightText]",
          "forced-colors:hover:bg-[Highlight]",
          "forced-colors:hover:text-[HighlightText]",
        ].map((name) => prefix + name),
      ),
    );
  });
});
