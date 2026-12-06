// Copyright (c) 2026 unicbm. All rights reserved.
// Licensed under the GNU Affero General Public License v3.0 only.
// See LICENSE in the project root for license information.
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

const repo = 'unicbm/demotracer';
const bot = 'dependabot[bot]';
const manifests = new Map([
  ['routine-web', /^(?:desktop\/gui|cloudflare\/telemetry)\/(?:package\.json|pnpm-lock\.yaml)$/],
  ['routine-rust', /^desktop\/(?:converter|gui\/src-tauri)\/Cargo\.(?:toml|lock)$/],
  ['routine-nuget', /^server\/plugins\/DemoTracer\/tests\/DemoTracer\.Tests\/DemoTracer\.Tests\.csproj$/],
]);

// Use the signed commit trailer, never the editable PR title, labels or body.
// Any unfamiliar format or mixed group stays with the maintainer.
export function routineUpdate(message, files) {
  const sections = message.split('\n---\nupdated-dependencies:\n');
  if (sections.length !== 2 || !files.length) return false;
  const [metadata, signoff] = sections[1].split('\n...\n');
  if (!signoff || !metadata.startsWith('- dependency-name: ')) return false;
  const records = metadata.split(/\n(?=- )/);
  return records.every(record => {
    const fields = /^- dependency-name: ("?)([@\w./-]+)\1\n  dependency-version: \d+\.\d+\.\d+\n  dependency-type: direct:(?:development|production)\n  update-type: version-update:semver-(?:minor|patch)\n  dependency-group: ([\w-]+)$/.exec(record);
    if (!fields) return false;
    const [, , name, group] = fields;
    if (/^(?:@tauri-apps\/|tauri(?:-|$)|bitter$|phf(?:_macros)?$|prost$|CounterStrikeSharp\.API$|ZstdSharp\.Port$)/i.test(name)) return false;
    return files.every(file => manifests.get(group)?.test(file));
  });
}

export function eligible(run, pr, commit, files) {
  return run.event === 'pull_request' && run.conclusion === 'success' &&
    run.path === '.github/workflows/ci.yml' && run.head_repository.full_name === repo &&
    pr.state === 'open' && !pr.draft && pr.base.ref === 'main' && pr.base.repo.full_name === repo &&
    pr.user.login === bot && pr.head.repo?.full_name === repo &&
    pr.head.ref.startsWith('dependabot/') && pr.head.ref === run.head_branch &&
    pr.commits === 1 && pr.head.sha === run.head_sha && commit.sha === run.head_sha &&
    commit.author?.login === bot && commit.commit.verification.verified === true &&
    files.length === pr.changed_files && files.every(file => file.status === 'modified') &&
    routineUpdate(commit.commit.message, files.map(file => file.filename));
}

function merge(run) {
  const pulls = run.pull_requests.filter(p => p.base.ref === 'main' && p.head.sha === run.head_sha);
  if (pulls.length !== 1) return console.log('No unique main PR for this CI run.');
  const number = pulls[0].number;
  const get = path => JSON.parse(execFileSync('gh', ['api', 'repos/' + repo + '/' + path], { encoding: 'utf8' }));
  const path = 'pulls/' + number;
  const pr = get(path);
  if (pr.state !== 'open' || pr.user.login !== bot || pr.head.sha !== run.head_sha) return;
  const [commit] = get(path + '/commits');
  const files = get(path + '/files?per_page=100');
  if (!commit || !eligible(run, pr, commit, files)) return console.log('Maintainer review required.');
  // Branch protection enforces validate against current main. Never bypass it.
  execFileSync('gh', ['pr', 'merge', String(number), '--repo', repo, '--auto', '--squash',
    '--match-head-commit', run.head_sha], { stdio: 'inherit' });
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  merge(JSON.parse(readFileSync(process.env.GITHUB_EVENT_PATH, 'utf8')).workflow_run);
}
