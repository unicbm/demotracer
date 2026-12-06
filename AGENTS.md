# DemoTracer

Use main for routine work. The GUI, converter and Playback are AGPL-3.0-only.
Preserve third-party licenses, upstream attribution and the parser gitlink.
Keep private history, credentials, signing keys, demos, logs and local data out.
Keep the DTR v13 container and v12 record contracts aligned across all modules.
Bump the GUI and Playback together. Review and release from the same commit.

Follow docs/DEVELOPMENT.md for validation. Run the relevant product tests,
node tooling/scripts/check-source-layout.mjs --require-checkout and
pwsh -NoProfile -File tooling/scripts/check-release-contract.ps1.
Native changes also require the affected runtime's Release build and CTest suite.

Never assign replay control to humans. Release all replay ownership, injected
input, locks and transient state on every completion and failure path.
Preserve user configuration. Inspect the staged files before every public push.
Keep documentation brief; include only necessary usage, contracts and attribution.
