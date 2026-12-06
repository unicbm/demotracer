/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import type { CommandErrorDto, Language } from "./types";

export function detailedAnalysisErrorMessage(
  summary: string,
  diagnostic: string,
  language: Language,
): string {
  const detail = diagnostic.trim();
  return detail
    ? `${summary}${language === "zh" ? " 原因：" : " Reason: "}${detail}`
    : summary;
}

export function parseCommandError(error: unknown): CommandErrorDto {
  if (error && typeof error === "object" && "code" in error && "message" in error) {
    const value = error as { code: unknown; message: unknown; path?: unknown; telemetryErrorCode?: unknown };
    return {
      code: String(value.code),
      message: String(value.message),
      telemetryErrorCode: typeof value.telemetryErrorCode === "string" ? value.telemetryErrorCode : undefined,
      path: typeof value.path === "string" ? value.path : undefined,
    };
  }
  if (typeof error === "string") {
    try {
      return parseCommandError(JSON.parse(error));
    } catch {
      return { code: "unknown", message: error };
    }
  }
  if (error && typeof error === "object" && "message" in error) {
    return { code: "unknown", message: String(error.message) };
  }
  return { code: "unknown", message: String(error) };
}
