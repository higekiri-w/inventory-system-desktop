import { Link, useLinkProps, useRouterState } from "@tanstack/react-router";

import type { NavItem } from "@/config/navigation";
import { cn } from "@/lib/utils";
import { markMainNavScroll } from "@/lib/main-nav-scroll";
import { SELECTION_TONE_ACTIVE } from "@/components/ui/selection-tone";

interface SidebarLinkProps {
  item: NavItem;
}

// TanStack <Link> は元の class と activeProps / inactiveProps の class をつなぐだけで merge しない。
// 同じ property の class が両方にあると CSS で後に出た方が勝つので、枠の色・ring の色・字の太さは
// ここに置かず、選んだ側（SELECTION_TONE_ACTIVE）と選んでいない側（inactiveClass）に分けて置く。
const baseClass =
  "flex items-center gap-2 rounded-md border px-2 py-1.5 text-base transition-colors";

// UI_TECH_STACK.md §5.4 系統①の focus ring の太さ（52 §52.1）。focus できる link だけに付け、
// pending の tabIndex={-1} の span には付けない。
const focusRingClass = "focus-visible:ring-[3px]";

// メニューの地は触れたときの面の色と同じなので、触れたときは下線で示す。
const inactiveClass =
  "border-transparent text-foreground hover:underline focus-visible:border-ring focus-visible:ring-ring/50 [&_svg]:text-muted-foreground";

interface ActiveMatchSidebarLinkProps {
  item: NavItem & { to: string; activeMatch: NonNullable<NavItem["activeMatch"]> };
}

function ActiveMatchSidebarLink({ item }: ActiveMatchSidebarLinkProps) {
  const location = useRouterState({ select: (state) => state.location });
  const currentValue = (location.search as Record<string, unknown>)[item.activeMatch.searchKey];
  const matchesIs = item.activeMatch.is === undefined || currentValue === item.activeMatch.is;
  const matchesIsNot =
    item.activeMatch.isNot === undefined || currentValue !== item.activeMatch.isNot;
  const isActive = location.pathname === item.to && matchesIs && matchesIsNot;
  const linkProps = useLinkProps({
    to: item.to,
    ...(item.search === undefined ? {} : { search: item.search }),
  });
  const Icon = item.icon;

  return (
    // useLinkProps で SPA 遷移を維持しつつ、同一 pathname の標準 active 属性は
    // UI-12-D1 の search predicate に基づく値で上書きする。
    <a
      {...linkProps}
      href={linkProps.href}
      onClick={(event) => {
        const targetHref = event.currentTarget.getAttribute("href");
        if (targetHref !== null) markMainNavScroll(targetHref);
        linkProps.onClick?.(event);
      }}
      className={cn(baseClass, focusRingClass, isActive ? SELECTION_TONE_ACTIVE : inactiveClass)}
      aria-current={isActive ? "page" : undefined}
      data-status={isActive ? "active" : undefined}
    >
      <Icon className="size-4 stroke-[1.5]" aria-hidden="true" />
      <span>{item.label}</span>
    </a>
  );
}

/// UI-12 サイドバーの 1 リンク。status で描画分岐する。
/// 設計: docs/function-design/52-ui-shared-layout.md §52.1 / §52.6
/// - status === "active" && to !== null: <Link> + activeOptions={{ exact: true, includeSearch: false }} + activeProps で active 時 SELECTION_TONE_ACTIVE（黒の地に白い太字）
///   includeSearch:false は search params 付き URL (例: /stock?q=abc) でも path 一致のみで active 判定する (TanStack デフォルト includeSearch:true は search 完全一致を要求し active が外れる)
/// - activeMatch あり: useRouterState の pathname + search で排他的に active 判定し、useLinkProps で Link と同じ SPA 遷移を維持する
/// - status === "pending" or to === null: <span role="link" aria-disabled="true" tabIndex={-1}> + sr-only "（未実装）"
/// アイコン色は inactive だけ Tailwind 4 arbitrary variant ([&_svg]:text-...) で薄くし、active は文字の色を継ぐ。
export function SidebarLink({ item }: SidebarLinkProps) {
  const Icon = item.icon;

  if (item.status === "pending" || item.to === null) {
    return (
      <span
        role="link"
        aria-disabled="true"
        tabIndex={-1}
        className={cn(
          baseClass,
          "cursor-not-allowed border-transparent text-muted-foreground opacity-60",
        )}
      >
        <Icon className="size-4 stroke-[1.5]" aria-hidden="true" />
        <span>{item.label}</span>
        <span className="sr-only">（未実装）</span>
      </span>
    );
  }

  if (item.activeMatch !== undefined) {
    return (
      <ActiveMatchSidebarLink item={{ ...item, to: item.to, activeMatch: item.activeMatch }} />
    );
  }

  return (
    <Link
      to={item.to}
      {...(item.search === undefined ? {} : { search: item.search })}
      onClick={(event) => {
        const targetHref = event.currentTarget.getAttribute("href");
        if (targetHref !== null) markMainNavScroll(targetHref);
      }}
      activeOptions={{ exact: true, includeSearch: false }}
      className={cn(baseClass, focusRingClass)}
      activeProps={{
        className: SELECTION_TONE_ACTIVE,
      }}
      inactiveProps={{
        className: inactiveClass,
      }}
    >
      <Icon className="size-4 stroke-[1.5]" aria-hidden="true" />
      <span>{item.label}</span>
    </Link>
  );
}
