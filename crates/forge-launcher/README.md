# forge-launcher

The version launcher (spec 12): before any command, run the Forge release the repository's `forge.lock` pins.
Depends on `forge-core` only; it reads the lock's `forge` key with forge-core's `version::lock_pin` (TOML, the key
into a `ReleaseVersion`, as `forge-apply`'s record reads it, 12.21).

- `dispatch(world, command) -> Decision` = `Situation::read` (what the command is, said by `forge-cli`; the pin, the
  cache) then the pure `decide`:
  `RunHere`, `RunInstead(note)`, `Exec{pin, path}`, `DownloadThenExec{pin, running}`,
  `DownloadInBackground{pin, running}`, `Refuse`.
- `latest_release(world)` is the version of the latest release, from its `SHA256SUMS` (12.36).
- `perform(world, decision, args) -> Outcome` carries it out (download, detached download, exec); `launch` is both.
  On return the command runs here; `Outcome::RunNoted` carries the `LauncherNote` to record (and to show as the
  SessionStart `systemMessage`); `Outcome::Refused` exits 1.
- `background_download(world, version)` is the detached download's work, behind the hidden
  `claude-forge internal download-forge <version>` that `forge-cli` routes here.

Invariants: no Forge crate but `forge-core`; `Situation.running` is the one running version; downloads are
checksum-verified against `SHA256SUMS` and installed under `bin/.forge-<version>.lock`.
