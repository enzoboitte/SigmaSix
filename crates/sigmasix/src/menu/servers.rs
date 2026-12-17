//! Server list added by hand (Minecraft style), saved in `user/servers.yml`, and their
//! online status asked with `nbnetv2::Pinger` (no connection).

use nbnetv2::{Endpoint, Pinger};
use sigma_yaml::Node;

use crate::net::{DEFAULT_PORT, PROTOCOL};

const FILE: &str = "user/servers.yml";
/// Seconds between two pings of the list.
const PING_EVERY: f64 = 5.0;
/// No answer after this delay: offline.
const TIMEOUT: f64 = 2.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Status
{
    Unknown,
    Online
    {
        players: u32,
        max:     u32,
        ms:      u32,
    },
    Offline,
}

pub struct Server
{
    pub name:     String,
    pub address:  String,
    pub endpoint: Endpoint,
    pub status:   Status,
    sent:         f64,
    got:          f64,
}

/// `ip` or `ip:port` (IPv4, `localhost` accepted); port 7777 by default.
pub fn parse_address(text: &str) -> Result<Endpoint, String>
{
    let text         = text.trim();
    let (ip, port)   = match text.rsplit_once(':')
    {
        Some((ip, port)) => (ip, port.parse().map_err(|_| format!("PORT INVALIDE : {port}"))?),
        None => (text, DEFAULT_PORT),
    };
    let ip = if ip.eq_ignore_ascii_case("localhost")
    { "127.0.0.1" }
    else
    { ip };
    Endpoint::from_ipv4(ip, port).map_err(|_| format!("ADRESSE IPV4 INVALIDE : {ip}"))
}

pub struct Servers
{
    pub list: Vec<Server>,
    pinger:   Option<Pinger>,
    last:     f64,
}

impl Servers
{
    pub fn load() -> Self
    {
        let mut s = Self
        {
            list:   Vec::new(),
            pinger: Pinger::new(PROTOCOL).map_err(|e| eprintln!("[menu] pinger: {e}")).ok(),
            last:   f64::NEG_INFINITY,
        };
        if let Ok(doc) = sigma_yaml::load_file(FILE)
        {
            for n in doc.get("Servers").items()
            {
                let _ = s.add(&n.get("Name").as_string(), &n.get("Address").as_string());
            }
        }
        s
    }

    fn save(&self)
    {
        let mut list = Node::sequence();
        for sv in &self.list
        {
            let mut n = Node::map();
            *n.entry("Name") = sv.name.as_str().into();
            *n.entry("Address") = sv.address.as_str().into();
            list.push(n);
        }
        let mut doc = Node::map();
        *doc.entry("Servers") = list;
        if let Err(e) = std::fs::create_dir_all("user").map_err(|e| e.to_string())
            .and_then(|_| sigma_yaml::save_file(FILE, &doc, false))
        { eprintln!("[menu] {e}"); }
    }

    /// Adds a server and saves the list; the error is shown to the player.
    pub fn add(&mut self, name: &str, address: &str) -> Result<(), String>
    {
        let endpoint = parse_address(address)?;
        let name     = name.trim();
        self.list.push(Server
        {
            name: if name.is_empty() { "SERVEUR".into() } else { name.to_uppercase() },
            address: address.trim().to_string(),
            endpoint,
            status: Status::Unknown,
            sent: 0.0,
            got: 0.0,
        });
        self.save();
        self.last = f64::NEG_INFINITY; // ping the new one right away
        Ok(())
    }

    pub fn remove(&mut self, i: usize)
    {
        if i < self.list.len()
        {
            self.list.remove(i);
            self.save();
        }
    }

    pub fn refresh(&mut self)
    {
        for s in &mut self.list
        { s.status = Status::Unknown; }
        self.last = f64::NEG_INFINITY;
    }

    /// Call every frame while the list is shown: pings every few seconds and reads answers.
    pub fn update(&mut self, now: f64)
    {
        let Some(pinger) = &mut self.pinger
        else
        { return; };
        if now - self.last >= PING_EVERY
        {
            self.last = now;
            for (i, s) in self.list.iter_mut().enumerate()
            {
                s.sent = now;
                let _ = pinger.ping(s.endpoint, i as u32);
            }
        }
        for pong in pinger.poll()
        {
            // The token is the row index; the endpoint check drops answers to a removed row.
            if let Some(s) = self.list.get_mut(pong.token as usize).filter(|s| s.endpoint == pong.server)
            {
                s.got = now;
                s.status = Status::Online
                {
                    players: pong.players,
                    max:     pong.max_players,
                    ms:      ((now - s.sent) * 1000.0) as u32,
                };
            }
        }
        for s in &mut self.list
        {
            // No answer to the last ping (even if it was online before).
            if s.sent > 0.0 && s.got < s.sent && now - s.sent > TIMEOUT
            { s.status = Status::Offline; }
        }
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn parses_addresses()
    {
        assert_eq!(parse_address("10.0.0.2").unwrap(), Endpoint::new([10, 0, 0, 2], DEFAULT_PORT));
        assert_eq!(parse_address(" localhost:9000 ").unwrap(), Endpoint::new([127, 0, 0, 1], 9000));
        assert!(parse_address("monserveur.fr").is_err());
        assert!(parse_address("1.2.3.4:abc").is_err());
        assert!(parse_address("1.2.3.4:70000").is_err());
    }
}
