# ValTrack

Desktop Valorant tracker (Rust + Tauri 2 + SvelteKit) that runs next to the game. See [PLAN.md](PLAN.md) for the features.

## Develop

```
npm install
npm run tauri dev      # the real app
npm run dev            # UI only in a browser, with sample data (add ?view=live for the live window, &final=1 for after the match)
```

## Live match window

When a match starts, ValTrack opens a second window (without taking focus from the game) with:

- the scoreboard of all 10 players: rank, peak, recent K/D, HS%, ACS, act win rate, level, parties
- **You vs. enemies**: your kills on each enemy vs. their kills on you

Riot shares no kills while a match is running, so during the match the duel panel shows your record against those players from earlier saved matches. About a minute after the match ends, when it's saved, the window switches to this match's K/D/A, HS%, ACS and duels.

Turn it off or open it by hand under Settings → Live match window, or with "Open live window" on the Live tab.

## Releases and auto-update

The app checks `https://github.com/ajdnikov/valtrack/releases/latest/download/latest.json` on start and every 4 hours, and shows an "Update and restart" bar when there is a newer version.

To publish a new version:

```
npm run release -- 0.2.0
```

That bumps the version in `package.json`, `tauri.conf.json` and `Cargo.toml`, commits, tags `v0.2.0` and pushes. The **Release** GitHub Action then builds the signed installer and publishes the release with `latest.json`.

Updates are signed. The private signing key is at `%USERPROFILE%\.tauri\valtrack.key` (no password) and in the repo secret `TAURI_SIGNING_PRIVATE_KEY`. Back it up: if it's lost, installed copies can't verify new updates and everyone has to reinstall by hand.

Auto-update needs the release files to be downloadable without signing in, so the repository (or wherever releases are published) has to be public.
