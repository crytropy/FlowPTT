# FlowPTT

## Platforms

Development happens on a Mac; the product targets Windows 11.

- Input method, custom title bar, screenshots and performance count as verified only on real Windows. A result from macOS or Linux does not settle a `V-xx` question in the validation report.
- The validation report starts at `docs/validation-report.md`: the summary and the table of results. Each `V-xx` goes in its chapter under `docs/validation-report/`; a changed conclusion also goes in that table.
- Run `scripts/check.sh` before every push, from the tree being pushed. It is the whole CI `check` job, and off Windows it also lints `#[cfg(windows)]` code. Linking and running that code happens in CI and on the test machine below.
  - When running tests individually, note that `cargo test --workspace` silently skips tests behind the `screenshot` feature (`session`, settings page, passwords, screenshots); run `cargo test-screenshots` for those.
  - Tests that need a **發布版** (cargo feature `published-build`) go in `cargo test-published-build`. It leaves that build in `target`, so run `cargo build` afterwards.
- CI is the Windows check for a change: push the branch and read its `check`, `windows-exe` and `screenshots` jobs, which all run on Windows.
- FS024 is a Windows 11 computer next to the Mac kept for tests. `scripts/windows-test.sh` runs the tests there on the pushed branch; pass a PowerShell command to run that instead. Use it for what CI cannot show:
  - a change to keys or the input method, before merging: the CI runner cannot open Microsoft Bopomofo, so CI stays green with those tests skipped;
  - a performance number, which only a large refactor or a complex feature calls for. It is real x64 Windows with a slow processor and Intel UHD Graphics: say so with every number;
  - anything the person asks to see on a real computer.

  The output comes at the end. Runs from different sessions share one clone there and queue by themselves. How it is set up and what must not change: `~/dev/index-home/docs/agents/windows-test-machine.md`.
- To look at a picture drawn on Windows, push the branch and run `scripts/windows-screenshot.sh OUT.png`, followed by any options of `ptt-screenshot` (`docs/recording.md`, 「重播成 PNG」).
- When a change affects how something is drawn, run CI on the branch before writing up the result: only the CI `screenshots` job compares the pictures with `flowptt.exe` on a desktop at several display scales.
- To run CI on a branch that has no PR: `gh workflow run ci.yml --ref <branch>`.
- To try a build on Windows, download the `flowptt-windows` artifact from the CI run: `gh run download <run-id> -n flowptt-windows`.
- Before adding a keyboard shortcut, pick a key from the reserved-key list in `docs/reserved-keys.md` and update that list.
- Only a person may connect to the real PTT. Start `flowptt` as `flowptt --fake-page`; `bbs_net::connect` refuses other machines when `CLAUDECODE`, `AI_AGENT` or `CI` is set.
  - A test may start `flowptt` without `--fake-page` when it sets `CI=1` and points `APPDATA` at a temporary folder whose settings list only a site on `127.0.0.1`, as `crates/flowptt/tests/starting_twice_on_windows.rs` does.

## Working folders

This repo skips `~/dev/CLAUDE.md` and `index-home` (`.claude/settings.json`); these are the parts that still apply:

- Reports and handoff notes go in `~/dev/_temp/`, which survives a reboot.
- herdr worktrees live in `~/dev/_worktrees/<repo>/<branch>`. Work only in your own; the others belong to other sessions.
- Keep `~/dev/*-secrets` closed.

## Merging pull requests

`main` has required checks and no merge queue.

- Door is two-way: once the PR is open, run `gh pr merge <n> --repo crytropy/FlowPTT --squash --auto`. GitHub merges it when the checks pass and deletes the branch.
- Door is one-way or unclear: leave `--auto` off and ask the user.
- After `--auto`, run `bash ~/dev/index-home/tools/watch-pr.sh crytropy/FlowPTT <n>` in the background, as the whole command: with anything before or after it, it stays in the Mac sandbox and only ever prints `還沒結果`. The work is finished when it prints `MERGED`.
  - `紅了：<check>`: fix it, push, run the script again.
  - `CONFLICTING`: merge `origin/main`, resolve, run `scripts/check.sh`, push, run the script again.
  - `CLOSED`: stop and ask the user.
  - `還沒結果`: run the script again.

## Dependabot

The user merges Dependabot PRs by hand. Before that, report on each: who publishes it, breaking changes in a major version, CI result, and any CI step that got much slower.

## Agent skills

### Issue tracker

Issues are tracked in GitHub Issues for crytropy/FlowPTT, via the `gh` CLI. See `docs/agents/issue-tracker.md`.

### Triage labels

Uses the five default triage labels (needs-triage, needs-info, ready-for-agent, ready-for-human, wontfix). See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: one `GLOSSARY.md` and `docs/adr/` at the repo root. See `docs/agents/domain.md`.
