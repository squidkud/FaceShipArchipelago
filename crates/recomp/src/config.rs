//! Per-game recompiler configuration: the handful of addresses where generated code must differ
//! from a straight translation.
//!
//! Plain text, one directive per line, `#` starts a comment, addresses in hex:
//!
//! ```text
//! entry    805bcc60              # also generate a function starting here (a resume point)
//! noreturn 805b5b70              # calls to this never come back: return right after them
//! idle     805bccb8              # this branch is an idle spin: wait for an interrupt instead
//! hook     805b5b70 os_load_context   # route this function to `hle_os_load_context`
//! ```
//!
//! A hooked function is still generated, as `orig_fn_<address>`, so the hook can call it.
//!
//! The addresses are those of the American version of the game; for another region's they are moved
//! as its map says (see `region.rs`).

use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default)]
pub struct Config {
    pub entries: BTreeSet<u32>,
    pub noreturn: BTreeSet<u32>,
    pub idle: BTreeSet<u32>,
    /// Function address → hook name (the runtime function is `hle_<name>`).
    pub hooks: BTreeMap<u32, String>,
}

impl Config {
    pub fn parse(text: &str) -> Result<Config, String> {
        let mut config = Config::default();
        for (number, raw) in text.lines().enumerate() {
            let line = raw.split('#').next().unwrap().trim();
            if line.is_empty() {
                continue;
            }
            let err = |what: &str| format!("line {}: {what}: `{}`", number + 1, raw.trim());
            let mut words = line.split_whitespace();
            let directive = words.next().unwrap();
            let addr = words.next().ok_or_else(|| err("missing address"))?;
            let addr = u32::from_str_radix(addr.trim_start_matches("0x"), 16).map_err(|_| err("bad address"))?;
            match directive {
                "entry" => {
                    config.entries.insert(addr);
                }
                "noreturn" => {
                    config.noreturn.insert(addr);
                }
                "idle" => {
                    config.idle.insert(addr);
                }
                "hook" => {
                    let name = words.next().ok_or_else(|| err("missing hook name"))?;
                    if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                        return Err(err("hook name must be an identifier"));
                    }
                    config.hooks.insert(addr, name.to_string());
                }
                _ => return Err(err("unknown directive")),
            }
            if words.next().is_some() {
                return Err(err("unexpected extra text"));
            }
        }
        Ok(config)
    }

    /// The same for another region's version of the game, where `map` says its addresses are.
    pub fn moved(&self, map: &crate::RegionMap) -> Result<Config, String> {
        let at = |addr: &u32| map.to(*addr).ok_or_else(|| format!("{addr:08x} has no counterpart in {}", map.game));
        Ok(Config {
            entries: self.entries.iter().map(at).collect::<Result<_, _>>()?,
            noreturn: self.noreturn.iter().map(at).collect::<Result<_, _>>()?,
            idle: self.idle.iter().map(at).collect::<Result<_, _>>()?,
            hooks: self.hooks.iter().map(|(addr, name)| Ok((at(addr)?, name.clone()))).collect::<Result<_, String>>()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_directives() {
        let c = Config::parse(
            "# comment\nentry 805bcc60\nnoreturn 0x805b5b70 # trailing\n\nidle 805bccb8\nhook 805b5b70 os_load_context\n",
        )
        .unwrap();
        assert!(c.entries.contains(&0x805b_cc60));
        assert!(c.noreturn.contains(&0x805b_5b70));
        assert!(c.idle.contains(&0x805b_ccb8));
        assert_eq!(c.hooks[&0x805b_5b70], "os_load_context");
    }

    #[test]
    fn rejects_bad_lines() {
        assert!(Config::parse("entry").is_err());
        assert!(Config::parse("entry zz").is_err());
        assert!(Config::parse("hook 80000000").is_err());
        assert!(Config::parse("hook 80000000 bad-name").is_err());
        assert!(Config::parse("frobnicate 80000000").is_err());
        assert!(Config::parse("entry 80000000 extra").is_err());
    }
}
