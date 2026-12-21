//! Command-line test tool for the Riot core.
//!
//!   cargo run --bin vtcli            one-shot: connect, print status and your rank
//!   cargo run --bin vtcli -- watch   print every game-state change
//!   cargo run --bin vtcli -- live    print the live match (or your last match if not in one)
//!   cargo run --bin vtcli -- profile print your own profile
//!   cargo run --bin vtcli -- sync    save your recent matches (VT_DATA_DIR overrides the folder)

use std::time::Duration;

use valorant_tracker_lib::riot::{LiveMatch, LiveTracker, Phase, Watcher, ranks, watcher};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cmd = std::env::args().nth(1);
    let watch_mode = cmd.as_deref() == Some("watch");
    if cmd.as_deref() == Some("live") {
        return live().await;
    }
    if cmd.as_deref() == Some("profile") {
        return profile().await;
    }
    if cmd.as_deref() == Some("sync") {
        return sync().await;
    }

    if watch_mode {
        println!("Watching game state (Ctrl+C to stop)...");
        let (mut rx, _clients) = watcher::spawn();
        loop {
            let s = rx.borrow_and_update().clone();
            println!(
                "[{:?}] match={} map={} queue={} score={}-{} party={}{}",
                s.phase,
                s.match_id.as_deref().unwrap_or("-"),
                s.map.as_deref().map(short_map).unwrap_or("-"),
                s.queue_id.as_deref().unwrap_or("-"),
                s.score_ally.map_or("-".into(), |v| v.to_string()),
                s.score_enemy.map_or("-".into(), |v| v.to_string()),
                s.party_id.as_deref().map(|p| &p[..p.len().min(8)]).unwrap_or("-"),
                s.error.map(|e| format!("  error: {e}")).unwrap_or_default(),
            );
            rx.changed().await?;
        }
    }

    let mut w = Watcher::default();
    let status = w.tick().await;
    println!("Phase:          {:?}", status.phase);
    if let Some(e) = &status.error {
        println!("Error:          {e}");
    }
    if let Some(me) = &status.me {
        println!("Player:         {}#{}", me.game_name, me.tag_line);
    }
    if let Some(r) = &status.region {
        println!("Region/shard:   {} / {}", r.region, r.shard);
    }
    if let Some(v) = &status.client_version {
        println!("Client version: {v}");
    }
    if let Some(m) = &status.match_id {
        println!("Match ID:       {m}");
    }
    if let Some(m) = &status.map {
        println!("Map:            {}", short_map(m));
    }

    // Authenticated request to Riot's servers, to prove the tokens work.
    if let (Some(session), true) = (w.session(), !matches!(status.phase, Phase::ClientClosed | Phase::ClientOnly)) {
        match session.remote.mmr(session.puuid()).await {
            Ok(mmr) => {
                let tier = mmr.pointer("/LatestCompetitiveUpdate/TierAfterUpdate").and_then(|v| v.as_i64());
                let rr = mmr.pointer("/LatestCompetitiveUpdate/RankedRatingAfterUpdate").and_then(|v| v.as_i64());
                match tier {
                    Some(t) => println!("Rank:           {} ({} RR)", ranks::tier_name(t), rr.unwrap_or(0)),
                    None => println!("Rank:           no competitive data"),
                }
            }
            Err(e) => println!("Rank lookup failed: {e}"),
        }
    }
    Ok(())
}

fn short_map(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

async fn live() -> anyhow::Result<()> {
    let (status, clients) = watcher::spawn();
    let (tracker, mut live) = LiveTracker::new(clients.clone());
    tokio::spawn(tracker.clone().run(status.clone()));

    // Wait for the watcher's first full tick.
    let mut status_wait = status.clone();
    let mut clients_wait = clients.clone();
    tokio::time::timeout(Duration::from_secs(20), async {
        while clients_wait.borrow().is_none() {
            clients_wait.changed().await.ok();
        }
        while status_wait.borrow().phase == Phase::ClientClosed {
            status_wait.changed().await.ok();
        }
    })
    .await
    .map_err(|_| anyhow::anyhow!("could not connect to Valorant"))?;

    let phase = status.borrow().phase;
    println!("Phase: {phase:?}");
    if !matches!(phase, Phase::Pregame | Phase::InGame) {
        println!("Not in a match: previewing your last match.");
        tracker.start_preview().map_err(anyhow::Error::msg)?;
    }

    let done = |m: &Option<LiveMatch>| m.as_ref().is_some_and(|m| m.players.iter().all(|p| !p.stats_loading));
    let started = std::time::Instant::now();
    let result = tokio::time::timeout(Duration::from_secs(120), async {
        loop {
            if done(&live.borrow_and_update()) {
                break;
            }
            live.changed().await.ok();
        }
    })
    .await;
    let Some(m) = live.borrow().clone() else {
        anyhow::bail!("no match data");
    };
    if result.is_err() {
        println!("(timed out waiting for all stats)");
    }
    println!(
        "{:?}  map={}  queue={}  loaded in {:.1}s",
        m.source,
        m.map_id.as_deref().map(short_map).unwrap_or("-"),
        m.queue_id.as_deref().unwrap_or("-"),
        started.elapsed().as_secs_f32()
    );
    println!(
        "{:<4} {:<6} {:<26} {:<16} {:<14} {:<10} {:>6} {:>6} {:>6} {:>4}",
        "Team", "Party", "Player", "Rank", "Peak", "Act W/G", "K/D", "HS%", "ACS", "Lvl"
    );
    for p in &m.players {
        let name = match (&p.game_name, &p.tag_line, p.hidden) {
            (_, _, true) => "Hidden".to_string(),
            (Some(n), Some(t), _) => format!("{n}#{t}"),
            _ => "?".to_string(),
        };
        let rank = p.rank.as_ref().map_or(if p.rank_failed { "failed".into() } else { "-".into() }, |r| {
            format!("{} {}", ranks::tier_name(r.tier), r.rr)
        });
        let peak = p.rank.as_ref().map_or("-".into(), |r| ranks::tier_name(r.peak_tier).to_string());
        let wg = p.rank.as_ref().map_or("-".into(), |r| format!("{}/{}", r.wins, r.games));
        let (kd, hs, acs) = p.stats.as_ref().map_or(("-".into(), "-".into(), "-".into()), |s| {
            (
                format!("{:.2}", s.kd),
                s.hs_pct.map_or("-".into(), |v| format!("{v:.0}%")),
                s.acs.map_or("-".into(), |v| format!("{v:.0}")),
            )
        });
        println!(
            "{:<4} {:<6} {:<26} {:<16} {:<14} {:<10} {:>6} {:>6} {:>6} {:>4}",
            if p.is_ally { "ally" } else { "enemy" },
            p.party.map_or(String::new(), |n| format!("P{n}")),
            format!("{}{}", if p.is_me { "* " } else { "" }, name),
            rank,
            peak,
            wg,
            kd,
            hs,
            acs,
            p.level.map_or("-".into(), |l| l.to_string()),
        );
    }
    Ok(())
}

async fn profile() -> anyhow::Result<()> {
    let (_status, clients) = watcher::spawn();
    let mut wait = clients.clone();
    tokio::time::timeout(Duration::from_secs(20), async {
        while wait.borrow().is_none() {
            wait.changed().await.ok();
        }
    })
    .await
    .map_err(|_| anyhow::anyhow!("could not connect to Valorant"))?;
    let me = clients.borrow().as_ref().unwrap().remote.puuid().to_string();
    let (tracker, _live) = LiveTracker::new(clients);
    let started = std::time::Instant::now();
    let p = tracker.profile(&me).await.map_err(anyhow::Error::msg)?;
    println!("Loaded in {:.1}s: level {:?}, card {}", started.elapsed().as_secs_f32(), p.account_level, p.player_card.is_some());
    println!("Rank {} {} RR | peak {} ({:?}) | act {}/{}", ranks::tier_name(p.rank.tier), p.rank.rr, ranks::tier_name(p.rank.peak_tier), p.rank.peak_act, p.rank.wins, p.rank.games);
    if let Some(s) = &p.summary {
        println!("Last {}: K/D {:.2} HS {:?} ACS {:?} W {}", s.matches, s.kd, s.hs_pct.map(|v| v.round()), s.acs.map(|v| v.round()), s.wins);
    }
    println!("Agents: {}", p.agents.iter().map(|a| format!("{}x{}", &a.agent_id[..8], a.matches)).collect::<Vec<_>>().join(", "));
    for m in &p.matches {
        println!("  {:5} {:>2}-{:<2} {:>2}/{:>2}/{:>2} ACS {:>4} RR {:>4} map {}", m.result, m.rounds_won, m.rounds_lost, m.kills, m.deaths, m.assists,
            m.acs.map_or("-".into(), |v| format!("{v:.0}")), m.rr_change.map_or("-".into(), |v| format!("{v:+}")),
            m.map_id.as_deref().map(short_map).unwrap_or("-"));
    }
    for a in p.acts.iter().take(5) {
        println!("  act {:<8} {:<12} peak {:<12} {}/{}", a.label.as_deref().unwrap_or("?"), ranks::tier_name(a.tier), ranks::tier_name(a.peak_tier), a.wins, a.games);
    }
    Ok(())
}

async fn sync() -> anyhow::Result<()> {
    use valorant_tracker_lib::{saver::Saver, storage::Store};
    let store = std::sync::Arc::new(Store::open(&Store::default_dir())?);
    println!("Data folder: {}", store.dir().display());
    let (status, clients) = watcher::spawn();
    let (saver, handles) = Saver::new(store.clone(), clients, status);
    tokio::spawn(saver.run());
    let mut st = handles.status.clone();
    let started = std::time::Instant::now();
    let mut seen_syncing = false;
    let mut last_print = (usize::MAX, None);
    loop {
        let s = st.borrow_and_update().clone();
        if (s.saved, s.progress) != last_print {
            println!("saved={} progress={:?} syncing={} error={:?}", s.saved, s.progress, s.syncing, s.error);
            last_print = (s.saved, s.progress);
        }
        seen_syncing |= s.syncing;
        if seen_syncing && !s.syncing {
            println!("Done in {:.1}s", started.elapsed().as_secs_f32());
            if let Some(e) = s.error { println!("Last error: {e}"); }
            break;
        }
        if tokio::time::timeout(Duration::from_secs(300), st.changed()).await.is_err() {
            anyhow::bail!("timed out");
        }
    }
    Ok(())
}
