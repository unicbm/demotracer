/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import type { Crosshair } from "csgo-sharecode";
import { crosshairStyleLabels, resolveCrosshairColor, resolveCrosshairOpacity } from "../crosshairPreviewModel";
import type { TextDictionary } from "../i18n";

function colorValue(cssColor: string) {
  return <span className="player-setting-color">
    <i aria-hidden="true" style={{ backgroundColor: cssColor }} />
    {cssColor.replace(/^rgb\((.*)\)$/, "$1")}
  </span>;
}

export function CrosshairFacts({ crosshair: c, words }: { crosshair: Crosshair; words: TextDictionary }) {
  const yesNo = (value: boolean) => value ? words.chYes : words.chNo;
  const outline = "outlineMode" in c ? c.outlineMode : Number(c.outlineEnabled);
  const fields = [
    { label: words.chStyle, value: crosshairStyleLabels(c.format, words)[c.style] },
    { label: words.chRecoil, value: yesNo(c.followRecoil) },
    { label: words.chCenterDot, value: yesNo(c.centerDotEnabled) },
    { label: words.chLength, value: c.length },
    { label: words.chThickness, value: c.thickness },
    { label: words.chGap, value: c.gap },
    { label: "RGB", value: colorValue(resolveCrosshairColor(c)) },
    { label: words.chOpacity, value: Math.round(resolveCrosshairOpacity(c) * 255) },
    { label: words.chOutline, value: [words.chOutlineNone, words.chOutlineFull, words.chOutlineHalf][outline] },
    { label: words.chTStyle, value: yesNo(c.tStyleEnabled) },
  ];
  if (c.format === "cs2-v1") {
    if (outline) fields.push(
      { label: words.chOutlineRgb, value: colorValue(`rgb(${c.outlineRed} ${c.outlineGreen} ${c.outlineBlue})`) },
      { label: words.chOutlineOpacity, value: c.outlineAlpha },
    );
    fields.push(
      { label: words.chScopeColor, value: yesNo(c.scopeDotUseCrosshairColor) },
      { label: words.chScopeScale, value: c.scopeDotScale },
    );
  } else if (c.format === "legacy-v1" && outline) {
    fields.push({ label: words.chOutlineThickness, value: c.outline });
  }
  return <dl className="player-setting-facts">
    {fields.map(({ label, value }) => <div key={label}><dt>{label}</dt><dd>{value}</dd></div>)}
  </dl>;
}
