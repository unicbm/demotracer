// Copyright (c) 2026 unicbm. All rights reserved.
// Licensed under the GNU Affero General Public License v3.0 only. See LICENSE in the project root.
// Synthetic visual-test data only; never loaded by the production application.
export function installVisualFixture({ scenario, version, notes, playbackNotes = notes }) {
  localStorage.setItem('demotracer.language', 'zh');
  localStorage.setItem('demotracer.theme', 'dark');
  localStorage.setItem('demotracer.presence-telemetry-consent.v1', 'disabled');
  localStorage.setItem('demotracer.aggregate-telemetry.v1', 'disabled');
  const root = 'C:/Acceptance/Library';
  const path = `${root}/sample-match.dtr`;
  const sha = 'a'.repeat(64);
  const players = Array.from({ length: 10 }, (_, i) => ({
    name: `Player ${String(i + 1).padStart(2, '0')}`, steamId: String(76561198000000000n + BigInt(i)),
    team: i < 5 ? 't' : 'ct', side: i < 5 ? 't' : 'ct', matchTeam: i < 5 ? 'a' : 'b',
    teamName: i < 5 ? 'Team Alpha' : 'Team Bravo', rounds: 4, files: 4,
    kills: 18 - i, deaths: 12 + i, assists: 3, score: 30 - i,
    details: { totalDamage: 1800 - i * 90, statsRounds: 24, headshotKills: 6 },
  }));
  const rounds = Array.from({ length: 4 }, (_, i) => ({
    round: i + 1, files: 10, cosmeticFiles: 0, stickerFiles: 0, charmFiles: 0,
    durationSeconds: 85 + i * 5, sequenceLength: 4 - i, available: true,
    tSteamIds: players.slice(0, 5).map(p => p.steamId), ctSteamIds: players.slice(5).map(p => p.steamId),
    commands: { goRound: `dtr_round ${i + 1}`, goSequence: 'dtr_sequence 1' },
  }));
  const archive = {
    root: path, manifestPath: path, demoPath: 'sample-match.dem', demoId: 'sample-match', demoSha256: sha,
    map: 'de_mirage', tickRate: 64, abi: 20, formatVersion: 13, compatibility: 'supported',
    totalFiles: 40, playableFiles: 40, outputBytes: 12345678, playable: true, players, rounds,
    voice: { requested: false, sidecars: 0, rounds: [] },
    cosmetics: { requested: false, stickerRequested: false, charmRequested: false, files: 0, stickerFiles: 0, charmFiles: 0 },
    issues: [], displayName: 'Team Alpha vs Team Bravo', metadataStatus: 'current', durationSeconds: 2400,
    converterVersion: '1.5.4', roundOutcomes: [],
  };
  if (scenario === 'archive') localStorage.setItem('demotracer.library-session.v1', JSON.stringify({
    manifestPath: path, selectedRound: 1, selectedPlayer: null, commandMode: 'sequence',
  }));
  localStorage.setItem('demotracer.local-environment.v1', JSON.stringify({ cs2Path: 'C:/Acceptance/CS2', demoRoots: [], soundNotifications: false }));
  const diagnostics = session => ({ revision: 0, session, logError: null, logPath: null, entries: [] });
  window.__visualUnexpected = [];
  // mockIPC and mockWindows are supplied from the installed Tauri SDK by the runner.
  mockWindows('main');
  mockIPC((cmd, args) => {
    switch (cmd) {
      case 'plugin:app|version': return scenario === 'update' ? '1.6.5' : version;
      case 'plugin:window|is_maximized': return false;
      case 'plugin:window|set_title': return null;
      case 'plugin:window|set_theme': case 'plugin:window|set_background_color':
      case 'plugin:webview|set_webview_background_color': case 'plugin:webview|set_webview_zoom': return null;
      case 'plugin:resources|close': return null;
      case 'load_gui_preferences': return null;
      case 'save_gui_preferences': return null;
      case 'load_workspace_background': return null;
      case 'read_workspace_background': return null;
      case 'configure_telemetry': case 'submit_telemetry': return null;
      case 'list_batch_imports': return { batches: [] };
      case 'default_library_dir': return root;
      case 'scan_demo_library': return { root, entries: [{ ...archive, compatibility: 'current', modifiedAtMs: 1793404800000,
        rounds: 4, files: 40, sourceAvailable: false, players: players.map(p => ({ ...p, team: p.matchTeam })) }], skipped: [] };
      case 'choose_demos': return ['C:/Acceptance/sample-series.rar'];
      case 'prepare_demo_import':
        if (JSON.stringify(args.paths) !== JSON.stringify(['C:/Acceptance/sample-series.rar'])) {
          throw new Error('Archive selection did not reach the import command.');
        }
        return ['C:/Acceptance/sample-a.dem', 'C:/Acceptance/sample-b.dem'];
      case 'preflight_demo_sources': return args.request.paths.map(sourcePath => ({ sourcePath, sourceSizeBytes: 123456789, compressed: false, matches: [] }));
      case 'read_manifest': return archive;
      case 'load_steam_profiles': return [];
      case 'list_activity_logs': return [];
      case 'append_activity_log': return { id: crypto.randomUUID(), timestampMs: Date.now(), ...args.request };
      case 'server_diagnostics': return diagnostics('visual');
      case 'configure_server_diagnostics': return diagnostics(args.session);
      case 'detect_cs2_installations': return [];
      case 'playback_release_status': return { appVersion: version, currentVersion: '1.6.5' };
      case 'playback_update_status': return { latestVersion: version, updateAvailable: scenario === 'update', notes: playbackNotes };
      case 'plugin:updater|check': return scenario === 'update'
        ? { rid: 1, currentVersion: '1.6.5', version, body: notes, date: '2026-10-31T00:00:00Z' } : null;
      default:
        window.__visualUnexpected.push(cmd);
        throw new Error(`Unexpected visual-test IPC: ${cmd}`);
    }
  }, { shouldMockEvents: true });
}
