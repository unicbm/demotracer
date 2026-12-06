// Copyright (c) 2026 unicbm. All rights reserved.
// Licensed under the GNU Affero General Public License v3.0 only.
// See LICENSE in the project root for license information.
import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync, existsSync, readdirSync, realpathSync, mkdirSync, copyFileSync } from 'node:fs';
import { resolve, join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const gui = fileURLToPath(new URL('..', import.meta.url));
const root = resolve(gui, '../..');
const output = resolve(gui, '.generated/notices');
const json = path => JSON.parse(readFileSync(path, 'utf8').replace(/^\uFEFF/, ''));
const version = json(join(gui, 'package.json')).version;
const parts = [
  'DemoTracer ' + version + ' — Copyright (c) 2026 unicbm. AGPL-3.0-only.',
  'Corresponding source: https://github.com/unicbm/demotracer/tree/v' + version,
  'DemoTracer third-party notices. These components and materials retain their own licenses.',
];
const licenseTexts = new Map();
function notice(name, dir, license, source, explicit) {
  const files = readdirSync(dir, { withFileTypes: true }).filter(e => e.isFile() && /^(LICENSE|LICENCE|COPYING|NOTICE)([._-]|$)/i.test(e.name)).map(e => join(dir,e.name));
  if (explicit && existsSync(resolve(dir, explicit))) files.push(resolve(dir, explicit));
  parts.push(`\n=== ${name} ===\nLicense: ${license ?? 'See license text'}\nSource: ${source ?? ''}`);
  for (const path of new Set(files)) {
    const text = readFileSync(path, 'utf8');
    if (!licenseTexts.has(text)) licenseTexts.set(text, licenseTexts.size + 1);
    parts.push(`Full text: [${licenseTexts.get(text)}]`);
  }
  if (!files.length) parts.push(`License terms: https://spdx.org/licenses/\nThe declared license above and original upstream source apply.`);
}
const seen = new Set();
function npm(dir) {
  dir = realpathSync(dir);
  if (seen.has(dir)) return;
  seen.add(dir);
  const p = json(join(dir,'package.json'));
  if (dir !== realpathSync(gui)) notice(`${p.name}@${p.version}`,dir,p.license,`https://www.npmjs.com/package/${p.name}/v/${p.version}`);
  for (const name of Object.keys({...p.dependencies,...p.optionalDependencies})) {
    let cursor=dir, found=false;
    while(true) {
      const candidate=join(cursor,'node_modules',name);
      if(existsSync(join(candidate,'package.json'))) {npm(candidate);found=true;break;}
      const parent=dirname(cursor);if(parent===cursor)break;cursor=parent;
    }
    if(!found&&!Object.hasOwn(p.optionalDependencies??{},name)) throw new Error(`Missing production dependency: ${name}`);
  }
}
npm(gui);
const metadata = JSON.parse(execFileSync('cargo',['metadata','--manifest-path',join(gui,'src-tauri/Cargo.toml'),'--locked','--format-version','1','--filter-platform','x86_64-pc-windows-msvc'],{encoding:'utf8',maxBuffer:32*1024*1024}));
for(const p of metadata.packages) {
  if(['cs2-demotracer','cs2-demotracer-gui'].includes(p.name))continue;
  notice(`${p.name}@${p.version}`,dirname(p.manifest_path),p.license,p.source?`https://crates.io/crates/${p.name}/${p.version}`:'https://github.com/unicbm/demoparser',p.license_file);
}
for(const name of ['csgo-sharecode','cs2-lib','cs2-lib-inspect','cs2-inventory-simulator','cs2-pro-steamid-lib']) {
  const dir=join(root,'third_party',name);
  notice(name,dir,null,null);
  for(const file of ['README.vendor.md','DATA_LICENSE.md'])if(existsSync(join(dir,file)))parts.push(readFileSync(join(dir,file),'utf8'));
}
parts.push(readFileSync(join(root,'third_party/demoparser/LICENSE'),'utf8'));
parts.push(readFileSync(join(gui,'src/assets/maps/README.md'),'utf8'));
parts.push(readFileSync(join(gui,'src/assets/crosshair-scenes/README.md'),'utf8'));
parts.push('Steam and Counter-Strike artwork and trademarks belong to Valve. DemoTracer is an independent product. Remote previews retain their respective upstream rights.');
parts.push('=== License texts ===');
for (const [text, id] of licenseTexts) parts.push(`[${id}]\n${text}`);
mkdirSync(output,{recursive:true});
writeFileSync(join(output,'THIRD_PARTY_NOTICES.txt'),parts.join('\n\n').replaceAll(root,'DemoTracer source'));
copyFileSync(join(gui,'src/data/cs2-pro-steamid-lib.v1.jsonl'),join(output,'professional-identity-sources.jsonl'));
copyFileSync(join(root,'LICENSE'),join(output,'DESKTOP_LICENSE.txt'));
console.log('Generated third-party notices and professional identity attribution for the installer.');
