# `.dtr` Format Contract

`.dtr` is the native replay file consumed by DemoTracer's CounterStrikeSharp
loader and BotController runtime.

All values are little-endian. The format is lossless for stored replay evidence:
movement snapshots, projectile events, high-fidelity metadata, subtick records,
and command-frame data retain their original
`f32`, integer, or UTF-8 JSON values. Readers do not reconstruct snapshot
velocities from positions.

## Container and Record Versions

- Portable archive: DTR v13, magic `CSDTRPAK`. `match.dem` or `match.dem.zst`
  produces one `match.dtr` under the library's map directory, without a per-demo folder.
- Manifest ABI: 20; manifest `format_version`: 13.
- Embedded replay blocks: v12, magic `CSDTRREC`; existing section encoding is unchanged.
- High-fidelity metadata writer: schema 5; reader accepts 4 and 5.
- BotController native ABI: 22.2; companion API: 7. Container storage does not change these interfaces.

The GUI and playback bundle must match. Legacy v12 / ABI 19 directories can be
explicitly upgraded from the library menu without the original demo. Upgrade
validates and copies blocks into a new sibling archive; it retains the original
folder and refuses to overwrite an existing destination. Import also upgrades
legacy archives while retaining its source. Older record encodings are rejected.

Round entries may include `notice` with the one-based `matchRound` and flags
`disconnected`, `rolledBack` and `replayed`. Playback addresses each attempt
by its unique `round` id. Match results exclude attempts the server rolled back.

## v13 Container

Each portable archive contains its manifest, lightweight library projection,
player-round recordings, optional voice clips, avatar images, analysis metadata
and notes. Source-path associations are machine-local application data, keyed by
the demo hash; they are not needed for playback or sharing. Original source paths
are excluded from embedded analysis metadata. Existing v13 directory archives
remain readable; importing them incorporates their portable metadata and notes.

The 64-byte little-endian header is followed by resource bytes and a trailing
UTF-8 JSON index. The index ends exactly at EOF:

| Offset | Type | Meaning |
| --- | --- | --- |
| 0 | 8 bytes | `CSDTRPAK` |
| 8 | u32 | Container version, 13 |
| 12 | u32 | Header size, 64 |
| 16 | u64 | Absolute index offset |
| 24 | u64 | Index byte length |
| 32 | 32 bytes | SHA-256 of the exact index bytes |

The index is an array of `{path, offset, length, sha256}` resources. Names are
case-sensitive UTF-8 logical keys, not filesystem paths: forward slashes only,
no empty/dot/parent components, colons or control characters, at most 1024 bytes.
Offsets and lengths are unsigned 64-bit values. Reject duplicate names, overlapping
ranges, overflow, ranges outside the payload region, invalid digests, truncated
files and trailing data. Index limits: 8 MiB / 32,768 resources; container limit:
128 GiB; each resource is limited to 64 MiB. Limits are checked before allocation.

Required resources are `manifest.json` and `library.json`. The latter retains
only the archive identity, round scores, player summaries and avatar references.
Optional `demo-info.json` and `library-info.json` carry portable detailed and
summary analysis respectively; `archive-note.json` carries the editable note.
Player details may include optional `sensitivity` evidence (method version 1),
with independent yaw/pitch estimates and discovery/held-out sample counts.
Only supported estimates include a sens value; conversion assumes default
axis coefficients of 0.022 and does not recover DPI. Old archives without this
field remain readable. The player-configuration sensitivity action reads the original
demo on demand; ordinary analysis and conversion do not run this estimator.
Manifest `files[].path` identifies an indexed
v12 record; avatar paths and `voice/roundNN.dtv` also identify indexed resources.
Only the selected resources are read; the plugin never extracts the archive.
No outer compression is applied to already-compressed replay sections.

Readers verify the index checksum when opening the archive and resource checksums
when reading full resources. GUI header-only browsing does not verify trajectory
payloads. Opening a replay, import, conversion validation and migration validate all resources;
playback validates the selected blocks before decoding. Prefetch identity includes
the container's physical file stamp and the resource address.

Writers operate only in the existing unpublished staging transaction, write
payloads sequentially, finalize the index/header and flush before publishing.
Adding optional resources during staging replaces the unpublished index. Published
containers are not edited in place. Metadata edits rebuild a temporary container
and atomically replace the file. SHA-256 detects corruption; it is not encryption
or proof of the archive's author.

## Reader Safety Limits

The maintained Rust/Desktop and C# readers apply the same default resource
policy before allocating or decompressing file data:

| Resource | Default ceiling |
| --- | ---: |
| File bytes | 64 MiB |
| sections | 32 |
| Compressed bytes per section | 48 MiB |
| Total compressed section bytes | 64 MiB |
| Decoded bytes per section | 48 MiB |
| Total decoded section bytes | 64 MiB |
| Replay ticks | 32,768 |
| Subtick moves | 1,179,648 |
| Subtick moves per tick | 36 |
| Projectile events | 4,096 |
| High-fidelity metadata JSON | 8 MiB |

The tick ceiling still permits about 8.5 minutes at 64 tick or 4.25 minutes at
128 tick for a single player-round replay.

File-backed readers also compare every declared payload length with the bytes
actually remaining in the opened file. Unknown sections count against the
same byte budgets and are skipped through a fixed-size buffer. Zstd
output is bounded by the declared decoded length; shorter or larger output is
rejected. Zstd readers allocate the validated section size, never an allocation
size supplied by the compressed frame.

## Manifest Statistics and Player Identity

Round and player `scoreboard` snapshots remain archive data for GUI analysis.
Playback reads only `files[].scoreboard.player_color`, `player_user_id` and
`player_entity_id` for player assignment and missing teammate colors. It ignores
all match totals and round scoreboards; statistics and settlement remain owned
by CS2. This does not change the manifest ABI or the `.dtr` format.

## Manifest Player Clan

Each `files[]` entry may carry `"clan": { "tag": "example", "id": 12345 }`.
The pair comes from `CCSPlayerController.m_szClan` and `m_unClanId32bit` at
the replay's live-start row. `id` is the unsigned 32-bit Steam group account ID,
not a SteamID64 or the team's `m_szClanTeamname`. If the source server explicitly
disabled `sv_clantags_enabled` at that row, the converter writes an empty tag
and ID zero regardless of the controller fields. A missing setting leaves the
recorded controller evidence unchanged.

Absent or incomplete evidence produces no override. An explicit empty tag and
ID zero clears the clan. Tags preserve Unicode and are bounded to 127 UTF-8
bytes with embedded NUL rejected; this is an application safety limit.
Playback requires the matched dtr-hider managed API v3 to apply clan evidence.

## Manifest Crosshair Evidence

`files[].view.crosshair_code` preserves the demo's sharing code as an opaque
string. Both legacy `CSGO-xxxxx-xxxxx-xxxxx-xxxxx-xxxxx` codes and the newer
46-character `CS`-prefixed codes are retained. Playback publishes the original
code through the controller's networked crosshair field; the game client owns
rendering, including its GPU crosshair path. No server-side HUD geometry or
re-encoding is involved. The existing 63-byte publication limit accommodates
both formats.

## Manifest Cosmetic Inspect Data

Manifest cosmetics may include this optional object on each
weapon, knife, or glove cosmetic:

```json
{
  "inspect": {
    "command": "csgo_econ_action_preview <payload-hex>",
    "steam_url": "steam://run/730/en/+csgo_econ_action_preview%20<payload-hex>"
  }
}
```

`command` and `steam_url` contain the same preview payload and are emitted
together when the cosmetic has a usable item definition, paint kit, seed, and
wear. The URL is the command wrapped in Steam's CS2 launch URI. The uppercase
payload is a deterministic CS2 `CEconItemPreviewDataBlock` protobuf with the
native leading byte and xCRC trailer. It contains appearance evidence only and
is not an inventory/market asset identifier.

An evidenced unpainted weapon with stickers, a charm or a custom name, or an
ownable unpainted knife, uses `paint_kit: 0`, `seed: 0`, and `wear: 0` in the
manifest and replay plan. These are neutral replay values, not observed texture
attributes. Playback clears previous attributes and writes no texture attributes
for these items; attachments and custom names retain their existing export gates.
Browser evidence omits seed and wear for unpainted items. Inspect previews retain
the unpainted definition and supported attachments/name. Gloves still require a
known nonzero paint kit. Missing or malformed painted attributes are not evidence
of an unpainted item.

Round cosmetics may include `stock_knife: true`, `stock_gloves: true`, and
`stock_weapons` (a list of weapon definition IDs). Each records an observed
engine appearance and suppresses randomization for that item. Older archives
without these optional fields retain their previous behavior.

Glove evidence is retained when the demo exposes an exact item definition,
paint kit, and wear but omits the texture seed. Such entries carry
`"seed": 0` as a placeholder plus `"seed_known": false`. The UI reports the
seed as unknown, and no inspect payload is generated. Playback uses the zero
seed after clearing prior glove attributes.

## Embedded v12 Record Header

| Field | Type | Notes |
| --- | --- | --- |
| magic | 8 bytes | `CSDTRREC` |
| version | `u32` | Must be `12` |
| tick_rate | `f32` | Demo tickrate estimate |
| round | `u32` | `total_rounds_played` window |
| side | `u8` | `2=T`, `3=CT`, `0=unknown` |
| flags | `u32` | Reserved |
| steam_id | `u64` | Player SteamID64 |
| tick_count | `u32` | Number of replay ticks |
| subtick_count | `u32` | Number of subtick moves |
| projectile_count | `u32` | Number of replay projectile events |
| play_start_tick_index | `u32` | First tick simulated at playback start |
| metadata_json_len | `u32` | Byte length of high-fidelity metadata JSON |
| map | `u16 len + utf8` | Map name |
| player_name | `u16 len + utf8` | Demo player name |
| section_count | `u32` | Number of section records |

Non-empty replays require `play_start_tick_index < tick_count`.

Round replay files may store up to 120 seconds of same-round freeze-time
context before `play_start_tick_index`. Playback still begins at
`round_freeze_end`; the pre-start context preserves held grenade button state
without replaying arbitrarily long paused freeze time.

## Embedded Record Sections

Each section is:

| Field | Type | Notes |
| --- | --- | --- |
| section_id | `u32` | Known IDs listed below |
| section_version | `u32` | Layout version for this section |
| codec | `u8` | `0 = none`; `2 = Zstandard` |
| pad | 3 bytes | Must be zero |
| flags | `u32` | Reserved |
| element_count | `u32` | Logical item count |
| uncompressed_len | `u64` | Expected decoded payload byte length |
| compressed_len | `u64` | Stored payload byte length |
| payload | bytes | Raw or compressed section payload |

Required sections:

| ID | Section | Section version | Count | Decoded payload |
| ---: | --- | ---: | ---: | --- |
| 1 | `MovementSnapshotV3` chain | `2` | `0 if tick_count == 0, else tick_count + 1` | Columnar delta-varint stream |
| 2 | tick metadata | `1` | `tick_count` | 8 bytes each |
| 5 | `SubtickMoveV3` | `1` | `subtick_count` | 28 bytes each |
| 8 | legacy input history | `1` | `tick_count` | 16-byte descriptors plus legacy entries |
| 9 | source state | `2` | Logical change count | 12 bytes per compact record |

Optional sections:

| ID | Section | Section version | Count | Decoded payload |
| ---: | --- | ---: | ---: | --- |
| 3 | `ProjectileEventV4` | `1` | `projectile_count` | 48 bytes each |
| 4 | `HighFidelityMetadataV6` | `1` | `0 or 1` | UTF-8 JSON |
| 6 | `CommandFrameV1` | `2` | `tick_count` | Columnar delta-varint stream |
| 7 | `MovementExtraV1` | `1` | `tick_count` | 48 bytes each |

Unknown section IDs must be skipped using `compressed_len`. Duplicate known
sections are invalid. Missing required sections are invalid. Optional
tick-aligned sections may be omitted; when present, their `element_count` must
equal `tick_count`.
Projectile and metadata sections are required when their header counts are nonzero.

The v12 writer uses Zstandard level 9 with independent, dictionary-free sections.
It stores a section uncompressed when compression would not reduce its size,
including empty sections. Brotli is unsupported. The section codec does not
change any replay values.

New exports retain the v12 input-history section with one empty descriptor per
tick: `source_client_tick = i32::MIN`, attack indexes `-1`, and entry count `0`.
This preserves compatibility with existing readers without collecting unused
history. Current readers skip this retired section using its bounded payload
length; it does not drive playback.

## Columnar Delta-Varint Sections

Native BotController ABI 22 uses 228-byte replay ticks, including a reserved
36-byte event tail. Every tail field must be zero; native loading rejects nonzero
payloads because native weapon-drop recording/replay is unsupported. This is an
in-memory API layout, not the DTR disk layout.
DTR readers initialize the native event tail to zero. High-fidelity events
provide C4 ownership evidence to the managed replay layer.

Section version 2 stores `MovementSnapshotV3` and `CommandFrameV1` values
bit-exactly.

Each logical field is stored as one complete time-series column. Array fields
use component order. Snapshot columns follow this order:

`origin[3]`, `velocity[3]`, `angles[3]`, `entity_flags`, `move_type`,
`buttons`, `buttons1`, `buttons2`, `duck_amount`, `duck_speed`,
`ladder_normal[3]`, `ducked`, `ducking`, `desires_duck`, `actual_move_type`.

Command-frame columns follow this order:

`forward_move`, `left_move`, `up_move`, `pitch`, `yaw`, `roll`, `buttons`,
`buttons1`, `buttons2`, `mouse_dx`, `mouse_dy`, `weapon_select`, `fields`,
`left_hand_desired`.

For every column:

1. An empty column writes no bytes.
2. The first value is written in its original little-endian width.
3. Each later value computes `delta = current_bits - previous_bits` modulo the
   field width.
4. Interpret `delta` as signed two's-complement, ZigZag-encode it, then write
   canonical unsigned LEB128.

`f32` columns operate on the original IEEE-754 `to_bits()` value, not on a
numeric approximation. Signed integer columns operate on their raw bit pattern.
The four one-byte snapshot columns and `left_hand_desired` use the same rule at
8-bit width. Native alignment padding is not stored in columnar payloads and is restored
as zero in native structs. For v2 sections, `uncompressed_len` is the exact
column stream length rather than `element_count × struct_size`.

## Tick Metadata

Tick metadata is:

| Field | Type |
| --- | --- |
| weapon_def_index | `i32` |
| num_subtick | `u32` |

Reconstruct replay ticks as:

- `tick[i].pre = snapshots[i]`
- `tick[i].post = snapshots[i + 1]`
- `tick[i].weapon_def_index = metadata[i].weapon_def_index`
- `tick[i].num_subtick = metadata[i].num_subtick`

The sum of all `num_subtick` values must equal header `subtick_count`.

Demo rows are post-command observations. For adjacent rows `i` and `i + 1`,
the converter takes movement/source state from row `i`, and command planes
and subticks from row `i + 1`. Projectile births in row `i + 1`
belong to replay tick `i`. This keeps jump and attack edges in the simulation
that produces `post`; pairing row `i` inputs with row `i` state replays them late.

## Structs

### `MovementSnapshotV3`

The native ABI layout is 92 bytes with `Pack=4`; the final byte is reserved.
The v12 disk stream retains its legacy `actual_move_type` column. New exports
write `255` (unknown); readers consume this column without applying it.

| Field | Type |
| --- | --- |
| origin | `f32[3]` |
| velocity | `f32[3]` |
| angles | `f32[3]` pitch/yaw/roll |
| entity_flags | `u32` |
| move_type | `u8` |
| pad | 3 bytes |
| buttons | `u64` |
| buttons1 | `u64` |
| buttons2 | `u64` |
| duck_amount | `f32` |
| duck_speed | `f32` |
| ladder_normal | `f32[3]` |
| ducked | `u8` |
| ducking | `u8` |
| desires_duck | `u8` |
| reserved | `u8` |

Playback applies movement type through native `SetMoveType`. Source-state
presence governs duck-state restoration.

`buttons`, `buttons1`, and `buttons2` store
`CInButtonStatePB.buttonstate1`, `buttonstate2`, and `buttonstate3` respectively.
They are three bit planes of one `EInButtonState` code, not interchangeable
masks. `buttonstate1` is the held-at-command-end plane; the transition planes
must remain separate so releases and short press-release sequences survive.
For raw planes `state1`, `state2`, and `state3`, semantic masks are decoded as
`held = state1`, `pressed = state3 | (state1 & state2)`, and
`released = state3 | (~state1 & state2)`. If only adjacent held masks are
available, the canonical loss-limited reconstruction is `state1 = current`,
`state2 = current ^ previous`, and `state3 = 0`; a same-command press-release
cannot be reconstructed from held snapshots alone.

Silent reload uses the existing reload input bit (`1 << 13`): a sustained hold
and its eventual release must survive as command planes and subtick edges,
including a press and release within one command. The converter does not
reduce reload input to a `weapon_reload` event or invent a fixed reload duration.
The live engine decides reload speed and sound; archived ammo/reload flags do
not overwrite that state. Starting playback in the middle of a reload cannot
reconstruct the missing earlier input from a reload flag alone.

### `SubtickMoveV3`

| Field | Type |
| --- | --- |
| when | `f32` |
| button | `u32` |
| pressed | `f32` |
| analog_forward | `f32` |
| analog_left | `f32` |
| pitch_delta | `f32` |
| yaw_delta | `f32` |

Source order is preserved for accepted subtick moves. DTR preserves every
finite `when < 1` value, including negative engine-authored phases for buffered
input events that predate the current command window. The file reader and
native staging buffers retain those signed values unchanged. Live playback
projects negative phases to `0` only when building CS2's `CSubtickMoveStepPB`,
whose accepted `when` domain is `[0, 1)`; the stored evidence is not rewritten.

### `ProjectileEventV4`

| Field | Type | Notes |
| --- | --- | --- |
| tick_index | `u32` | |
| weapon_def_index | `i32` | |
| kind | `u8` | `0=unknown`, `1=smoke`, `2=flash`, `3=he`, `4=molotov/incendiary`, `5=decoy` |
| pad | 3 bytes | |
| initial_position | `f32[3]` | |
| initial_velocity | `f32[3]` | |
| detonation_position | `f32[3]` | Legacy v12 field; new exports write zeros and playback ignores it |

### `CommandFrameV1`

| Field | Type | Notes |
| --- | --- | --- |
| forward_move | `f32` | Present when bit `0` is set |
| left_move | `f32` | Present when bit `1` is set |
| up_move | `f32` | Present when bit `2` is set |
| view_angles | `f32[3]` | pitch/yaw/roll; present when bit `3` is set |
| buttons | `u64[3]` | buttonstate1/2/3; present when bit `4` is set |
| mouse_dx | `i32` | Present with mouse bit `5` |
| mouse_dy | `i32` | Present with mouse bit `5` |
| weapon_select | `i32` | Legacy v12 field; new exports write `-1` and playback ignores it |
| fields | `u32` | Presence bitset |
| left_hand_desired | `u8` | Present when bit `7` is set |
| pad | 3 bytes | |

New exports leave command presence bit `6` clear. Readers consume the legacy
selection column and clear bit `6` before applying the remaining `0xbf` mask. Native ABI
weapon selection storage remains reserved. Playback resolves live weapon
entities from the recorded weapon definition rather than demo entity indexes.

### `MovementExtraV1`

Optional movement extras are validated, but the current runtime
does not consume them. Playback discards the decoded values; native compatibility
entry points validate these arguments without retaining a second copy.

| Field | Type |
| --- | --- |
| fields | `u32` |
| jump_pressed_time | `f32` |
| last_duck_time | `f32` |
| last_actual_jump_press_tick | `i32` |
| last_actual_jump_press_frac | `f32` |
| last_usable_jump_press_tick | `i32` |
| last_usable_jump_press_frac | `f32` |
| last_landed_tick | `i32` |
| last_landed_frac | `f32` |
| last_landed_velocity | `f32[3]` |

## High-Fidelity Metadata

Section ID `4` contains optional UTF-8 JSON metadata. Schemas `4` and `5` are accepted.

The top-level object contains:

- `schema_version`: current metadata schema is `5`.
- `round_start_balance`: optional demo-backed `m_iAccount` value from the first
  player row at or after the source round's live-start tick. Absence means no
  balance evidence and must never be interpreted as zero.
- `events`: player-scoped high-fidelity events.
- `ping_tick_indices`: optional sorted, unique player input frames that issued
  a ping. Only a live replay-controlled bot repeats the native command on that
  frame. CS2 determines the live point, urgency, recipients and expiry.
- `inventory_snapshots`: inventory state after weapon, armor, helmet or defuser
  changes, including freeze time. Playback initializes from the snapshot at or
  before its actual start cursor, then grants only newly acquired equipment at
  its recorded time. Later snapshots do not refill unrelated utility, undo
  damage, or remove human-introduced items.

New exports emit `bomb_initial_owner` or `bomb_planted`; readers also accept the
legacy v12 event names. Each new event stores
`tick_index`, the original demo `tick`, `kind`, and `actor_steam_id` for C4
ownership lookup. Inventory snapshots store counts, acquisition flags and gear;
the active weapon comes from tick metadata. The legacy JSON field
`active_weapon_def_index` is written as `-1` for older v12 readers.

Schema 5 compiles inventory acquisitions during export. Each `weapon_def_counts`
entry includes `acquired`, true only when its count increased since the previous
snapshot. `gear_acquired` is a bit mask: armor increase `1`, helmet acquisition
`2`, defuser acquisition `4`. Full counts and gear remain checkpoints for starting
or seeking; normal playback consumes acquisition flags and cancels pending grants
when later counts fall. It never repairs damage or refills unchanged utility.
For schema 4, readers calculate these flags once from successive inventory
snapshots per player and normalize the in-memory metadata to schema 5. Files
are not rewritten. Playback consumes the same plan for both schemas and does
not infer utility acquisitions from pickup events.

## Source State Changes

Section 9, version 2, stores compact source-state records. Field IDs and scalar
types are specified in `server/runtime/common/contracts/replay-source-fields.v1.json`.
Records sort by `(tick_index, field_id)`, with no duplicate keys. The section is
required even when empty. Absent values require zero bits; present values preserve
exact float/integer bits, including a real zero. Floats must be finite and booleans
must be zero or one. All changes refer to a replay pre tick.

Native playback indexes these changes for start/seek/loop initialization and the
first use of a newly created or acquired weapon. It does not write them on every
tick or reset an existing weapon when switching back to it. Player tickbase and
ServerInfo tick interval establish source time; positive event/deadline clocks
are rebased to live simulation time, while inactive sentinel values are preserved.
Aim-punch base states belong to AimPunchServices and are not added to command view
angles. Stop and handoff preserve native motion and weapon state.

Boundary writes mark entity state dirty, including networked nested services.
This requests serialization; it does not confirm client receipt or that the
recorded value survives simulation before the next snapshot. Local view/history
angles feed simulation; the engine publishes the resulting eye angles.
Weapons are selected through the native deploy path before restoring their attack
deadlines. Writers omit clip counts, reserve ammo, reload flags and the unused
ServerTick field. Playback never restores
ammunition, including during initial start or weapon replacement.
The live server owns ammunition capacity, supply and reload rules. Source and
live tick intervals must match; playback does not resample state clocks.

A discontinuous start already on a ladder requires a valid recorded contact
normal. When the demo omits it, start before mounting the ladder so native movement
can establish contact. Playback rejects that unsupported start instead of using a
zero or stale plane. Playback leaves the ladder surface index to native contact
detection; recorded indices remain readable but are not restored.

Manifest ABI 20 requires the v13 container reader, the embedded v12 record reader and BotController ABI 22
source-state capability (bit 17).

### Compact Source State (section 9, version 2)

Source-state `element_count`
is the number of logical changes, including clock-run expansion; the number of
stored records is `uncompressed_len / 12`. Empty sections have both counts zero.
The body contains two little-endian u32 columns followed by value byte planes:

1. Tick-index deltas from the preceding stored record (initial index zero).
2. Descriptors: bits 0..6 field ID, bit 7 presence, bits 8..31 run length minus one.
3. Value-bit XORs against the preceding stored value of the same field (initial
   bits zero), grouped by ascending field ID. Each group stores four byte planes
   from least to most significant byte, preserving record order within the field.
   Group lengths are derived from the descriptor column. The XOR baseline is the
   preceding record's initial value, even when that record represents a run.

Only a present PlayerTick (ID 1) may have a run longer than one tick. It represents
consecutive changes at `start_tick + i` with value `start_bits + i` modulo 2^32.
Writers merge only observed consecutive increments; gaps, pauses, jumps and
absence retain their exact meaning. Runs must fit inside the replay, must not
overlap, and must sum to `element_count`. Stored records retain strict
`(tick_index, field_id)` ordering. Each decoded initial value obeys the presence
and type rules above. The final value of a run remains in force until the next change.

The converter and managed/native playback retain compact runs in memory. The
16-byte native change structure assigns `present`
bit 0 to presence and bits 1..24 to run length minus one (bits 25..31 must be zero).
Non-clock fields retain 0/1. Native seek/start queries calculate only the requested
clock value; neither loading nor continuous playback expands or rewrites it per
tick.

Field IDs 0, 52, 53, 54, 65 and 66 are reserved and omitted from exports. PlayerTick and all other source evidence remain available at
every recorded tick. No float quantization or snapshot/subtick decimation is used.
