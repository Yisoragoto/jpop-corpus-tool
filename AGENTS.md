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
