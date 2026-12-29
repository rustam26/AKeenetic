//! Маршрутизация через VPN: что сейчас на роутере для интерфейса и какие команды приведут его к выбранному.
//!
//! Программа отвечает за всё, что идёт через выбранный интерфейс: статические маршруты `ip route … IF`
//! и списки доменов, привязанные к нему в `dns-proxy`. Свои списки она называет `iplist-<k>`.

use crate::plan::interface_blocks;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::net::Ipv4Addr;

pub const LIST_LIMIT: usize = 300;
pub const PART: usize = 500;
pub const BATCH: usize = 100;
const PREFIX: &str = "iplist-";
/// Список доменов функции «Мои добавления» — «Маршрутизация» его не трогает.
pub const MY_LIST: &str = "akeenetic-my";

/// IPv4-сеть, всегда приведённая к адресу сети.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Net {
    pub ip: Ipv4Addr,
    pub len: u8,
}

impl Net {
    pub fn new(ip: Ipv4Addr, len: u8) -> Net {
        let mask = if len == 0 {
            0
        } else {
            u32::MAX << (32 - len as u32)
        };
        Net {
            ip: Ipv4Addr::from(u32::from(ip) & mask),
            len,
        }
    }

    /// «a.b.c.d/len» или «a.b.c.d».
    pub fn parse(s: &str) -> Option<Net> {
        let (ip, len) = s.trim().split_once('/').unwrap_or((s.trim(), "32"));
        let len: u8 = len.parse().ok().filter(|l| *l <= 32)?;
        Some(Net::new(ip.parse().ok()?, len))
    }

    fn from_mask(ip: Ipv4Addr, mask: Ipv4Addr) -> Option<Net> {
        let m = u32::from(mask);
        (m.leading_ones() == m.count_ones()).then(|| Net::new(ip, m.count_ones() as u8))
    }

    fn mask(&self) -> Ipv4Addr {
        Ipv4Addr::from(if self.len == 0 {
            0
        } else {
            u32::MAX << (32 - self.len as u32)
        })
    }

    /// Как сеть пишется в команде роутера: узел без маски, сеть с маской.
    pub fn cli(&self) -> String {
        if self.len == 32 {
            self.ip.to_string()
        } else {
            format!("{} {}", self.ip, self.mask())
        }
    }
}

impl fmt::Display for Net {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}/{}", self.ip, self.len)
    }
}

/// Убирает подсети, вложенные в другие, и склеивает соседние половинки в одну.
pub fn collapse(nets: Vec<Net>) -> Vec<Net> {
    let mut v: Vec<Net> = nets;
    v.sort();
    v.dedup();
    loop {
        // вложенные: после сортировки родитель стоит перед детьми
        let mut kept: Vec<Net> = Vec::new();
        for n in v {
            let inside = kept
                .last()
                .is_some_and(|p| p.len <= n.len && Net::new(n.ip, p.len) == *p);
            if !inside {
                kept.push(n);
            }
        }
        // соседние половинки
        let mut merged: Vec<Net> = Vec::new();
        let mut changed = false;
        let mut i = 0;
        while i < kept.len() {
            let a = kept[i];
            if let Some(b) = kept.get(i + 1)
                && a.len == b.len
                && a.len > 0
            {
                let parent = Net::new(a.ip, a.len - 1);
                if parent.ip == a.ip
                    && u32::from(b.ip) == u32::from(a.ip) + (1u32 << (32 - a.len as u32))
                {
                    merged.push(parent);
                    changed = true;
                    i += 2;
                    continue;
                }
            }
            merged.push(a);
            i += 1;
        }
        merged.sort();
        v = merged;
        if !changed {
            return v;
        }
    }
}

/// Что сейчас на роутере для интерфейса.
#[derive(Default, Debug)]
pub struct Current {
    /// Статические маршруты через интерфейс.
    pub routes: BTreeSet<Net>,
    /// Списки доменов, привязанные к интерфейсу в dns-proxy.
    pub lists: BTreeMap<String, BTreeSet<String>>,
    /// Имена всех списков доменов на роутере (чтобы не занять чужое имя).
    pub groups: BTreeSet<String>,
    pub unbound_my_domains: BTreeSet<String>,
    other_bindings: BTreeMap<String, BTreeSet<String>>,
    /// DNS-серверы роутера (`ip name-server` без привязки к интерфейсу).
    pub dns: Vec<Ipv4Addr>,
}

impl Current {
    fn check_binding(&self, name: &str) -> Result<(), String> {
        if let Some(others) = self.other_bindings.get(name) {
            let interfaces = others.iter().cloned().collect::<Vec<_>>().join(", ");
            return Err(tr_fmt!(
                "Список {name} используется другим подключением ({interfaces}). Изменения остановлены.",
                "Another connection ({interfaces}) uses list {name}. Changes stopped."
            ));
        }
        Ok(())
    }
    pub fn check_my_binding(&self) -> Result<(), String> {
        self.check_binding(MY_LIST)
    }
    pub fn check_bindings(&self) -> Result<(), String> {
        for name in self.lists.keys() {
            self.check_binding(name)?;
        }
        Ok(())
    }
}

fn ipv4(s: &str) -> Option<Ipv4Addr> {
    s.parse().ok()
}

pub fn current(config: &[String], ifname: &str) -> Current {
    let mut cur = Current::default();
    let mut all: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut bound = BTreeSet::new();
    let mut group: Option<String> = None;
    let mut in_dns_proxy = false;
    for line in config {
        let t: Vec<&str> = line.split_whitespace().collect();
        if !line.starts_with(' ') {
            group = None;
            in_dns_proxy = line.trim() == "dns-proxy";
        }
        match t.as_slice() {
            ["ip", "route", dest, rest @ ..] if !line.starts_with(' ') => {
                // ip route <сеть> [<маска>] <интерфейс> [auto]
                let (net, iface) = match rest {
                    [mask, iface, ..] if ipv4(mask).is_some() => (
                        ipv4(dest).and_then(|ip| Net::from_mask(ip, ipv4(mask)?)),
                        *iface,
                    ),
                    [iface, ..] => (ipv4(dest).map(|ip| Net::new(ip, 32)), *iface),
                    [] => (None, ""),
                };
                if iface == ifname
                    && let Some(net) = net
                {
                    cur.routes.insert(net);
                }
            }
            ["ip", "name-server", addr, rest @ ..]
                if !line.starts_with(' ') && !rest.contains(&"on") =>
            {
                if let Some(ip) = ipv4(addr.split(':').next().unwrap_or(""))
                    && !cur.dns.contains(&ip)
                {
                    cur.dns.push(ip);
                }
            }
            ["object-group", "fqdn", name] => {
                all.entry(name.to_string()).or_default();
                group = Some(name.to_string());
            }
            ["include", domain] if group.is_some() => {
                all.get_mut(group.as_ref().unwrap())
                    .unwrap()
                    .insert(domain.to_lowercase());
            }
            ["route", "object-group", name, iface, ..] if in_dns_proxy => {
                if *iface == ifname {
                    bound.insert(name.to_string());
                } else {
                    cur.other_bindings
                        .entry(name.to_string())
                        .or_default()
                        .insert(iface.to_string());
                }
            }
            _ => {}
        }
    }
    cur.groups = all.keys().cloned().collect();
    if !bound.contains(MY_LIST) {
        cur.unbound_my_domains = all.remove(MY_LIST).unwrap_or_default();
    }
    cur.lists = all.into_iter().filter(|(n, _)| bound.contains(n)).collect();
    cur
}

/// Приоритеты подключений: провайдер должен быть выше VPN, иначе через VPN пойдёт всё.
#[derive(Serialize, Debug)]
pub struct Policy {
    pub vpn: Option<u32>,
    pub isp: Option<(String, u32)>,
    pub ok: bool,
}

fn is_tunnel(name: &str) -> bool {
    [
        "Wireguard",
        "OpenVPN",
        "Proxy",
        "IPsec",
        "SSTP",
        "PPTP",
        "L2TP",
    ]
    .iter()
    .any(|p| name.starts_with(p))
}

pub fn policy(config: &[String], ifname: &str) -> Policy {
    let global = |body: &[String]| {
        body.iter().find_map(|l| {
            l.strip_prefix("    ip global ")
                .and_then(|n| n.trim().parse::<u32>().ok())
        })
    };
    let blocks = interface_blocks(config);
    let vpn = blocks.get(ifname).and_then(|b| global(b));
    let isp = blocks
        .iter()
        .filter(|(n, _)| n.as_str() != ifname && !is_tunnel(n))
        .filter_map(|(n, b)| global(b).map(|g| (n.clone(), g)))
        .max_by_key(|(_, g)| *g);
    let ok = match (vpn, &isp) {
        (None, _) => true,
        (Some(v), Some((_, i))) => *i > v,
        (Some(_), None) => false,
    };
    Policy { vpn, isp, ok }
}

/// Пачка команд для одного запроса к роутеру.
#[derive(Debug, Clone)]
pub struct Batch {
    pub stage: String,
    /// После этой пачки стоит проверить, как быстро отвечает роутер.
    pub checkpoint: bool,
    pub cmds: Vec<String>,
}

#[derive(Serialize, Debug, Default, PartialEq)]
pub struct Counts {
    pub now: usize,
    pub add: usize,
    pub del: usize,
    pub total: usize,
}

#[derive(Serialize, Debug, Default)]
pub struct Summary {
    pub domains: Counts,
    pub lists: usize,
    pub routes: Counts,
    pub dns: Counts,
}

fn list_number(name: &str) -> Option<u32> {
    name.strip_prefix(PREFIX)?.parse().ok()
}

fn batches(stage: &str, cmds: Vec<String>, checkpoint_last: bool) -> Vec<Batch> {
    let n = cmds.len().div_ceil(BATCH);
    cmds.chunks(BATCH)
        .enumerate()
        .map(|(i, c)| Batch {
            stage: stage.to_string(),
            checkpoint: checkpoint_last && i + 1 == n,
            cmds: c.to_vec(),
        })
        .collect()
}

/// Команды, которые приведут интерфейс к выбранным доменам и подсетям.
/// `keep` — маршруты «Моих добавлений»: их не удалять.
pub fn plan_feed(
    cur: &Current,
    ifname: &str,
    feed: &crate::iplist::Feed,
    keep: &BTreeSet<Net>,
) -> (Vec<Batch>, Summary) {
    let partial = !feed.skipped.is_empty();
    let domains = &feed.domains;
    let subnets = &feed.subnets;
    let mut summary = Summary::default();
    let mut out = Vec::new();

    // ---------- домены ----------
    let mut desired: BTreeSet<String> = domains.iter().map(|d| d.to_lowercase()).collect();
    let now: BTreeSet<&String> = cur
        .lists
        .iter()
        .filter(|(n, _)| n.as_str() != MY_LIST)
        .flat_map(|(_, v)| v)
        .collect();
    if partial {
        desired.extend(now.iter().copied().cloned());
    }
    summary.domains = Counts {
        now: now.len(),
        add: desired.iter().filter(|d| !now.contains(d)).count(),
        del: now.iter().filter(|d| !desired.contains(**d)).count(),
        total: desired.len(),
    };

    // Свои списки по номеру; каждый сохраняет домены, которые остаются, — так одна новинка не перестраивает всё.
    let mut own: Vec<(&String, &BTreeSet<String>)> = cur
        .lists
        .iter()
        .filter(|(n, _)| list_number(n).is_some())
        .collect();
    own.sort_by_key(|(n, _)| list_number(n));
    let mut target: Vec<(String, BTreeSet<String>, bool)> = own
        .iter()
        .map(|(n, s)| {
            (
                (*n).clone(),
                s.intersection(&desired).cloned().collect(),
                true,
            )
        })
        .collect();
    let placed: BTreeSet<&String> = target.iter().flat_map(|(_, s, _)| s.iter()).collect();
    let fresh: Vec<String> = desired
        .iter()
        .filter(|d| !placed.contains(d) && !(partial && now.contains(d)))
        .cloned()
        .collect();
    let mut fresh = fresh.into_iter();
    let mut next = 1u32;
    'fill: loop {
        for (_, set, _) in target.iter_mut() {
            while set.len() < LIST_LIMIT {
                match fresh.next() {
                    Some(d) => {
                        set.insert(d);
                    }
                    None => break 'fill,
                }
            }
        }
        // Места нет — новый список со свободным именем.
        while cur.groups.contains(&format!("{PREFIX}{next}"))
            || target
                .iter()
                .any(|(n, _, _)| *n == format!("{PREFIX}{next}"))
        {
            next += 1;
        }
        match fresh.next() {
            Some(d) => target.push((format!("{PREFIX}{next}"), BTreeSet::from([d]), false)),
            None => break,
        }
    }

    let mut update_cmds = Vec::new();
    let mut del_cmds = Vec::new();
    for (name, set, existed) in &target {
        let old = cur.lists.get(name);
        if set.is_empty() && !partial {
            del_cmds.push(format!("dns-proxy no route object-group {name} {ifname}"));
            del_cmds.push(format!("no object-group fqdn {name}"));
            continue;
        }
        if !existed {
            update_cmds.push(format!("object-group fqdn {name}"));
        }
        if let Some(old) = old {
            for d in old.difference(set) {
                update_cmds.push(format!("object-group fqdn {name} no include {d}"));
            }
        }
        for d in set.iter().filter(|d| old.is_none_or(|o| !o.contains(*d))) {
            update_cmds.push(format!("object-group fqdn {name} include {d}"));
        }
        if !existed {
            update_cmds.push(format!("dns-proxy route object-group {name} {ifname} auto"));
        }
    }
    // Чужие списки этого интерфейса (например, сделанные вручную) заменяются своими.
    for name in cur
        .lists
        .keys()
        .filter(|n| !partial && list_number(n).is_none() && n.as_str() != MY_LIST)
    {
        del_cmds.push(format!("dns-proxy no route object-group {name} {ifname}"));
        del_cmds.push(format!("no object-group fqdn {name}"));
    }
    summary.lists = if partial {
        cur.lists
            .keys()
            .filter(|name| name.as_str() != MY_LIST)
            .count()
            + target.iter().filter(|(_, _, existed)| !existed).count()
    } else {
        target.iter().filter(|(_, s, _)| !s.is_empty()).count()
    };
    update_cmds.extend(del_cmds);
    out.extend(batches(tr!("Домены", "Domains"), update_cmds, false));

    // ---------- маршруты ----------
    let dns: BTreeSet<Net> = cur.dns.iter().map(|ip| Net::new(*ip, 32)).collect();
    let want: BTreeSet<Net> = subnets
        .iter()
        .filter_map(|s| Net::parse(s))
        .chain(dns.iter().copied())
        .chain(keep.iter().copied())
        .collect();
    let add: Vec<Net> = want.difference(&cur.routes).copied().collect();
    let del: Vec<Net> = cur.routes.difference(&want).copied().collect();
    summary.routes = Counts {
        now: cur.routes.len(),
        add: add.len(),
        del: del.len(),
        total: want.len(),
    };
    let dns_add: Vec<&Net> = add.iter().filter(|n| dns.contains(n)).collect();
    summary.dns = Counts {
        now: dns.len() - dns_add.len(),
        add: dns_add.len(),
        del: 0,
        total: dns.len(),
    };
    out.extend(batches(
        "DNS",
        dns_add
            .iter()
            .map(|n| format!("ip route {} {ifname} auto", n.cli()))
            .collect(),
        false,
    ));

    // Сначала удаления, потом добавления — маршрутов не становится больше, чем в итоге.
    let ops: Vec<String> = del
        .iter()
        .map(|n| format!("no ip route {} {ifname}", n.cli()))
        .chain(
            add.iter()
                .filter(|n| !dns.contains(n))
                .map(|n| format!("ip route {} {ifname} auto", n.cli())),
        )
        .collect();
    let parts = ops.len().div_ceil(PART);
    for (i, part) in ops.chunks(PART).enumerate() {
        out.extend(batches(
            &tr_fmt!(
                "Подсети · часть {} из {parts}",
                "Subnets · part {} of {parts}",
                i + 1
            ),
            part.to_vec(),
            true,
        ));
    }

    if !out.is_empty() {
        out.push(Batch {
            stage: tr!("Сохранение", "Saving").into(),
            checkpoint: false,
            cmds: vec!["system configuration save".into()],
        });
    }
    (out, summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: &str = "\
system
!
interface GigabitEthernet0/Vlan4
    description ISP
    ip global 32767
    up
!
interface Wireguard0
    description ExampleVPN
    ip global 16383
    up
!
interface Wireguard1
    ip global 100
    down
!
object-group fqdn domain-list0
    description 1
    include YouTube.com
    include ggpht.com
!
object-group fqdn other-list
    include example.org
!
ip route 192.0.2.98 Wireguard0 auto
ip route 198.18.0.0 255.254.0.0 Wireguard0 auto
ip route 10.0.0.0 255.0.0.0 Wireguard1 auto
ip name-server 8.8.8.8
ip name-server 1.1.1.1:53
ip name-server 1.1.1.1 \"\" on Wireguard0
dns-proxy
    rebind-protect auto
    route object-group domain-list0 Wireguard0 auto
    route object-group other-list Wireguard1 auto
!
";

    fn cfg() -> Vec<String> {
        CONFIG.lines().map(str::to_string).collect()
    }

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    fn plan(
        cur: &Current,
        ifname: &str,
        domains: &[String],
        subnets: &[String],
        keep: &BTreeSet<Net>,
    ) -> (Vec<Batch>, Summary) {
        plan_feed(
            cur,
            ifname,
            &crate::iplist::Feed {
                domains: domains.to_vec(),
                subnets: subnets.to_vec(),
                skipped: vec![],
            },
            keep,
        )
    }

    fn all_cmds(b: &[Batch]) -> Vec<String> {
        b.iter().flat_map(|b| b.cmds.clone()).collect()
    }

    #[test]
    fn partial_feed_preserves_manual_and_managed_lists() {
        let mut c = current(&cfg(), "Wireguard0");
        c.lists
            .insert("iplist-1".into(), BTreeSet::from(["kept.example".into()]));
        let feed = crate::iplist::Feed {
            domains: s(&["new.example"]),
            subnets: s(&["192.0.2.0/24"]),
            skipped: s(&["snapchat-com"]),
        };
        let (b, summary) = plan_feed(&c, "Wireguard0", &feed, &BTreeSet::new());
        assert_eq!(summary.domains.del, 0);
        assert_eq!(summary.domains.add, 1);
        assert_eq!(summary.domains.total, 4);
        let cmds = all_cmds(&b);
        assert!(cmds.iter().any(|s| s.ends_with(" include new.example")));
        assert!(!cmds.iter().any(|s| s.contains("snapchat-com")
            || s.contains(" no include ")
            || s.contains("no object-group")
            || s.contains("no route object-group")));
        assert!(cmds.iter().any(|s| s.starts_with("ip route 192.0.2.0")));
    }

    #[test]
    fn reject_shared_lists_before_sync() {
        let cur = current(
            &s(&[
                "object-group fqdn iplist-1",
                "!",
                "dns-proxy",
                "    route object-group iplist-1 Wireguard0 auto",
                "    route object-group iplist-1 Wireguard1 auto",
                "!",
            ]),
            "Wireguard0",
        );
        assert!(cur.check_bindings().is_err());
    }

    #[test]
    fn replace_in_full_list_without_overflow() {
        let mut c = Current::default();
        let mut domains: Vec<_> = (0..300).map(|n| format!("s{n}.example")).collect();
        c.lists
            .insert("iplist-1".into(), domains.iter().cloned().collect());
        domains[1] = "new.example".into();
        let (b, _) = plan(&c, "Wireguard0", &domains, &[], &BTreeSet::new());
        assert!(b[0].cmds[0].contains(" no include "));
        assert!(b[0].cmds[1].ends_with(" include new.example"));
    }

    #[test]
    fn collapse_merges_siblings_and_contained() {
        let n = |x: &str| Net::parse(x).unwrap();
        let out = collapse(vec![
            n("193.33.131.0/24"),
            n("193.33.130.0/24"),
            n("10.1.0.0/16"),
            n("10.0.0.0/8"),
            n("193.33.136.0/24"),
        ]);
        assert_eq!(
            out.iter().map(|x| x.to_string()).collect::<Vec<_>>(),
            ["10.0.0.0/8", "193.33.130.0/23", "193.33.136.0/24"]
        );
    }

    #[test]
    fn current_parses_routes_lists_dns() {
        let c = current(&cfg(), "Wireguard0");
        assert_eq!(
            c.routes.iter().map(|n| n.to_string()).collect::<Vec<_>>(),
            ["192.0.2.98/32", "198.18.0.0/15"]
        );
        assert_eq!(c.lists.keys().collect::<Vec<_>>(), ["domain-list0"]);
        assert!(c.lists["domain-list0"].contains("youtube.com"));
        assert_eq!(c.groups.len(), 2);
        assert_eq!(
            c.dns,
            [Ipv4Addr::new(8, 8, 8, 8), Ipv4Addr::new(1, 1, 1, 1)]
        );
    }

    #[test]
    fn policy_isp_above_vpn() {
        let p = policy(&cfg(), "Wireguard0");
        assert_eq!(p.vpn, Some(16383));
        assert_eq!(p.isp, Some(("GigabitEthernet0/Vlan4".to_string(), 32767)));
        assert!(p.ok);
    }

    #[test]
    fn plan_keeps_my_routes_and_list() {
        let mut c = current(&cfg(), "Wireguard0");
        c.groups.insert(MY_LIST.into());
        c.lists
            .insert(MY_LIST.into(), BTreeSet::from(["alif.tj".to_string()]));
        c.routes.insert(Net::parse("193.33.130.0/23").unwrap());
        let keep = BTreeSet::from([Net::parse("193.33.130.0/23").unwrap()]);
        let (b, sum) = plan(
            &c,
            "Wireguard0",
            &s(&["youtube.com", "ggpht.com"]),
            &[],
            &keep,
        );
        let cmds = all_cmds(&b);
        assert!(!cmds.iter().any(|x| x.contains(MY_LIST)), "{cmds:?}");
        assert!(!cmds.iter().any(|x| x.contains("193.33.130.0")), "{cmds:?}");
        assert_eq!(sum.domains.now, 2, "домены моих добавлений не считаются");
    }

    #[test]
    fn plan_noop_when_equal() {
        let mut c = current(&cfg(), "Wireguard0");
        c.lists = BTreeMap::from([(
            "iplist-1".to_string(),
            BTreeSet::from(["youtube.com".to_string()]),
        )]);
        let subnets = s(&["192.0.2.98/32", "198.18.0.0/15", "8.8.8.8/32", "1.1.1.1/32"]);
        c.routes = subnets.iter().filter_map(|x| Net::parse(x)).collect();
        let (b, sum) = plan(
            &c,
            "Wireguard0",
            &s(&["youtube.com"]),
            &subnets,
            &BTreeSet::new(),
        );
        assert!(b.is_empty(), "{b:?}");
        assert_eq!(
            (
                sum.domains.add,
                sum.domains.del,
                sum.routes.add,
                sum.routes.del
            ),
            (0, 0, 0, 0)
        );
    }

    #[test]
    fn plan_sticky_one_new_domain() {
        let first: BTreeSet<String> = (0..300).map(|i| format!("a{i:03}.com")).collect();
        let second: BTreeSet<String> = (0..10).map(|i| format!("z{i}.com")).collect();
        let lists = BTreeMap::from([
            ("iplist-1".into(), first.clone()),
            ("iplist-2".into(), second.clone()),
        ]);
        let c = Current {
            groups: lists.keys().cloned().collect(),
            lists,
            ..Default::default()
        };
        let mut want: Vec<String> = first.iter().chain(second.iter()).cloned().collect();
        want.push("b-new.com".into()); // по алфавиту попала бы в середину первого списка
        let (b, _) = plan(&c, "Wireguard0", &want, &[], &BTreeSet::new());
        let cmds = all_cmds(&b);
        assert_eq!(
            cmds,
            [
                "object-group fqdn iplist-2 include b-new.com",
                "system configuration save"
            ]
        );
    }

    #[test]
    fn plan_replaces_foreign_list() {
        let c = current(&cfg(), "Wireguard0");
        let (b, sum) = plan(
            &c,
            "Wireguard0",
            &s(&["youtube.com", "ggpht.com", "chatgpt.com"]),
            &[],
            &BTreeSet::new(),
        );
        let d: Vec<String> = b
            .iter()
            .filter(|b| b.stage == "Домены")
            .flat_map(|b| b.cmds.clone())
            .collect();
        assert_eq!(d[0], "object-group fqdn iplist-1");
        let bind = d
            .iter()
            .position(|x| x == "dns-proxy route object-group iplist-1 Wireguard0 auto")
            .unwrap();
        let unbind = d
            .iter()
            .position(|x| x == "dns-proxy no route object-group domain-list0 Wireguard0")
            .unwrap();
        assert!(
            bind < unbind,
            "сначала новый список, потом удаление старого"
        );
        assert!(d.contains(&"no object-group fqdn domain-list0".to_string()));
        assert!(
            !d.iter().any(|x| x.contains("other-list")),
            "чужой интерфейс не трогаем"
        );
        assert_eq!(
            (
                sum.domains.now,
                sum.domains.add,
                sum.domains.total,
                sum.lists
            ),
            (2, 1, 3, 1)
        );
    }

    #[test]
    fn plan_splits_lists_by_300() {
        let want: Vec<String> = (0..650).map(|i| format!("d{i:03}.com")).collect();
        let (b, sum) = plan(
            &Current::default(),
            "Wireguard0",
            &want,
            &[],
            &BTreeSet::new(),
        );
        let cmds = all_cmds(&b);
        for (name, n) in [("iplist-1", 300), ("iplist-2", 300), ("iplist-3", 50)] {
            assert_eq!(
                cmds.iter()
                    .filter(|c| c.starts_with(&format!("object-group fqdn {name} include")))
                    .count(),
                n,
                "{name}"
            );
        }
        assert_eq!(sum.lists, 3);
        assert!(b.iter().all(|b| b.cmds.len() <= BATCH));
    }

    #[test]
    fn plan_routes_deletes_first_parts_of_500() {
        let c = Current {
            routes: (0..10)
                .map(|i| Net::new(Ipv4Addr::new(10, 0, i, 0), 24))
                .collect(),
            ..Default::default()
        };
        let want: Vec<String> = (0..1200u32)
            .map(|i| format!("{}/32", Ipv4Addr::from(0x2000_0000 + i)))
            .collect();
        let (b, sum) = plan(&c, "Wireguard0", &[], &want, &BTreeSet::new());
        let sub: Vec<&Batch> = b
            .iter()
            .filter(|b| b.stage.starts_with("Подсети"))
            .collect();
        assert!(sub[0].cmds[0].starts_with("no ip route 10.0.0.0 255.255.255.0 Wireguard0"));
        assert_eq!(sub.iter().filter(|b| b.checkpoint).count(), 3);
        assert_eq!(sub.last().unwrap().stage, "Подсети · часть 3 из 3");
        assert_eq!(
            (sum.routes.add, sum.routes.del, sum.routes.total),
            (1200, 10, 1200)
        );
        assert_eq!(b.last().unwrap().cmds, ["system configuration save"]);
    }

    #[test]
    fn plan_host_route_format_and_dns() {
        let c = Current {
            dns: vec![Ipv4Addr::new(9, 9, 9, 9)],
            ..Default::default()
        };
        let (b, sum) = plan(
            &c,
            "Wireguard0",
            &[],
            &s(&["5.6.7.8/32", "5.6.7.0/24"]),
            &BTreeSet::new(),
        );
        let cmds = all_cmds(&b);
        assert!(cmds.contains(&"ip route 9.9.9.9 Wireguard0 auto".to_string()));
        assert!(cmds.contains(&"ip route 5.6.7.8 Wireguard0 auto".to_string()));
        assert!(cmds.contains(&"ip route 5.6.7.0 255.255.255.0 Wireguard0 auto".to_string()));
        assert_eq!(
            b.iter().find(|b| b.stage == "DNS").unwrap().cmds,
            ["ip route 9.9.9.9 Wireguard0 auto"]
        );
        assert_eq!((sum.dns.add, sum.dns.total, sum.routes.total), (1, 1, 3));
    }

    /// Настоящая копия + живой iplist: ROUTING_CFG=<копия> cargo test live_plan -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_plan() {
        let cfg: Vec<String> = std::fs::read_to_string(std::env::var("ROUTING_CFG").unwrap())
            .unwrap()
            .lines()
            .map(str::to_string)
            .collect();
        let groups: Vec<String> = "ai anime discord education hosting jetbrains messengers music news porn socials tools torrent video youtube"
            .split(' ').map(str::to_string).collect();
        let feed = crate::iplist::selection(&groups).unwrap();
        let cur = current(&cfg, "Wireguard0");
        let pol = policy(&cfg, "Wireguard0");
        let (b, sum) = plan_feed(&cur, "Wireguard0", &feed, &BTreeSet::new());
        println!("policy {pol:?}\nsummary {sum:?}\nbatches {}", b.len());
        let mut stages: Vec<(String, usize)> = vec![];
        for x in &b {
            match stages.last_mut() {
                Some((s, n)) if *s == x.stage => *n += x.cmds.len(),
                _ => stages.push((x.stage.clone(), x.cmds.len())),
            }
        }
        println!("{stages:?}");
        for x in b.iter().take(1) {
            println!("first: {:?}", &x.cmds[..3.min(x.cmds.len())]);
        }
        let (b2, _) = plan_feed(&cur, "Wireguard0", &feed, &BTreeSet::new());
        assert_eq!(b.len(), b2.len());
    }
}
