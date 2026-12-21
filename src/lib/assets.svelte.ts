// Game assets (agent, map and rank names/icons) from valorant-api.com, cached for a day.

type Agent = { uuid: string; displayName: string; displayIconSmall: string; role: { displayName: string } | null };
type GameMap = {
  uuid: string;
  displayName: string;
  mapUrl: string;
  splash: string;
  listViewIcon: string;
  /** Minimap image. */
  displayIcon: string | null;
  xMultiplier: number;
  yMultiplier: number;
  xScalarToAdd: number;
  yScalarToAdd: number;
};
type Weapon = { uuid: string; displayName: string; killStreamIcon: string | null };
type Tier = { tier: number; tierName: string; smallIcon: string | null; color: string | null };

const CACHE_KEY = "vt-assets-v2";
const CACHE_MS = 24 * 60 * 60 * 1000;

class Assets {
  agents = $state<Record<string, Agent>>({});
  maps = $state<Record<string, GameMap>>({});
  tiers = $state<Record<number, Tier>>({});
  weapons = $state<Record<string, Weapon>>({});

  async load() {
    try {
      const cached = JSON.parse(localStorage.getItem(CACHE_KEY) ?? "null");
      if (cached && Date.now() - cached.at < CACHE_MS) {
        this.apply(cached.agents, cached.maps, cached.tiers, cached.weapons);
        return;
      }
    } catch {}
    try {
      const get = (path: string) => fetch(`https://valorant-api.com/v1/${path}`).then((r) => r.json()).then((j) => j.data);
      const [agents, maps, tierSets, weaponsFull] = await Promise.all([
        get("agents?isPlayableCharacter=true"),
        get("maps"),
        get("competitivetiers"),
        get("weapons"),
      ]);
      const tiers = tierSets[tierSets.length - 1].tiers;
      const weapons = weaponsFull.map((w: Weapon) => ({ uuid: w.uuid, displayName: w.displayName, killStreamIcon: w.killStreamIcon }));
      this.apply(agents, maps, tiers, weapons);
      localStorage.setItem(CACHE_KEY, JSON.stringify({ at: Date.now(), agents, maps, tiers, weapons }));
    } catch (e) {
      console.warn("Could not load game assets", e);
    }
  }

  private apply(agents: Agent[], maps: GameMap[], tiers: Tier[], weapons: Weapon[] = []) {
    this.weapons = Object.fromEntries(weapons.map((w) => [w.uuid.toLowerCase(), w]));
    this.agents = Object.fromEntries(agents.map((a) => [a.uuid.toLowerCase(), a]));
    this.maps = Object.fromEntries(maps.map((m) => [m.mapUrl, m]));
    this.tiers = Object.fromEntries(tiers.map((t) => [t.tier, t]));
  }

  agent(id: string | null) {
    return id ? this.agents[id.toLowerCase()] : undefined;
  }

  map(mapUrl: string | null) {
    return mapUrl ? this.maps[mapUrl] : undefined;
  }

  weapon(id: string | null) {
    return id ? this.weapons[id.toLowerCase()] : undefined;
  }

  /** Game coordinates → 0..1 position on the minimap image. */
  toMap(mapUrl: string | null, p: { x: number; y: number }) {
    const m = this.map(mapUrl);
    if (!m || !m.xMultiplier) return null;
    return { x: p.y * m.xMultiplier + m.xScalarToAdd, y: p.x * m.yMultiplier + m.yScalarToAdd };
  }

  tier(tier: number) {
    return this.tiers[tier];
  }

  /** valorant-api colors are RRGGBBAA. */
  tierColor(tier: number) {
    const c = this.tiers[tier]?.color;
    return c ? `#${c.slice(0, 6)}` : "#8b978f";
  }
}

export const assets = new Assets();

const QUEUES: Record<string, string> = {
  competitive: "Competitive",
  unrated: "Unrated",
  swiftplay: "Swiftplay",
  spikerush: "Spike Rush",
  deathmatch: "Deathmatch",
  hurm: "Team Deathmatch",
  ggteam: "Escalation",
  onefa: "Replication",
  premier: "Premier",
  newmap: "New Map",
  snowball: "Snowball Fight",
};

export function queueName(id: string | null) {
  if (!id) return "Custom";
  return QUEUES[id] ?? id.charAt(0).toUpperCase() + id.slice(1);
}

export function titleCase(s: string) {
  return s.charAt(0) + s.slice(1).toLowerCase();
}

const ABILITY_SLOTS: Record<string, string> = {
  Ability1: "Ability (Q)",
  Ability2: "Ability (E)",
  GrenadeAbility: "Ability (C)",
  Ultimate: "Ultimate (X)",
};

/** What killed someone: weapon name, ability slot, spike, fall… */
export function killCause(weapon: string | null, damageType: string, ability: string | null = null) {
  if (weapon) return assets.weapon(weapon)?.displayName ?? "Weapon";
  if (damageType === "Ability") return ABILITY_SLOTS[ability ?? ""] ?? "Ability";
  if (damageType === "Bomb") return "Spike";
  if (damageType === "Melee") return "Knife";
  if (damageType === "Fall") return "Fall damage";
  return damageType;
}

export function roundTime(ms: number) {
  const s = Math.floor(ms / 1000);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}
