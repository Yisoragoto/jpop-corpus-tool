# Local validation

- On this Windows machine, direct compiler launches previously produced repeated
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
