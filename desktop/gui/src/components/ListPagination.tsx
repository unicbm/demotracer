/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import { Pagination } from "@mantine/core";
import type { TextDictionary } from "../i18n";

export const PAGE_SIZE = 50;

export function ListPagination({ words, total, page, onChange }: {
  words: TextDictionary;
  total: number;
  page: number;
  onChange: (page: number) => void;
}) {
  const pages = Math.ceil(total / PAGE_SIZE);
  if (pages < 2) return null;
  return (
    <nav className="library-pagination" aria-label={words.libraryPagination}>
      <span>{words.libraryPageRange
        .replace("{start}", String(page * PAGE_SIZE + 1))
        .replace("{end}", String(Math.min(total, (page + 1) * PAGE_SIZE)))
        .replace("{total}", String(total))}</span>
      <Pagination value={page + 1} total={pages} gap={4} onChange={(next) => onChange(next - 1)}
        getControlProps={(control) => ({ "aria-label": control === "previous" ? words.previousPage : words.nextPage })}
        getItemProps={(item) => ({
          "aria-label": words.libraryPageNumber.replace("{current}", String(item)).replace("{total}", String(pages)),
          "aria-current": item === page + 1 ? "page" : undefined,
        })}
      />
    </nav>
  );
}
