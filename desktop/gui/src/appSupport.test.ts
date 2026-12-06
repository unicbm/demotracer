/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { detailedAnalysisErrorMessage, parseCommandError } from "./errorPresentation.ts";

describe("user-facing command errors", () => {
  it("preserves typed telemetry categories through object and JSON command rejections", () => {
    const error = {
      code: "conversion_failed", message: "private I/O detail", path: "C:/private/demo.dem",
      telemetryErrorCode: "output_failed",
    };
    assert.deepEqual(parseCommandError(error), error);
    assert.deepEqual(parseCommandError(JSON.stringify(error)), error);
    assert.equal(parseCommandError("unstructured failure").telemetryErrorCode, undefined);
    assert.equal(parseCommandError({ ...error, telemetryErrorCode: 123 }).telemetryErrorCode, undefined);
  });

  it("keeps the parser diagnostic when demo analysis fails", () => {
    const message = detailedAnalysisErrorMessage(
      "无法分析此 Demo。请重试或选择其他文件。",
      "packet entity delta references a missing baseline",
      "zh",
    );

    assert.match(message, /无法分析此 Demo/);
    assert.match(message, /packet entity delta references a missing baseline/);
  });
});
