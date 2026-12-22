// UI-06d: 一覧と選んだ 1 件を同時に見る枠（81 の UI-06d-D9、59 §59.1）

import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { WorkFrame } from "./WorkFrame";

describe("WorkFrame (UI-06d-D9)", () => {
  it("WorkFrame: h1 は 1 つ、下の文は status、左の箱は先頭へ戻す印だけを持つ", () => {
    const { container } = render(
      <WorkFrame
        title="在庫の履歴"
        filters={<p>絞り込み</p>}
        list={<p>左の一覧</p>}
        detailLabel="選んだ 1 件"
        detail={<h2>右の中身</h2>}
        status="全 3 件"
      />,
    );

    expect(screen.getAllByRole("heading", { level: 1 }).map((node) => node.textContent)).toEqual([
      "在庫の履歴",
    ]);
    expect(screen.getByRole("status")).toHaveTextContent("全 3 件");
    expect(screen.getByText("絞り込み")).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "選んだ 1 件" })).toHaveTextContent("右の中身");

    const boxes = container.querySelectorAll<HTMLElement>("[data-list-scroll-container]");
    expect(boxes).toHaveLength(1);
    expect(boxes[0]).toContainElement(screen.getByText("左の一覧"));
    expect(boxes[0]).not.toContainElement(screen.getByText("右の中身"));
    // router の位置の復元の印は付けない（付けると、選んだ行を見える所に出す処理と争う）
    expect(container.querySelector("[data-scroll-restoration-id]")).toBeNull();
  });
});
