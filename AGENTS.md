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
- This guest uses Command Line Tools. `../dev-macos test` reported that full
  Xcode is required. The development build uses `-Xswiftc -gnone` because
  `dsymutil` previously stalled in the guest. In a sandboxed checkout, a
  denied write to Clang's default cache can also surface as a Swift SDK
  mismatch when compiling the package manifest. After confirming the cache
  error, build from `macos/` with
  `CLANG_MODULE_CACHE_PATH="$PWD/.build/clang-cache" swift build --disable-sandbox --manifest-cache local --jobs 6 -Xswiftc -gnone --product JPCorpus`.
  This built and linked the Intel executable. XCTest remains unverified.
- A successful `swift build` updates `macos/.build/debug/JPCorpus`, while
  reopening the existing Dev bundle can still run an older executable. Build
  the Dev bundle or stage a signed copy before asking for an interaction
  retest. Check `codesign --verify --deep --strict` and compare temporary
  signature-stripped copies of the bundled and freshly built executables
  with `cmp`. Preserve the Dev bundle identifier and development library.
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

- When investigating a user's latest build, inspect the actual debug release's
  latest-macos.json buildId and corresponding commit. Stable, main, a feature
  branch, local uncommitted work, CI artifacts and the downloadable debug DMG
  are distinct states. Never infer published fixes from source alone.
- After changing Rust messages, update app/src/locales/backend.ts: add new
  messages, remove obsolete ones, preserve placeholders. Run the full frontend
  suite, including rustMessages.test.ts; typecheck and i18n.test.ts alone missed
  the gate that blocked debug publication after cdecfe6.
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
