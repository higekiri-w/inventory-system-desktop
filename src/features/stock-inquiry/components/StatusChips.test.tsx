// src/features/stock-inquiry/components/StatusChips.test.tsx
//
// REQ-302: 在庫状態フィルタは常に 1 つ選択を維持する。
// 見え方は L3 で見る。ここでは Radix の state と挙動、選んだ所の共有の class（DSR-21）が渡ることを検証する。

import { describe, it, expect, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { SELECTION_TONE_CHIP_ON } from "@/components/ui/selection-tone";
import { StatusChips } from "./StatusChips";

describe("StatusChips (REQ-302 状態フィルタ)", () => {
  it("REQ-302: selected chip exposes data-state=on", () => {
    render(<StatusChips value="stockout" onChange={vi.fn()} />);

    expect(screen.getByLabelText("在庫切れ")).toHaveAttribute("data-state", "on");
    expect(screen.getByLabelText("在庫少")).toHaveAttribute("data-state", "off");
  });

  it("REQ-302: clicking another chip emits the next filter value", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    render(<StatusChips value="all" onChange={onChange} />);

    await user.click(screen.getByLabelText("在庫少"));

    expect(onChange).toHaveBeenCalledWith("low_stock");
  });

  it("REQ-302: deselect empty value is ignored", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    render(<StatusChips value="stockout" onChange={onChange} />);

    await user.click(screen.getByLabelText("在庫切れ"));

    expect(onChange).not.toHaveBeenCalled();
  });

  // SPEC-COLOR-EMPHASIS-RT-1 / D-CE17: 押された chip は selection-tone の枠が focus でも変わらないため、
  // 目印は不透明な ring（合成後の比は AC-L3-15）。
  it("D-CE17 / DSR-21: the pressed chip uses the shared tone and the opaque ring", () => {
    render(<StatusChips value="stockout" onChange={vi.fn()} />);
    const pressed = screen.getByLabelText("在庫切れ");
    expect(pressed).toHaveAttribute("data-state", "on");
    expect(pressed).toHaveClass("focus-visible:ring-ring");
    expect(pressed).toHaveClass(...SELECTION_TONE_CHIP_ON.split(" "));
    expect(pressed).not.toHaveClass("focus-visible:ring-ring/50");
  });

  it("renders every stock filter descriptor in owner order", () => {
    render(<StatusChips value="all" onChange={vi.fn()} />);

    expect(screen.getAllByRole("radio").map((chip) => chip.getAttribute("aria-label"))).toEqual([
      "すべて",
      "在庫切れ",
      "在庫少",
    ]);
  });
});
