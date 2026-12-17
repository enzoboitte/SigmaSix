use sigma_yaml::Node;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io,
    path::Path,
};

pub(crate) fn invalid(s: impl ToString) -> io::Error
{
    io::Error::new(io::ErrorKind::InvalidData, s.to_string())
}

#[derive(Debug)]
pub struct Team
{
    pub name:   String,
    pub spawns: Vec<(f32, f32)>,
}
#[derive(Debug)]
pub struct Rules
{
    pub teams:        Vec<Team>,
    pub restart:      u64,
    pub rounds:       u64,
    pub intermission: u64,
    pub duration:     u64,
    pub min:          usize,
    pub max:          usize,
    pub fast_at:      usize,
    pub delay:        u64,
    pub fast_delay:   u64,
    pub waiting:      String,
    pub starting:     String,
    pub playing:      String,
    pub finished:     String,
}

pub(crate) struct Zone
{
    pub index:   usize,
    pub x:       f64,
    pub y:       f64,
    pub radius:  f64,
    pub seconds: u64,
}

/// Immutable, validated server graph. Editor positions and captions are ignored.
pub struct Blueprint
{
    pub(crate) rules:  Rules,
    pub(crate) nodes:  Vec<Node>,
    pub(crate) edges:  Vec<Vec<(Option<bool>, usize)>>,
    pub(crate) events: HashMap<String, Vec<usize>>,
    pub(crate) zones:  Vec<Zone>,
    pub(crate) vars:   BTreeMap<String, String>,
    pub(crate) layout: String,
    pub(crate) screen: String,
    pub(crate) labels: BTreeMap<String, String>,
}

fn text<'a>(n: &'a Node, k: &str) -> io::Result<&'a str>
{
    let s = n[k].raw();
    if s.trim().is_empty()
    {
        return Err(invalid(format!("missing or empty {k}")));
    }
    Ok(s)
}
fn number(n: &Node, k: &str) -> io::Result<f64>
{
    let v = n[k].as_double_or(f64::NAN);
    if !v.is_finite()
    {
        return Err(invalid(format!("invalid number: {k}")));
    }
    Ok(v)
}
fn int(n: &Node, k: &str, min: u64, max: u64) -> io::Result<u64>
{
    n[k].raw()
        .parse::<u64>()
        .ok()
        .filter(|v| (min..=max).contains(v))
        .ok_or_else(|| invalid(format!("{k} must be in {min}..={max}")))
}
fn list<'a>(n: &'a Node, k: &str, max: usize) -> io::Result<&'a [Node]>
{
    if !n[k].is_sequence() || n[k].size() > max
    {
        return Err(invalid(format!("expected {k} list, maximum {max}")));
    }
    Ok(n[k].items())
}
fn unique(map: &mut BTreeMap<String, String>, key: &str, val: &Node) -> io::Result<()>
{
    if !val.is_scalar() || map.insert(key.into(), val.as_string()).is_some()
    {
        return Err(invalid(format!("invalid or duplicate value for {key}")));
    }
    Ok(())
}
const METRICS: &[&str] = &[
    "kills",
    "deaths",
    "score",
    "players",
    "playersAlive",
    "roundTime",
    "days",
    "remaining",
    "state",
    "player",
    "winner",
    "round",
    "rounds",
    "wins",
    "team",
    "teamScore",
    "teamWins",
    "teamsAlive",
];

impl Blueprint
{
    pub fn rules(&self) -> &Rules
    {
        &self.rules
    }
    pub fn load(path: impl AsRef<Path>) -> io::Result<Self>
    {
        let path = path.as_ref();
        let mut bp = Self::compile(sigma_yaml::load_file(path).map_err(invalid)?)?;
        if !bp.screen.is_empty() && bp.layout.is_empty()
        {
            for root in [
                path.parent().unwrap_or(Path::new(".")),
                Path::new("assets/ui"),
            ]
            {
                let file = root.join(&bp.screen);
                if file != path && file.is_file()
                {
                    bp.layout = std::fs::read_to_string(file)?;
                    break;
                }
            }
        }
        Ok(bp)
    }
    pub fn parse(source: &str) -> io::Result<Self>
    {
        Self::compile(sigma_yaml::parse(source).map_err(invalid)?)
    }
    fn compile(root: Node) -> io::Result<Self>
    {
        int(&root, "version", 1, 1)?;
        text(&root, "name")?;
        let r = &root["rules"];
        let min = int(r, "min", 1, 64)?;
        let max = int(r, "max", min, 64)?;
        let delay = int(r, "delay", 0, 9999)?;
        let states = ["waiting", "starting", "playing", "finished"].map(|k| r[k].raw());
        if states.iter().any(|s| s.trim().is_empty())
            || states.into_iter().collect::<HashSet<_>>().len() != 4
        {
            return Err(invalid("expected four distinct states under rules"));
        }
        let mut teams = Vec::<Team>::new();
        if r.has("teams")
        {
            let entries = list(r, "teams", max as usize)?;
            if entries.len() == 1
            {
                return Err(invalid("at least two teams required"));
            }
            for entry in entries
            {
                let name = text(entry, "name")?.trim().to_owned();
                if name.len() > 64 || teams.iter().any(|t| t.name == name)
                {
                    return Err(invalid("invalid or duplicate team name"));
                }
                let mut spawns = vec![];
                for point in list(entry, "spawns", 64)?
                {
                    let (x, y) = (number(point, "x")?, number(point, "y")?);
                    if x.abs() > 1e7 || y.abs() > 1e7
                    {
                        return Err(invalid("invalid team spawn"));
                    }
                    spawns.push((x as f32, y as f32));
                }
                if spawns.is_empty()
                {
                    return Err(invalid("team needs a spawn point"));
                }
                teams.push(Team { name, spawns });
            }
        }
        let rules = Rules {
            restart: if r.has("restart")
            {
                int(r, "restart", 1, 9999)?
            }
            else
            {
                10
            },
            teams,
            rounds: if r.has("rounds")
            {
                int(r, "rounds", 1, 999)?
            }
            else
            {
                1
            },
            intermission: if r.has("intermission")
            {
                int(r, "intermission", 1, 9999)?
            }
            else
            {
                5
            },
            duration: if r.has("duration")
            {
                int(r, "duration", 0, 9999)?
            }
            else
            {
                0
            },
            min: min as usize,
            max: max as usize,
            delay,
            fast_at: int(r, "fastAt", min, max)? as usize,
            fast_delay: int(r, "fastDelay", 0, delay)?,
            waiting: states[0].into(),
            starting: states[1].into(),
            playing: states[2].into(),
            finished: states[3].into(),
        };
        let nodes = list(&root, "nodes", 200)?.to_vec();
        let mut bp = Self {
            rules,
            edges: vec![vec![]; nodes.len()],
            nodes,
            events: HashMap::new(),
            zones: vec![],
            vars: BTreeMap::new(),
            labels: BTreeMap::new(),
            screen: String::new(),
            layout: String::new(),
        };
        if root.has("variables")
        {
            for v in list(&root, "variables", 1024)?
            {
                let key = text(v, "name")?;
                if METRICS.contains(&key)
                    || !key.bytes().enumerate().all(|(i, b)| {
                        b == b'_' || b.is_ascii_alphabetic() || i > 0 && b.is_ascii_digit()
                    })
                {
                    return Err(invalid(format!("invalid variable {key}")));
                }
                unique(&mut bp.vars, key, &v["value"])?;
            }
        }
        if root.has("ui")
        {
            bp.screen = text(&root["ui"], "file")?.into();
            if bp.screen.contains(['/', '\\', ':'])
                || !(bp.screen.ends_with(".yml") || bp.screen.ends_with(".yaml"))
            {
                return Err(invalid("invalid UI filename"));
            }
            bp.layout = root["ui"]["source"].as_string();
            for label in list(&root["ui"], "labels", 4096)?
            {
                unique(&mut bp.labels, text(label, "id")?, &label["text"])?;
            }
        }
        let mut ids = HashMap::new();
        let mut end = false;
        for (i, n) in bp.nodes.iter().enumerate()
        {
            let id = text(n, "id")?;
            if ids.insert(id, i).is_some()
            {
                return Err(invalid(format!("duplicate node {id}")));
            }
            let result = match text(n, "type")?
            {
                "start" =>
                {
                    bp.events.entry("start".into()).or_default().push(i);
                    Ok(())
                }
                "end" =>
                {
                    end = true;
                    Ok(())
                }
                "event" => match text(n, "event")?
                {
                    "zone" =>
                    {
                        let z = &n["zone"];
                        let radius = number(z, "radius")?;
                        if radius <= 0.0
                        {
                            return Err(invalid(format!("{id}: invalid radius")));
                        }
                        bp.zones.push(Zone {
                            index: i,
                            x: number(z, "x")?,
                            y: number(z, "y")?,
                            radius,
                            seconds: int(z, "seconds", 1, 9999)?,
                        });
                        Ok(())
                    }
                    ev @ ("join" | "leave" | "countdown" | "kill" | "death" | "survivor"
                    | "teamSurvivor" | "tick" | "state" | "roundStart" | "roundEnd") =>
                    {
                        bp.events.entry(ev.into()).or_default().push(i);
                        Ok(())
                    }
                    ev => Err(invalid(format!("unknown event {ev}"))),
                },
                "condition" => bp.condition(&n["condition"]),
                "action" =>
                {
                    let actions = list(n, "actions", 20)?;
                    if actions.is_empty()
                    {
                        return Err(invalid(format!("{id}: no actions")));
                    }
                    actions.iter().try_for_each(|a| bp.action(a))
                }
                kind => Err(invalid(format!("unknown type {kind}"))),
            };
            result.map_err(|e| invalid(format!("{id}: {e}")))?;
        }
        if !end || !bp.events.contains_key("start")
        {
            return Err(invalid("start and end required"));
        }
        for e in list(&root, "edges", 500)?
        {
            let resolve = |key: &str| {
                ids.get(e[key].raw())
                    .copied()
                    .ok_or_else(|| invalid(format!("unknown edge {key}")))
            };
            let from = resolve("from")?;
            let to = resolve("to")?;
            let label = if e["label"].is_null()
            {
                None
            }
            else
            {
                Some(e["label"].raw().parse::<bool>().map_err(invalid)?)
            };
            let kind = bp.nodes[from]["type"].raw();
            if from == to
                || kind == "end"
                || (kind == "condition") != label.is_some()
                || matches!(bp.nodes[to]["type"].raw(), "event" | "start")
                || bp.edges[from].contains(&(label, to))
            {
                return Err(invalid(format!(
                    "invalid edge {} -> {}",
                    e["from"].raw(),
                    e["to"].raw()
                )));
            }
            bp.edges[from].push((label, to));
        }
        Ok(bp)
    }
    fn variable(&self, n: &Node) -> io::Result<()>
    {
        let name = text(n, "variable")?;
        if !self.vars.contains_key(name)
        {
            return Err(invalid(format!("unknown variable {name}")));
        }
        Ok(())
    }
    fn condition(&self, c: &Node) -> io::Result<()>
    {
        match text(c, "metric")?
        {
            "variable" => self.variable(c)?,
            "killsEvery" =>
            {
                int(c, "every", 1, 9999)?;
            }
            "state" =>
            {
                text(c, "state")?;
            }
            "round" | "rounds" | "wins" | "teamScore" | "teamWins" | "teamsAlive" => (),
            k if METRICS[..8].contains(&k) => (),
            k => return Err(invalid(format!("unknown metric {k}"))),
        }
        for key in ["min", "max"]
        {
            if !c[key].is_null()
            {
                number(c, key)?;
            }
        }
        if c["min"].as_double_or(f64::NEG_INFINITY) > c["max"].as_double_or(f64::INFINITY)
        {
            return Err(invalid("inverted bounds"));
        }
        if c.has("tests")
        {
            if !matches!(c["mode"].raw(), "all" | "any")
            {
                return Err(invalid("expected all or any"));
            }
            for test in list(c, "tests", 512)?
            {
                let k = text(test, "key")?;
                if !(METRICS.contains(&k) || self.vars.contains_key(k))
                    || !matches!(test["op"].raw(), "=" | "≠" | "≥" | ">" | "≤" | "<")
                    || !test["value"].is_scalar()
                {
                    return Err(invalid("invalid comparison"));
                }
            }
        }
        Ok(())
    }
    fn action(&self, a: &Node) -> io::Result<()>
    {
        let kind = text(a, "type")?;
        match kind
        {
            "setVariable" | "addVariable" =>
            {
                self.variable(a)?;
                if !a["value"].is_scalar()
                {
                    return Err(invalid("expected scalar value"));
                }
                if kind == "addVariable"
                {
                    number(a, "value")?;
                }
            }
            "setGameState" =>
            {
                text(a, "state")?;
            }
            "broadcastMessage" => (),
            "advanceDay" | "wait" =>
            {
                int(a, "amount", 1, 9999)?;
            }
            "killPlayer" | "eliminatePlayer" | "revivePlayer" | "healPlayer" | "damagePlayer"
            | "addScore" | "giveItem" | "removeItem" | "showText" | "hideText"
            | "declareWinner" | "teleport" | "lockMovement" | "unlockMovement" =>
            {
                if !matches!(
                    a["target"].raw(),
                    "actor"
                        | "victim"
                        | "all"
                        | "alive"
                        | "dead"
                        | "random"
                        | "leader"
                        | "lastKiller"
                )
                {
                    return Err(invalid("invalid target"));
                }
                match kind
                {
                    "showText" | "hideText" =>
                    {
                        if !self.labels.contains_key(text(a, "element")?)
                        {
                            return Err(invalid("unknown UI label"));
                        }
                    }
                    "declareWinner" | "lockMovement" | "unlockMovement" => (),
                    "teleport" =>
                    {
                        let pts = list(a, "points", 64)?;
                        if pts.is_empty()
                        {
                            return Err(invalid("teleport needs points"));
                        }
                        for point in pts
                        {
                            for key in ["x", "y"]
                            {
                                if number(point, key)?.abs() > 1e7
                                {
                                    return Err(invalid("coordinate out of range"));
                                }
                            }
                        }
                        match text(a, "mode")?
                        {
                            "fixed" | "random" => (),
                            "radius" if (0.0..=1e7).contains(&number(a, "radius")?) => (),
                            _ => return Err(invalid("invalid teleport mode or radius")),
                        }
                    }
                    _ =>
                    {
                        int(a, "amount", 1, 9999)?;
                    }
                }
                if matches!(kind, "giveItem" | "removeItem")
                {
                    text(a, "item")?;
                }
            }
            _ => return Err(invalid(format!("unknown action {kind}"))),
        }
        Ok(())
    }
}
