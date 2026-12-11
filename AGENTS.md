# Dual-Platform Synchronized Development (Windows Host + macOS VM)

- **Shared active branch**: Keep Windows (`D:/jp_corpus/worktrees/windows-dev`)
  and the macOS VM checkout (`~/Documents/Codex/2026-12-05/mac-https-github-com-yisoragoto-jpop/work/jpop-corpus-tool-dev`)
  aligned on the same shared development branch (`dev/sync`; independent cross-platform
  features such as `feat/library-package` live on their own synced topic branch).
- **Single-entry orchestration**: Coordinate cross-platform changes from the Windows
  host over passwordless SSH (`ssh macvm`, forwarded via Reims-Go `D:/Data/reims-go/reims-go.exe`
  on `127.0.0.1:2222`, user `soraction`). Multi-line SSH commands from Windows
  PowerShell must strip `\r` / base64-encode (or use the workspace helper
  `d:/jp_corpus/.agents/skills/dual-platform-dev/scripts/Invoke-MacVM.ps1`).
- **macOS runner & remote Codex**: Run macOS builds/tests via `../dev-macos`
  (`status | build | run | test | rust-test`) inside the VM. For parallel or
  complex macOS tasks, non-interactive Codex CLI is available at `~/.local/bin/codex`
  (`codex exec`, reusing the signed-in ChatGPT Desktop session).
- **Parity rule**: Any feature, navigation change, Rust FFI/API change, or UI
  message change affecting both platforms must be implemented and verified on
  **both** Windows and macOS before marking the issue complete:
  1. Update shared Rust crates (`rust/`) and UI message tables (`app/src/locales/backend.ts`,
     `macos/Localization/en.json`).
  2. Implement both clients (`app/` and `macos/`), keeping navigation structure,
     entry points, and command-palette routes in sync.
  3. Run full Windows frontend validation (`npm run typecheck`, full `vitest run`
     including `rustMessages.test.ts` and `i18n.test.ts`), `python3 macos/scripts/gen-l10n.py --check`,
     macOS `dev-macos rust-test`, `dev-macos test` (XCTest + `SourceGuardTests`),
     and update both local Dev apps in place (`Start-WindowsDev.ps1` / `dev-macos build` or `run`).
  4. Commit and push to the shared branch (`origin/dev/sync`), then fast-forward
     both checkouts so neither side drifts.

# Windows Dev workspace

- Use `D:/jp_corpus/worktrees/windows-dev` (currently aligned on shared branch
  `dev/sync`, alongside legacy `dev/windows`) for Windows development on this
  machine. The installed app and the macOS VM workspace are separate from this
  checkout.
- Open the **JPOP Corpus Tool Dev** desktop shortcut or run
  `pwsh -ExecutionPolicy Bypass -File scripts/Start-WindowsDev.ps1` here.
  The launcher opens the existing executable and runs Vite in the background.
  Leave Dev running so Vite applies React and CSS changes as files are saved.
  For changes to the startup sequence, reload the WebView or reopen Dev to see it
  from the beginning.
- After a Rust or Tauri configuration change, close Dev and run
  `pwsh -ExecutionPolicy Bypass -File scripts/Start-WindowsDev.ps1 -Build`
  to update the executable. This explicit build uses the bounded, no-dialog
  compiler preflight in `scripts/Invoke-Rust.ps1`. Use one build at a time
  and diagnose compiler startup failures before another build.
- Dev uses port 5178 and keeps its library, settings, WebView2 profile and Cargo
  output under the ignored `.windows-dev/` directory. Use an empty dev library
  or a snapshot at `.windows-dev/library`. Preserve the snapshot across source
  updates. For UI-only work, `scripts/Start-WindowsDev.ps1 -Browser` serves
  `http://127.0.0.1:5178/dev-mock.html` without compiling Rust. Close the desktop
  session before starting this preview because they use the same port.
- After each Windows change, bring the Dev session up to date and verify the
  affected behavior there. Record any step blocked by a build failure.

# Local validation

- On Windows, direct compiler launches previously produced repeated
  `rustc.exe` startup error dialogs (`0xc0000142`). Run local Cargo validation
  through `scripts/Invoke-Rust.ps1`, which suppresses OS error dialogs, checks
  startup with a timeout, and selects a usable temporary directory.
- A compiler startup failure is a stop condition. Diagnose it before attempting
  another build; never automatically retry it or start concurrent builds.
- Validate against fixtures or an explicit database copy. Never point migration
  or write tests at the user's active library.
- Shared callable capabilities belong in `jp-api::COMMANDS`. Their descriptions,
  effects and Rust argument/result types drive CLI and MCP discovery. Regenerate
  both files in `app/src/generated` when changing the contract; see
  `docs/automation.md`.
- Long tasks use `jp-jobs`; client adapters may send events or expose polling,
  but must not create another independent running/cancellation implementation.


# Release and macOS lessons

- This development checkout runs in an Intel (`x86_64`) macOS guest on a
  Windows host. Check `uname -sm` before choosing a platform validation command.
  Use the guest for native SwiftUI behavior and the Windows host for Windows
  validation. Keep per-machine database copies and use the development library
  or fixtures for interaction tests.
- This guest now uses full Xcode 26.5 (17F42), verified with
  `xcode-select -p` and `xcodebuild -version`. The previous
  Command Line Tools-only setup could not run XCTest. The development build uses `-Xswiftc -gnone` because
  `dsymutil` previously stalled in the guest. In a sandboxed checkout, a
  denied write to Clang's default cache can also surface as a Swift SDK
  mismatch when compiling the package manifest. After confirming the cache
  error, build from `macos/` with
  `CLANG_MODULE_CACHE_PATH="$PWD/.build/clang-cache" swift build --disable-sandbox --manifest-cache local --jobs 6 -Xswiftc -gnone --product JPCorpus`.
  This built and linked the Intel executable under both toolchains. With
  Xcode selected, using the same cache and Swift options with `swift test`
  and `--filter 'KaraokeStyleTests|KaraokeTests'` passed all 23 selected tests.
- After each update to the macOS app, rebuild and update the installed local
  Dev bundle as part of the same task. Verify the installed executable
  matches the validated build, then reopen that exact Dev bundle. Preserve
  its bundle identifier and development library. If installation or
  relaunch is blocked, report the blocker and whether Dev still has the old build.
- On the Intel Dev, installing the flowing-cover build from the development
  checkout regressed #61, #62 and #64. The preceding verified bundle combined
  uncommitted worktree changes, while the new build used the checkout's older
  native sources and Rust static library. Before packaging Dev, reconcile
  previously installed feature changes into its source checkout and verify the
  linked `libjp_ffi.a` was built from the matching Rust tree. Compare the
  intended native and Rust source inputs before replacing the installed bundle.
  The cumulative bundle passed the native loop model test and displayed the
  dictionary layout selector. During playback from Home on a copied library,
  accessibility inspection timed out. The Intel sample
  `macos/.build/dev-issue-sync-playback-13910.txt` (build SHA-256 starting
  `827185eb10d2`) captured main-thread AppKit and `LyricUnitLayout` work.
  The test instance was stopped after sampling and the original Dev library
  reopened. Interactive loop dragging in this build remains unverified.
- A successful `swift build` updates `macos/.build/debug/JPCorpus`, while
  reopening the existing Dev bundle can still run an older executable. Build
  the Dev bundle or stage a signed copy before asking for an interaction
  retest. Check `codesign --verify --deep --strict` and compare temporary
  signature-stripped copies of the bundled and freshly built executables
  with `cmp`. Preserve the Dev bundle identifier and development library.
- Size Home from the width available in its split-view pane. On the Intel
  Dev, reopening into macOS full screen left Home at its regular-window width
  when the layout depended on the full-screen flag. On the rebuilt Dev, Home
  filled the available pane in the restored 2288-point window with the
  lyrics sidebar open. Starting playback from Continue Listening in that
  fixture run timed out during UI inspection. The sample is in
  `macos/.build/dev-fullscreen-final-95332.txt`.
- Validate word-cloud cover counts after resolving and decoding artwork.
  The Intel fixture had 238 nonempty cover paths but 126 distinct decodable
  covers across 239 songs. The renderer's batch and visible-slot checks
  covered all 126 across normal and full-screen sizes. For the fallback,
  use a copy with fewer than six actual decodable covers and include duplicate
  and corrupt artwork. Check Reduce Motion for longer than the 24-second
  batch interval so a paused scroll cannot hide a running batch timer.
- Profile before lowering animation rates. The Intel sample
  `macos/.build/dev-high-cpu-15814.txt` captured per-frame cover wall drawing
  and scalar spectrum processing. Move cover tiles with Core Animation and
  stop their animation while the window is inactive. On the same development
  library copy, the old Home idle reading was 49.6% CPU in Activity Monitor.
  The new layer implementation produced several 0.7–1.4% idle observations
  with a brief 11.2% reading. These were short observations, not a foreground
  playback benchmark. The vectorized spectrum matched the old peak in the
  3,000-buffer debug benchmark and passed planar, interleaved and split
  buffer XCTest coverage.
- If first playback stalls, examine the native split-view controller path as
  well as lyric layout. On the Intel copy, `macos/.build/dev-app-perf-playback-31635.txt`
  showed the main thread inside the window inspector collapse/expand layout
  with the new cover layers already installed. After switching to a regular
  draggable split, opening lyrics via Home's resume button, playback progress
  and pause responded in the installed build (SHA-256 starts `38d36f220b23`).
  Playback CPU still fluctuated between 50.5% and 86.6% in a short sample.
  Do not use the idle result to claim that playback CPU is resolved.
- Check sheets opened from the full-screen lyrics stage as well as the
  ordinary library route. The stage forces a dark SwiftUI color scheme, and
  the screenshot showed white labels on a light AppKit sheet. Give the sheet
  a presentation background that matches its SwiftUI color scheme. Both
  routes still need a visual check with the new bundle.
- For a native UI freeze, sample the affected process before quitting it and
  record its build ID, page, playback state and last action. The existing
  Intel sample for the timing editor includes AppKit layout, waveform drawing
  and CoreText shaping on the main thread. Keep waveform peaks and unit labels
  outside the playback timeline so only the playhead depends on the animation
  tick. Hold the displayed time range during boundary drags so an edit to the
  first or last unit cannot change the pointer-to-time mapping mid-gesture.
  Check paused and playing states, song and line changes, edge drags with undo,
  window resizing, empty and short audio, and seeks beyond the visible time
  range using the development library. Those UI checks and the exact freeze
  trigger remain unverified. The running development app timed out during
  accessibility inspection.
- For a report that Dev will not quit, compare the executable inside the
  running bundle with the verified staged build, then sample that process
  before ending it. The reopened old Dev's three-second sample
  (`macos/.build/dev-freeze-12677.txt`, Intel guest) showed the main thread
  waiting for AppKit events throughout. It did not capture the earlier
  waveform rendering hotspot or establish why Quit failed. Regress both
  Command-Q and the app menu's Quit with the timing sheet open, and capture
  the stack during the actual quit attempt if either fails. The current quit
  delegate already bounds the wait for playback history. Verify that path
  before attributing a quit failure to the database.
- On the installed Dev update, opening the timing sheet from the playing
  full-screen lyrics stage again timed out in accessibility inspection
  (`macos/.build/dev-updated-freeze-13111.txt`). The sample captured AppKit
  constraint updates and repeated whole-song `LyricsTimingEditor.statuses`
  evaluation in row layout. Compute the statuses once per editor body from
  the same timing snapshot as the rows. Build validation does not establish
  that the sheet opens responsively or that the quit attempt now completes.
  The sampled build eventually displayed the sheet. Neither the shortcut
  nor the app-menu Quit exited while it was open in that run. Closing the
  clean sheet and then pressing Command-Q terminated Dev normally and
  allowed an in-place update. Retest quitting with the sheet still open
  separately from the close-then-quit path.
- When checking a karaoke-only visual change, confirm the karaoke mode is
  selected before interpreting a full-screen lyrics sample. In the Intel Dev
  check for the toolbar material, opening full-screen lyrics timed out in
  accessibility inspection and the sample
  (`macos/.build/dev-karaoke-stage-13421.txt`) included the scrolling
  `LyricsStage.stageLine` route. The karaoke material was not visually
  verified in that run.
  The later subtitle panel and warm highlight were verified on the installed
  Intel Dev by opening the song detail, starting playback, and using the
  song's direct Open Karaoke button. This route avoids loading the scrolling
  stage as an intermediate step when validating karaoke appearance.

- For a moved Mac library, count sources and missing audio on an explicit
  database and media copy. A path that resolves for playback can still be
  stale in the database. Managed audio filenames can contain the original
  numbering even after song IDs have shifted. Confirm selected folders and
  require one unclaimed match on the original parent folder and filename
  before updating the stored path. Preserve the prior scan stamp when it
  exists so the first scan still detects a changed audio tag. In the Intel
  239-track copy, the two configured directories accounted for 44 tracks,
  and one of the 195 managed tracks was directly under `raw/audio`. The
  final Rust FFI run registered all 239 tracks across 15 sources with zero
  missing. Removing one audio file, syncing an eligible sidecar, and removing
  a 28-track source passed on the copy. A separate M4A fixture upgraded an
  embedded line LRC to ESLRC through the same source scan and sync calls.

- The Intel Dev fixture verified the lookup wheel with the pointer over
  rendered dictionary text. The enclosing scroll bar moved from 0 to 1.
  During playback of the isolated four-song fixture, dragging the loop
  handles changed the interval from 6.0–11.0 seconds to 5.1–12.7 seconds.
- A native smoke run reached the Anki page but failed its screenshot
  assertion when full-screen mode exposed multiple windows. In that case
  captures have numbered names. Assert the capture result returned by
  `shot` for Anki and the imported library so window count does not decide
  whether the test recognizes a valid screenshot.

- When investigating a user's latest build, inspect the actual debug release's
  latest-macos.json buildId and corresponding commit. Stable, main, a feature
  branch, local uncommitted work, CI artifacts and the downloadable debug DMG
  are distinct states. Never infer published fixes from source alone.
- After changing Rust messages, update app/src/locales/backend.ts: add new
  messages, remove obsolete ones, preserve placeholders. Run the full frontend
  suite, including rustMessages.test.ts; typecheck and i18n.test.ts alone missed
  the gate that blocked debug publication after cdecfe6.
- The frontend Rust-message scan sees whole raw strings, including the text of
  embedded shell scripts. Use English comments inside the macOS updater shell
  script. A Chinese internal comment in the script triggered `rustMessages.test.ts`
  on the Intel guest. The full frontend suite passed after translating the comment
  without changing the script's commands or adding a UI translation.
- Japanese sample input used for a production tokenizer probe is data, not a
  UI message. Keep it unambiguous to the message scanner (for example kana-only
  input); do not weaken translation coverage or add a fake English translation.
- Run the repository's Clippy command with warnings denied before treating CI
  as green. New compiler/lint versions can reject previously accepted code.
  A source fix or a subset of passing tests does not prove the release gate.
- An Intel Mac installed an arm64-only debug DMG and could not relaunch.
  Test that both release tracks select only compatible assets, verify both
  slices before publishing a universal DMG, and check the staged executable
  before moving the installed app. Validate with `cargo test -p jp-update`
  and with real arm64 and Intel DMGs against a disposable app copy.
- macOS CI can succeed while the DMG is not published: the shared release
  workflow waits for Windows, and a Windows frontend failure can skip
  macos-publish. Verify the workflow, publish job AND remote asset buildId.
- Treat direct compiler failures from dependency build scripts as startup
  failures too, even if the wrapper's initial rustc probe passed. Preserve the
  error and diagnose before any further build; never auto-retry.
- Work from an isolated branch/worktree when the main working tree contains
  unrelated changes. Stage explicit files, and do not overwrite those changes.
- Capture newly discovered, verified workflow pitfalls here with the triggering
  scenario, the prevention rule and its validation command/evidence. Clearly
  label static risks and tests not run; do not record speculation as a fix.


# Dictionary and async state lessons

- Keep playback captions outside the word-cloud canvas's size calculation.
  `PlayerModel` clears lyric lines while switching songs. An inline caption
  then disappears and reappears, changing the geometry used as the word
  placement task key (static finding). Use a non-interactive caption overlay
  and animate the caption and active row locally. On the updated Intel Dev,
  full-screen word cloud → 夏 verified the centered playback controls and
  row timestamps. Accessibility inspection timed out during the consecutive
  playback check, so absence of flashing during song switches is unverified.

- Check glass popover controls before the first click, including sliders at
  their endpoints. On the Intel guest, the full-screen lyrics display popover
  showed translucent idle thumbs. The opaque AppKit thumbs were visibly
  verified at values 23, 9, 6 and 0 in the first installed build. Drag and
  click did not produce a verified value change in that run.
- When a lyrics control freezes during playback, sample before terminating.
  `macos/.build/dev-slider-freeze-54401.txt` showed the main thread in
  SwiftUI layout, including `LyricUnitLayout`, while the stage covered the
  lyrics inspector. Skip the inspector's content while an opaque stage
  covers it, and commit the layout-changing popover slider values on
  release. The rebuilt Intel Dev bundle was signed, installed in place
  and opened to Home. Initial playback and stage accessibility checks
  timed out, then the stage and popover became inspectable. The revised
  build showed opaque initial thumbs and quit normally via Command-Q
  from the stage after dismissing the popover. The automation drag did
  not verify a change in font size. Quit with the popover still open and
  repeated dragging during playback remain unverified.

- The published Sudachi asset is system.dic.xz, while old Python installs keep
  resources in sudachipy/resources and the dictionary in sudachidict_core/resources.
  Test fresh-library installs from the published archive, a bare .dic and a legacy
  directory. A developer venv can hide missing-resource bugs on clean machines.
- Stage, verify and load an imported dictionary before replacing the installed
  copy. Failed imports must preserve the old dictionary and remove temporary data.
  Do not recursively remove the live dictionary directory on validation failure.
- Network access through a browser does not prove native downloads can connect.
  Verify each platform's actual proxy behavior; do not assume Windows proxy
  support applies to macOS. Mirrors require the same trusted checksum as origin.
  Validate Content-Range offsets and sizes before appending resumed downloads.
- Long synchronous FFI work wrapped in an async Swift method is still in flight
  after Task.cancel(). Set observable busy state before the first await, keep it
  through completion/refresh using defer, and include it in AppModel.runningJobs.
  Disable duplicate UI actions too. A label that says 'copying' is not a busy flag.
- Test library-switch protection with a held fake FFI call. Assert that no new
  database is opened during the operation, duplicate installs are ignored, and
  both success and failure release the guard. Cancelling the wrapper must not
  release the guard while the fake/core call is still held.
- Swift async calls cannot be placed directly on the right of || or ?? because
  those operators use synchronous autoclosures. Await into a local value first.
- Fix both native Swift entry points and shared Rust behavior when applicable.
  Rust APIs existing or CI compiling does not prove a macOS UI route is wired
  correctly. Use bridge decoding tests and native interaction/smoke evidence.
- Keep internal source POS tags and mapped UPOS separate; use the right field
  for logic and display. Tokenizer equivalence requires matching configuration
  plugins as well as the dictionary; see docs/tokenizer.md.
