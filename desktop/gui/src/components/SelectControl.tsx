/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import { Select, type SelectProps } from "@mantine/core";
import { ChevronIcon } from "../icons";

export interface SelectControlOption {
  value: string;
  label: string;
  disabled?: boolean;
}

export function SelectControl({
  value,
  options,
  label,
  leftSection,
  renderOption,
  highlighted,
  disabled = false,
  onChange,
}: {
  value: string;
  options: readonly SelectControlOption[];
  label: string;
  leftSection?: SelectProps["leftSection"];
  renderOption?: SelectProps["renderOption"];
  highlighted?: boolean;
  disabled?: boolean;
  onChange: (value: string) => void;
}) {
  return (
    <Select
      className={highlighted ? "app-select is-filtered" : "app-select"}
      classNames={{ dropdown: "app-select-menu", option: "app-select-option" }}
      leftSection={leftSection}
      rightSection={<ChevronIcon size={16} />}
      rightSectionPointerEvents="none"
      renderOption={renderOption}
      value={value}
      data={options.map((option) => ({ ...option }))}
      aria-label={label}
      disabled={disabled || options.length === 0}
      allowDeselect={false}
      checkIconPosition="right"
      maxDropdownHeight="min(50vh, 360px)"
      comboboxProps={{ withinPortal: true, position: "bottom-start", offset: 6 }}
      onChange={(nextValue) => {
        if (nextValue !== null && nextValue !== value) onChange(nextValue);
      }}
    />
  );
}
