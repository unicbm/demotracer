/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import { Menu } from "@mantine/core";
import { type ReactNode, useEffect } from "react";

export interface ContextMenuItem {
  label: string;
  icon?: ReactNode;
  disabled?: boolean;
  dividerBefore?: boolean;
  danger?: boolean;
  onSelect: () => void;
}

export interface ContextMenuState {
  x: number;
  y: number;
  items: ContextMenuItem[];
  label: string;
}

export function ContextMenu({ menu, onClose }: {
  menu: ContextMenuState;
  onClose: () => void;
}) {
  useEffect(() => {
    window.addEventListener("blur", onClose);
    window.addEventListener("resize", onClose);
    const closeOnScroll = (event: Event) => {
      if (!(event.target instanceof Element && event.target.closest(".app-context-menu"))) onClose();
    };
    window.addEventListener("scroll", closeOnScroll, true);
    return () => {
      window.removeEventListener("blur", onClose);
      window.removeEventListener("resize", onClose);
      window.removeEventListener("scroll", closeOnScroll, true);
    };
  }, [onClose]);

  return (
    <Menu
      opened
      withinPortal
      position="right-start"
      middlewares={{ flip: { crossAxis: false }, shift: { padding: 8 } }}
      offset={4}
      width="max-content"
      shadow="lg"
      radius="md"
      trapFocus
      menuItemTabIndex={0}
      onChange={(opened) => {
        if (!opened) onClose();
      }}
    >
      <Menu.Target>
        <span
          aria-hidden="true"
          style={{ position: "fixed", left: menu.x, top: menu.y, width: 1, height: 1, pointerEvents: "none" }}
        />
      </Menu.Target>
      <Menu.Dropdown className="app-context-menu" aria-label={menu.label}>
        {menu.items.map((item, index) => (
          <div key={`${item.label}-${index}`}>
            {item.dividerBefore ? <Menu.Divider /> : null}
            <Menu.Item
              leftSection={item.icon}
              className={item.danger ? "is-danger" : undefined}
              disabled={item.disabled}
              onClick={() => {
                onClose();
                item.onSelect();
              }}
            >
              {item.label}
            </Menu.Item>
          </div>
        ))}
      </Menu.Dropdown>
    </Menu>
  );
}
