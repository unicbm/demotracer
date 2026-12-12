// Copyright (c) 2026 unicbm. All rights reserved.
// Licensed under the GNU Affero General Public License v3.0 only. See LICENSE in the project root.
import { createServer } from 'node:http';
import { readFile, mkdir, writeFile } from 'node:fs/promises';
import { resolve, dirname, extname, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createHash } from 'node:crypto';
import { chromium } from 'playwright-core';
import { installVisualFixture } from './visual-fixture.mjs';

const gui = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const dist = resolve(process.env.DTR_VISUAL_DIST || resolve(gui, 'dist'));
const output = resolve(process.env.DTR_VISUAL_OUTPUT || resolve(gui, '../../.build/visual-acceptance'));
const version = JSON.parse(await readFile(resolve(dist, '../package.json'), 'utf8')).version;
const releaseNotes = JSON.parse(await readFile(resolve(dist, '../../../tooling/release', `release-notes.v${version}.json`), 'utf8'));
const notes = releaseNotes.zh;
const playbackNotes = releaseNotes.playback?.zh ?? notes;
const index = await readFile(resolve(dist, 'index.html'));
const sdkMocks = (await readFile(resolve(gui, 'node_modules/@tauri-apps/api/mocks.js'), 'utf8')).replace(/export\s*\{[^}]+\};?/g, '');
const types = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.json': 'application/json', '.svg': 'image/svg+xml', '.png': 'image/png', '.woff2': 'font/woff2' };
await mkdir(output, { recursive: true });
const server = createServer(async (req, res) => {
  try {
    const name = decodeURIComponent(new URL(req.url, 'http://localhost').pathname);
    const file = resolve(dist, `.${name === '/' ? '/index.html' : name}`);
    if (!file.startsWith(dist + sep)) { res.writeHead(403).end(); return; }
    res.setHeader('Content-Type', types[extname(file)] || 'application/octet-stream');
    res.end(await readFile(file));
  } catch { res.writeHead(404).end(); }
});
await new Promise(done => server.listen(0, '127.0.0.1', done));
const origin = `http://127.0.0.1:${server.address().port}`;
let browser;
const captures = [];
const scenarios = [
  ['library', '回放库', async p => p.locator('.library-list').waitFor()],
  ['import', '导入 Demo', async p => { await p.locator('.app-sidebar').getByRole('button', { name: '导入 Demo', exact: true }).click(); await p.locator('.batch-workspace').waitFor(); }],
  ['archive', '回放与选手', async p => p.locator('.archive-workspace').waitFor()],
  ['settings', '通用设置', async p => { await p.locator('.app-sidebar').getByRole('button', { name: '设置', exact: true }).click(); await p.locator('.settings-appearance-pane').waitFor(); }],
  ['appearance', '主题设置', async p => { await p.locator('.app-sidebar').getByRole('button', { name: '设置', exact: true }).click(); await p.getByRole('button', { name: /^主题设置/ }).click(); await p.getByRole('dialog').waitFor(); }],
  ['tools', '准星工具', async p => { await p.locator('.app-sidebar').getByRole('button', { name: '工具', exact: true }).click(); await p.locator('.tools-workspace').waitFor(); }],
  ['logs', '活动日志', async p => p.locator('.app-sidebar').getByRole('button', { name: '日志', exact: true }).click()],
  ['update', '升级提示', async p => {
    await p.locator('.sidebar-update-action').click();
    await p.getByRole('dialog').waitFor();
    const shownNotes = await p.locator('.update-dialog-component-notes').allTextContents();
    const expected = notes === playbackNotes ? [notes] : [notes, playbackNotes];
    if (JSON.stringify(shownNotes) !== JSON.stringify(expected)) throw new Error('Release notes must match the manifest without duplication.');
  }],
];
try {
  browser = await chromium.launch({ channel: 'msedge', headless: true });
  for (const [scenario, title, navigate] of scenarios) {
    const context = await browser.newContext({ viewport: { width: 1240, height: 800 }, deviceScaleFactor: 1, locale: 'zh-CN', colorScheme: 'dark', reducedMotion: 'reduce' });
    await context.route('**/*', route => route.request().url().startsWith(origin + '/') ? route.continue() : route.abort());
    await context.addInitScript({ content: `${sdkMocks}\n(${installVisualFixture.toString()})(${JSON.stringify({ scenario, version, notes, playbackNotes })});` });
    const page = await context.newPage();
    const errors = [];
    page.on('pageerror', e => errors.push(e.message));
    page.on('console', msg => { if (msg.type() === 'error') errors.push(msg.text()); });
    page.setDefaultTimeout(15000);
    try {
      await page.goto(origin);
      await page.locator('.app-sidebar').waitFor();
      await navigate(page);
      await page.evaluate(() => document.fonts.ready);
      await page.locator('.map-artwork-image').evaluateAll(images => Promise.all(images
        .filter(image => image.getBoundingClientRect().top < innerHeight)
        .map(image => image.decode())));
      await page.screenshot({ path: resolve(output, `${scenario}.png`), animations: 'disabled' });
      const unexpected = await page.evaluate(() => window.__visualUnexpected);
      if (errors.length || unexpected.length) throw new Error(JSON.stringify({ errors, unexpected }));
      const bytes = await readFile(resolve(output, `${scenario}.png`));
      captures.push({ title, file: `${scenario}.png`, data: bytes.toString('base64') });
      console.log(`Captured: ${title}`);
    } catch (error) {
      await page.screenshot({ path: resolve(output, `${scenario}-failed.png`) }).catch(() => {});
      console.error(await page.locator('body').innerText());
      throw error;
    } finally { await context.close(); }
  }
  const sheet = await browser.newPage({ viewport: { width: 1968, height: 1400 }, deviceScaleFactor: 1 });
  await sheet.setContent(`<html lang="zh"><meta charset="utf-8"><style>body{margin:0;padding:16px;background:#15191f;color:#fff;font:18px "Microsoft YaHei",sans-serif}h1{font-size:24px;margin:0 0 8px}p{margin:0 0 16px;color:#b9c2cd}.grid{display:grid;grid-template-columns:1fr 1fr;gap:16px}.card{background:#242a33;padding:8px}h2{font-size:18px;margin:0 0 8px}img{display:block;width:100%}</style><h1>DemoTracer ${version} · GUI 视觉验收</h1><p>候选包生产前端 · 固定模拟数据 · 1240×800 · 非游戏运行验证</p><div class="grid">${captures.map((c,i) => `<div class="card"><h2>${i+1}. ${c.title}</h2><img src="data:image/png;base64,${c.data}"></div>`).join('')}</div></html>`);
  await sheet.locator('img').evaluateAll(images => Promise.all(images.map(i => i.decode())));
  await sheet.screenshot({ path: resolve(output, 'gui-acceptance.png'), fullPage: true });
  await writeFile(resolve(output, 'capture.json'), JSON.stringify({ version, mode: 'production-frontend-with-synthetic-ipc', indexSha256: createHash('sha256').update(index).digest('hex'), panels: captures.map(({ title, file }) => ({ title, file })) }, null, 2));
  console.log(`Acceptance sheet: ${resolve(output, 'gui-acceptance.png')}`);
} finally { await browser?.close(); server.close(); }
