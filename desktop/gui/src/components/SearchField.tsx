/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import { useRef } from "react";
import { CloseIcon, SearchIcon } from "../icons";

export function SearchField({ value, placeholder, clearLabel, onChange }: {
  value: string;
  placeholder: string;
  clearLabel: string;
  onChange: (value: string) => void;
}) {
  const input = useRef<HTMLInputElement>(null);
  return (
    <div className="workspace-search" onClick={() => input.current?.focus()}>
      <SearchIcon size={18} />
      <input ref={input} type="search" value={value} onChange={(event) => onChange(event.target.value)}
        onKeyDown={(event) => {
          if (event.key !== "Escape" || event.nativeEvent.isComposing || !value) return;
          event.preventDefault();
          event.stopPropagation();
          onChange("");
        }}
        aria-keyshortcuts="Control+f" aria-label={placeholder} placeholder={placeholder} />
      {value ? (
        <button type="button" aria-label={clearLabel} title={`${clearLabel} (Esc)`} onClick={() => onChange("")}><CloseIcon size={16} /></button>
      ) : <kbd aria-hidden="true">Ctrl+F</kbd>}
    </div>
  );
}
