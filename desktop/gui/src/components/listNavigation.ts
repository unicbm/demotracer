/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import type { KeyboardEvent } from "react";

export function navigateCheckboxes(event: KeyboardEvent<HTMLElement>) {
  moveFocus(event, 'input[type="checkbox"]:enabled');
}

export function navigateChoices(event: KeyboardEvent<HTMLElement>) {
  moveFocus(event, "button:enabled")?.click();
}

function moveFocus(event: KeyboardEvent<HTMLElement>, selector: string) {
  if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey || event.nativeEvent.isComposing) return;
  const target = event.target;
  if (!(target instanceof HTMLElement) || !target.matches(selector)) return;
  const items = Array.from(event.currentTarget.querySelectorAll<HTMLElement>(selector));
  const index = items.indexOf(target);
  if (index < 0) return;
  let next: number;
  switch (event.key) {
    case "ArrowUp": case "ArrowLeft": next = index - 1; break;
    case "ArrowDown": case "ArrowRight": next = index + 1; break;
    case "Home": next = 0; break;
    case "End": next = items.length - 1; break;
    default: return;
  }
  event.preventDefault();
  if (index === next) return;
  items[next]?.focus();
  return items[next];
}
