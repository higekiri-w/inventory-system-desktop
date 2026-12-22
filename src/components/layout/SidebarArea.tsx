import { Separator } from "@/components/ui/separator";
import type { NavArea } from "@/config/navigation";

import { SidebarLink } from "./SidebarLink";

interface SidebarAreaProps {
  area: NavArea;
}

/// UI-12 サイドバーの 1 つの組を描画する。
/// 設計: docs/function-design/52-ui-shared-layout.md §52.1 / §52.4
/// 見出し (h2、label を持つ組だけ) + SidebarLink × N + 末尾 Separator。
export function SidebarArea({ area }: SidebarAreaProps) {
  return (
    <div className="mb-3">
      {area.label !== undefined && (
        <h2 className="mb-1 px-2 py-1 text-sm font-semibold text-muted-foreground">{area.label}</h2>
      )}
      <ul className="flex flex-col gap-0.5">
        {area.items.map((item) => (
          <li key={item.id}>
            <SidebarLink item={item} />
          </li>
        ))}
      </ul>
      <Separator className="mt-3" />
    </div>
  );
}
