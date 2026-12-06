/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import { existsSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { normalizePath, type Plugin } from "vite";
import { buildProfessionalPlayerRuntime } from "./runtime-catalogs.ts";

const MODULE_ID = "virtual:demotracer-catalogs";
const DEV_PREFIX = "/@demotracer-catalogs/";

export function runtimeCatalogs(): Plugin {
  let root = "";
  let development = false;
  let catalogs: { files: Record<string, string>; flagCodes: string[] } | undefined;
  const sourceFiles = [
    "src/data/cs2-pro-steamid-lib.v1.jsonl",
    "src/data/cs2-cosmetic-catalog.v1.json",
    "pro-steamid-catalog-source.json",
  ];
  function readCatalogs() {
    if (catalogs) return catalogs;
    const [registry, cosmetics, descriptor] = sourceFiles.map((path) => (
      readFileSync(resolve(root, path), "utf8")
    ));
    const metadata = JSON.parse(registry.split(/\r?\n/, 1)[0])._meta;
    const pinned = JSON.parse(descriptor);
    if (metadata.repository !== pinned.repository || metadata.commit !== pinned.commit
      || metadata.records !== pinned.records) {
      throw new Error("Professional identity snapshot does not match its pinned source revision");
    }
    const cosmetic = JSON.parse(cosmetics);
    if (cosmetic.schemaVersion !== 1) throw new Error("Unsupported cosmetic catalog schema");
    const professionals = buildProfessionalPlayerRuntime(registry);
    const files = {
      professionals: JSON.stringify(professionals),
      cosmetics: JSON.stringify({
        source: { cdnBaseUrl: cosmetic.source.cdnBaseUrl },
        inventorySimulator: cosmetic.inventorySimulator,
        items: cosmetic.items,
        agents: cosmetic.agents,
        stickers: cosmetic.stickers,
        charms: cosmetic.charms,
        musicKits: cosmetic.musicKits,
      }),
    };
    const codes = new Set(["xx"]);
    for (const { countryCode } of Object.values(professionals)) {
      if (countryCode && /^[a-z]{2}$/i.test(countryCode)) codes.add(countryCode.toLowerCase());
    }
    const flagCodes = [...codes].sort().filter(code =>
      code === "xx" || existsSync(resolve(root, `node_modules/flag-icons/flags/4x3/${code}.svg`)));
    catalogs = { files, flagCodes };
    return catalogs;
  }
  return {
    name: "demotracer-runtime-catalogs",
    configResolved(config) {
      root = config.root;
      development = config.command === "serve";
    },
    buildStart() {
      catalogs = undefined;
      for (const file of sourceFiles) this.addWatchFile(resolve(root, file));
    },
    resolveId(id) {
      if (id === MODULE_ID) return `\0${MODULE_ID}`;
    },
    load(id) {
      if (id !== `\0${MODULE_ID}`) return;
      const { files, flagCodes } = readCatalogs();
      const urls = Object.entries(files).map(([name, source]) => {
        const url = development
          ? JSON.stringify(`${DEV_PREFIX}${name}.json`)
          : `import.meta.ROLLUP_FILE_URL_${this.emitFile({ type: "asset", name: `${name}.json`, source })}`;
        return `export const ${name}CatalogUrl = ${url};`;
      });
      return [
        ...flagCodes.map(code => `import flag_${code} from "flag-icons/flags/4x3/${code}.svg?url&no-inline";`),
        `export const countryFlags = {${flagCodes.map(code => `${code}:flag_${code}`).join(",")}};`,
        ...urls,
      ].join("\n");
    },
    configureServer(server) {
      server.middlewares.use((request, response, next) => {
        const name = request.url?.split("?", 1)[0]?.slice(DEV_PREFIX.length).replace(/\.json$/, "");
        if (!request.url?.startsWith(DEV_PREFIX) || !name || !Object.hasOwn(readCatalogs().files, name)) return next();
        response.setHeader("Content-Type", "application/json; charset=utf-8");
        response.setHeader("Cache-Control", "no-cache");
        response.end(readCatalogs().files[name]);
      });
    },
    handleHotUpdate(context) {
      if (!sourceFiles.some((file) => normalizePath(resolve(root, file)) === normalizePath(context.file))) return;
      catalogs = undefined;
      const module = context.server.moduleGraph.getModuleById(`\0${MODULE_ID}`);
      if (module) context.server.moduleGraph.invalidateModule(module);
      context.server.ws.send({ type: "full-reload" });
    },
  };
}
