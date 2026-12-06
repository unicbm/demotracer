/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import { countryFlags } from "virtual:demotracer-catalogs";

export function CountryFlag({ code, country, className }: {
  code: string;
  country: string;
  className?: string;
}) {
  const source = countryFlags[code.toLowerCase()] ?? countryFlags.xx;
  return <img src={source} alt={country} title={country} className={className} loading="lazy" decoding="async" />;
}
