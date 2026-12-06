// Copyright (c) 2026 unicbm. All rights reserved.
// Licensed under the GNU Affero General Public License v3.0 only.
// See LICENSE in the project root for license information.
import assert from 'node:assert/strict';
import test from 'node:test';
import { eligible, routineUpdate } from './merge-dependabot.mjs';

const record = (name, group = 'routine-web', type = 'patch') => [
  '- dependency-name: ' + name,
  '  dependency-version: 1.2.3',
  '  dependency-type: direct:production',
  '  update-type: version-update:semver-' + type,
  '  dependency-group: ' + group,
].join('\n');
const message = (...updates) => 'bump\n\n---\nupdated-dependencies:\n' + updates.join('\n') + '\n...\n\nSigned-off-by: dependabot[bot]';
const web = ['desktop/gui/package.json', 'desktop/gui/pnpm-lock.yaml'];

test('routine groups allow patch and minor updates only in their manifests', () => {
  assert.ok(routineUpdate(message(record('"@mantine/hooks"'), record('vite', 'routine-web', 'minor')), web));
  assert.ok(routineUpdate(message(record('uuid', 'routine-rust')), ['desktop/gui/src-tauri/Cargo.lock']));
  assert.ok(routineUpdate(message(record('xunit', 'routine-nuget')), ['server/plugins/DemoTracer/tests/DemoTracer.Tests/DemoTracer.Tests.csproj']));
  assert.ok(!routineUpdate(message(record('vite'), record('typescript', 'routine-web', 'major')), web));
  assert.ok(!routineUpdate(message(record('vite'), 'unexpected metadata'), web));
  assert.ok(!routineUpdate(message(record('vite')), [...web, '.github/workflows/ci.yml']));
  assert.ok(!routineUpdate(message(record('uuid', 'routine-rust')), ['desktop/converter/parser/Cargo.toml']));
  assert.ok(!routineUpdate(message(record('uuid', 'routine-rust')), web));
});

test('core and unknown groups stay manual even inside an otherwise routine update', () => {
  assert.ok(!routineUpdate(message(record('vite'), record('"@tauri-apps/api"')), web));
  for (const name of ['bitter', 'phf', 'tauri-plugin-log']) {
    assert.ok(!routineUpdate(message(record(name, 'routine-rust')), ['desktop/gui/src-tauri/Cargo.lock']));
  }
  assert.ok(!routineUpdate(message(record('snap', 'review-parser')), ['desktop/converter/Cargo.lock']));
  assert.ok(!routineUpdate(message(record('vite', 'unrecognized')), web));
});

test('only the verified single Dependabot commit tested by CI can merge', () => {
  const repo = { full_name: 'unicbm/demotracer' };
  const user = { login: 'dependabot[bot]' };
  const head = { ref: 'dependabot/npm_and_yarn/web', repo, sha: 'abc' };
  const run = { event: 'pull_request', conclusion: 'success', path: '.github/workflows/ci.yml',
    head_repository: repo, head_branch: head.ref, head_sha: head.sha };
  const pr = { user, head, base: { ref: 'main', repo }, state: 'open', commits: 1, changed_files: 2 };
  const commit = { sha: head.sha, author: user, commit: { verification: { verified: true }, message: message(record('vite')) } };
  const files = web.map(filename => ({ filename, status: 'modified' }));
  assert.ok(eligible(run, pr, commit, files));
  for (const change of [{ draft: true }, { user: { login: 'someone' } }, { commits: 2 },
    { changed_files: 3 }, { head: { ...head, sha: 'new' } }, { head: { ...head, repo: { full_name: 'fork/repo' } } }]) {
    assert.ok(!eligible(run, { ...pr, ...change }, commit, files));
  }
  assert.ok(!eligible({ ...run, conclusion: 'failure' }, pr, commit, files));
  assert.ok(!eligible({ ...run, event: 'push' }, pr, commit, files));
  assert.ok(!eligible(run, pr, commit, [{ ...files[0], status: 'renamed' }, files[1]]));
  commit.commit.verification.verified = false;
  assert.ok(!eligible(run, pr, commit, files));
});
