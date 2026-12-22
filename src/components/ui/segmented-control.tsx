import * as React from "react";

import { cn } from "@/lib/utils";
import { SELECTION_TONE_ACTIVE } from "./selection-tone";

// 群 wrapper（DSR-22、操作枠 3:1、Gated Amendment 2 S9 / owner L3 FAIL-1）:
// border-border-strong の 1 枠。Primary 色は使わない。
export const segmentedControlListClass =
  "inline-flex h-9 w-fit items-center justify-center rounded-md border border-border-strong bg-background p-0.5 text-muted-foreground";

// TabsHeader の <Link> は class をつなぐだけなので、枠の色・ring の色・字の太さはここに置かず、
// 選んだ側と選んでいない側に分けて置く（selection-tone.ts）。
export const segmentedControlItemClass =
  "relative inline-flex h-[calc(100%-1px)] flex-none appearance-none items-center justify-center gap-1.5 rounded-md border px-3 py-1 text-sm whitespace-nowrap transition-all focus-visible:ring-2 focus-visible:outline-none disabled:pointer-events-none disabled:opacity-50";

export const segmentedControlActiveClass = SELECTION_TONE_ACTIVE;

export const segmentedControlInactiveClass =
  "border-transparent font-medium text-foreground/60 hover:text-foreground focus-visible:border-border-strong focus-visible:ring-ring/25";

export type SegmentedControlOption<TValue extends string> = Readonly<{
  value: TValue;
  label: React.ReactNode;
  disabled?: boolean;
}>;

export interface SegmentedControlProps<TValue extends string> {
  ariaLabel: string;
  showLabel?: boolean;
  value: TValue;
  options: readonly SegmentedControlOption<TValue>[];
  onValueChange: (value: TValue) => void;
  className?: string;
  itemClassName?: string;
}

export function SegmentedControl<TValue extends string>({
  ariaLabel,
  showLabel,
  value,
  options,
  onValueChange,
  className,
  itemClassName,
}: SegmentedControlProps<TValue>) {
  const labelId = React.useId();
  const group = (
    <div
      role="group"
      aria-label={showLabel ? undefined : ariaLabel}
      aria-labelledby={showLabel ? labelId : undefined}
      className={cn(segmentedControlListClass, className)}
    >
      {options.map((option) => {
        const isActive = option.value === value;

        return (
          <button
            key={option.value}
            type="button"
            aria-pressed={isActive}
            data-state={isActive ? "active" : "inactive"}
            disabled={option.disabled}
            className={cn(
              segmentedControlItemClass,
              isActive ? segmentedControlActiveClass : segmentedControlInactiveClass,
              itemClassName,
            )}
            onClick={() => {
              if (!isActive && !option.disabled) {
                onValueChange(option.value);
              }
            }}
          >
            {option.label}
          </button>
        );
      })}
    </div>
  );

  return showLabel ? (
    <div className="grid gap-1">
      <span id={labelId} className="text-sm text-muted-foreground">
        {ariaLabel}
      </span>
      {group}
    </div>
  ) : (
    group
  );
}
