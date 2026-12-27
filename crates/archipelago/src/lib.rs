//! The Archipelago client of FaceShip Archipelago.
//!
//! It speaks the [Archipelago network protocol](https://github.com/ArchipelagoMW/Archipelago/blob/main/docs/network%20protocol.md)
//! on its own thread, so the game's frame never waits for the network: the game sends it
//! [`Command`]s (locations checked, the goal, a chat line) and each frame takes the [`Event`]s it
//! has collected (connected, items received, locations checked elsewhere, lines to show).
//!
//! The connection is kept up by itself: when it drops, or the server is not there yet, the thread
//! tries again every few seconds, and everything the game has reported meanwhile is sent again
//! once the slot is connected (the server ignores a location it already knows).

pub mod tracker;
pub use serde_json;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap};
use std::net::TcpStream;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

/// The protocol version this client says it speaks (the server only checks it against its own minimum).
pub const PROTOCOL_VERSION: [u32; 3] = [0, 5, 0];
/// `ClientStatus.CLIENT_GOAL`.
const CLIENT_GOAL: i64 = 30;
/// The port of a server written without one.
const DEFAULT_PORT: u16 = 38281;
/// How long a read waits for the server before the thread looks at the game's commands again.
const READ_TIMEOUT: Duration = Duration::from_millis(50);
/// How long to wait before trying to connect again, after a failure and after a refusal.
const RETRY_AFTER: Duration = Duration::from_secs(5);
const RETRY_AFTER_REFUSAL: Duration = Duration::from_secs(20);

/// Where and as whom to connect.
#[derive(Clone, Debug, Default)]
pub struct Config {
    /// `archipelago.gg:38281`, `localhost`, `ws://host:port` or `wss://host:port`. Without a scheme `wss` is tried first, then `ws`.
    pub server: String,
    /// The slot's name, as in the YAML.
    pub slot: String,
    pub password: String,
    /// The game's name in the multiworld.
    pub game: String,
    /// Tells this installation apart (the server does not need it to be anything in particular).
    pub uuid: String,
    /// The tags of the connection, `AP` and for instance `DeathLink`.
    pub tags: Vec<String>,
}

/// An item the server says this slot has received.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetItem {
    pub item: i64,
    /// Where it was found (a location of `player`'s game).
    pub location: i64,
    /// Who found it (a slot number).
    pub player: i64,
    /// Bit 0: progression, bit 1: useful, bit 2: trap.
    pub flags: i64,
}

impl NetItem {
    pub const PROGRESSION: i64 = 1;
    pub const USEFUL: i64 = 2;
    pub const TRAP: i64 = 4;
}

/// What the thread tells the game.
#[derive(Clone, Debug)]
pub enum Event {
    /// A line about the connection, to log or show ("Connecting to ...").
    Status(String),
    /// The slot is connected.
    Connected {
        slot: i64,
        team: i64,
        /// `(slot number, name)` of every player.
        players: Vec<(i64, String)>,
        /// The locations of this slot the server already has as checked.
        checked: Vec<i64>,
        /// The `slot_data` of the slot (the options the APWorld wants the game to know).
        slot_data: Value,
    },
    /// The server did not accept the slot (`InvalidSlot`, `InvalidPassword`, ...).
    Refused(Vec<String>),
    /// Items received: replaces everything from position `start` on (0 on a fresh connection).
    Items { start: usize, items: Vec<NetItem> },
    /// Locations of this slot checked on the server since (a release, a collect, another client of the slot).
    Checked(Vec<i64>),
    /// A line of the multiworld's chat or item feed, already put into words. `mine` when it is about this slot.
    Print { kind: String, text: String, mine: bool },
    /// An item went from one slot to another and this slot is one of them (a `PrintJSON` of the type `ItemSend`).
    Feed { sent: bool, item: String, other: String, location: String },
    /// What the shelves hold (the answer to a scout of locations of this slot): every item, with its owner's name.
    Scouted(Vec<Scouted>),
    /// The connection is gone (it will be tried again).
    Disconnected(String),
}

/// What a location of this slot holds, as the server tells it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scouted {
    pub location: i64,
    pub item: String,
    /// The slot the item is for, and its name.
    pub player: i64,
    pub player_name: String,
    /// The game of that slot.
    pub game: String,
    /// Bit 0: progression, bit 1: useful, bit 2: trap (see [`NetItem`]).
    pub flags: i64,
    /// The item is for this very slot.
    pub mine: bool,
}

/// What the game tells the thread.
#[derive(Clone, Debug)]
pub enum Command {
    /// These locations are checked.
    Locations(Vec<i64>),
    /// The game is won.
    Goal,
    /// A chat line, or a `!command`.
    Say(String),
    /// Ask what these locations hold (no hint is created).
    Scout(Vec<i64>),
    /// Make hints of these locations (the ones that are not hinted yet): the answer comes as [`Event::Scouted`] too.
    Hint(Vec<i64>),
    /// Close the connection and end the thread.
    Stop,
}

/// The running client: a thread, and the two ends of its channels.
pub struct Client {
    commands: Sender<Command>,
    events: Receiver<Event>,
    thread: Option<JoinHandle<()>>,
}

impl Client {
    /// Starts the thread, which connects as soon as it can.
    pub fn start(config: Config) -> Client {
        // wss needs a crypto provider; without one rustls panics at the first secure connection. (Err: one is already set.)
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let (commands, command_rx) = mpsc::channel();
        let (event_tx, events) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("archipelago".into())
            .spawn(move || run(config, command_rx, event_tx))
            .expect("the archipelago thread starts");
        Client { commands, events, thread: Some(thread) }
    }

    /// Reports locations as checked.
    pub fn locations(&self, ids: &[i64]) {
        if !ids.is_empty() {
            let _ = self.commands.send(Command::Locations(ids.to_vec()));
        }
    }

    /// Reports the game as won.
    pub fn goal(&self) {
        let _ = self.commands.send(Command::Goal);
    }

    /// Asks what the locations hold: the answer comes as [`Event::Scouted`].
    pub fn scout(&self, ids: &[i64]) {
        if !ids.is_empty() {
            let _ = self.commands.send(Command::Scout(ids.to_vec()));
        }
    }

    /// Makes hints of these locations for the players whose items they hold (the server announces the new ones).
    pub fn hint(&self, ids: &[i64]) {
        if !ids.is_empty() {
            let _ = self.commands.send(Command::Hint(ids.to_vec()));
        }
    }

    /// Says something in the multiworld's chat.
    pub fn say(&self, text: &str) {
        let _ = self.commands.send(Command::Say(text.to_string()));
    }

    /// Everything the thread has told since the last call.
    pub fn poll(&self) -> Vec<Event> {
        let mut out = Vec::new();
        while let Ok(event) = self.events.try_recv() {
            out.push(event);
        }
        out
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The names of one game's items and locations, from the data package.
#[derive(Default)]
struct GameNames {
    items: HashMap<i64, String>,
    locations: HashMap<i64, String>,
}

/// What a session knows about the multiworld.
#[derive(Default)]
struct World {
    slot: i64,
    players: HashMap<i64, String>,
    /// The game of each slot.
    games: HashMap<i64, String>,
    names: HashMap<String, GameNames>,
}

/// How a session ended.
enum End {
    Stop,
    Lost(String),
    Refused,
}

type Socket = WebSocket<MaybeTlsStream<TcpStream>>;

/// The URLs to try for what the player wrote as the server.
pub fn candidate_urls(server: &str) -> Vec<String> {
    let server = server.trim().trim_end_matches('/');
    if server.is_empty() {
        return Vec::new();
    }
    let with_port = |rest: &str| {
        let host_part = rest.split('/').next().unwrap_or(rest);
        let has_port = if host_part.starts_with('[') {
            host_part.contains("]:")
        } else {
            host_part.contains(':')
        };
        if has_port { rest.to_string() } else { format!("{rest}:{DEFAULT_PORT}") }
    };
    if let Some(rest) = server.strip_prefix("wss://") {
        vec![format!("wss://{}", with_port(rest))]
    } else if let Some(rest) = server.strip_prefix("ws://") {
        vec![format!("ws://{}", with_port(rest))]
    } else if let Some(rest) = server.strip_prefix("archipelago://") {
        // (A link some web pages offer.)
        vec![format!("wss://{}", with_port(rest)), format!("ws://{}", with_port(rest))]
    } else {
        let rest = with_port(server);
        if is_local_host(&rest) {
            // A room on this machine or this network is plain `ws`: trying `wss` first only makes the server log a rejected
            // connection.
            vec![format!("ws://{rest}"), format!("wss://{rest}")]
        } else {
            vec![format!("wss://{rest}"), format!("ws://{rest}")]
        }
    }
}

/// Whether `host:port` is this machine or a private network address.
fn is_local_host(host_port: &str) -> bool {
    let host = host_port.split('/').next().unwrap_or(host_port);
    let host = match host.strip_prefix('[') {
        Some(rest) => rest.split(']').next().unwrap_or(rest),
        None => host.rsplit_once(':').map(|(h, _)| h).unwrap_or(host),
    };
    let host = host.to_ascii_lowercase();
    host == "localhost"
        || host == "::1"
        || host.starts_with("127.")
        || host.starts_with("10.")
        || host.starts_with("192.168.")
        || host.split('.').next() == Some("172") && host.split('.').nth(1).and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| (16..=31).contains(&n))
}

fn set_read_timeout(socket: &Socket, timeout: Duration) {
    #[allow(unreachable_patterns)]
    match socket.get_ref() {
        MaybeTlsStream::Plain(stream) => {
            let _ = stream.set_read_timeout(Some(timeout));
        }
        MaybeTlsStream::Rustls(stream) => {
            let _ = stream.get_ref().set_read_timeout(Some(timeout));
        }
        _ => {}
    }
}

/// The thread: connect, run the session, wait, again.
fn run(config: Config, commands: Receiver<Command>, events: Sender<Event>) {
    // What the game has reported, kept for each new connection.
    let mut checked: BTreeSet<i64> = BTreeSet::new();
    let mut goal = false;
    let mut pending_say: Vec<String> = Vec::new();
    loop {
        let mut wait = RETRY_AFTER;
        let urls = candidate_urls(&config.server);
        if urls.is_empty() {
            let _ = events.send(Event::Status("No Archipelago server is set".into()));
            wait = RETRY_AFTER_REFUSAL;
        }
        let mut socket = None;
        let mut last_error = String::new();
        for url in &urls {
            let _ = events.send(Event::Status(format!("Connecting to {url}")));
            match tungstenite::connect(url.as_str()) {
                Ok((s, _)) => {
                    socket = Some(s);
                    break;
                }
                Err(e) => last_error = format!("{url}: {e}"),
            }
        }
        if let Some(mut socket) = socket {
            set_read_timeout(&socket, READ_TIMEOUT);
            match session(&mut socket, &config, &commands, &events, &mut checked, &mut goal, &mut pending_say) {
                End::Stop => {
                    let _ = socket.close(None);
                    return;
                }
                End::Lost(why) => {
                    let _ = events.send(Event::Disconnected(why));
                }
                End::Refused => wait = RETRY_AFTER_REFUSAL,
            }
        } else if !urls.is_empty() {
            let _ = events.send(Event::Disconnected(last_error));
        }
        // Wait, still listening to the game.
        let until = Instant::now() + wait;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            match commands.recv_timeout(left) {
                Ok(Command::Stop) | Err(RecvTimeoutError::Disconnected) => return,
                Ok(Command::Locations(ids)) => checked.extend(ids),
                Ok(Command::Goal) => goal = true,
                Ok(Command::Say(text)) => pending_say.push(text),
                Ok(Command::Scout(_)) | Ok(Command::Hint(_)) => {} // the game asks again when it is connected
                Err(RecvTimeoutError::Timeout) => break,
            }
        }
    }
}

/// One connection, from the room's greeting to its end.
fn session(
    socket: &mut Socket,
    config: &Config,
    commands: &Receiver<Command>,
    events: &Sender<Event>,
    checked: &mut BTreeSet<i64>,
    goal: &mut bool,
    pending_say: &mut Vec<String>,
) -> End {
    let mut world = World::default();
    let mut connected = false;
    let mut received = 0usize;
    // The raw answer to the last scout: `(location, item, player, flags)`, put into words again when the names arrive.
    let mut scouted: Vec<(i64, i64, i64, i64)> = Vec::new();
    loop {
        // What the game wants sent.
        loop {
            match commands.try_recv() {
                Ok(Command::Stop) | Err(TryRecvError::Disconnected) => return End::Stop,
                Ok(Command::Locations(ids)) => {
                    let new: Vec<i64> = ids.into_iter().filter(|id| checked.insert(*id)).collect();
                    if connected && !new.is_empty() && send(socket, json!({"cmd": "LocationChecks", "locations": new})).is_err() {
                        return End::Lost("could not send".into());
                    }
                }
                Ok(Command::Goal) => {
                    *goal = true;
                    if connected && send(socket, json!({"cmd": "StatusUpdate", "status": CLIENT_GOAL})).is_err() {
                        return End::Lost("could not send".into());
                    }
                }
                Ok(Command::Scout(ids)) => {
                    if connected && send(socket, json!({"cmd": "LocationScouts", "locations": ids, "create_as_hint": 0})).is_err() {
                        return End::Lost("could not send".into());
                    }
                }
                Ok(Command::Hint(ids)) => {
                    // 2: the server only announces the hints that are new
                    if connected && send(socket, json!({"cmd": "LocationScouts", "locations": ids, "create_as_hint": 2})).is_err() {
                        return End::Lost("could not send".into());
                    }
                }
                Ok(Command::Say(text)) => {
                    if connected {
                        if send(socket, json!({"cmd": "Say", "text": text})).is_err() {
                            return End::Lost("could not send".into());
                        }
                    } else {
                        pending_say.push(text);
                    }
                }
                Err(TryRecvError::Empty) => break,
            }
        }
        // What the server says.
        let text = match socket.read() {
            Ok(Message::Text(text)) => text,
            Ok(Message::Close(_)) => return End::Lost("the server closed the connection".into()),
            Ok(_) => continue,
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => continue,
            Err(e) => return End::Lost(e.to_string()),
        };
        let Ok(Value::Array(packets)) = serde_json::from_str::<Value>(text.as_str()) else {
            let _ = events.send(Event::Status("A message from the server could not be read".into()));
            continue;
        };
        for packet in packets {
            let cmd = packet.get("cmd").and_then(Value::as_str).unwrap_or("");
            match cmd {
                "RoomInfo" => {
                    let connect = json!({
                        "cmd": "Connect",
                        "password": config.password,
                        "game": config.game,
                        "name": config.slot,
                        "uuid": config.uuid,
                        "version": {"major": PROTOCOL_VERSION[0], "minor": PROTOCOL_VERSION[1], "build": PROTOCOL_VERSION[2], "class": "Version"},
                        "items_handling": 0b111,
                        "tags": if config.tags.is_empty() { vec!["AP".to_string()] } else { config.tags.clone() },
                        "slot_data": true,
                    });
                    if send(socket, connect).is_err() {
                        return End::Lost("could not send".into());
                    }
                }
                "ConnectionRefused" => {
                    let errors = strings(packet.get("errors"));
                    let _ = events.send(Event::Refused(errors));
                    return End::Refused;
                }
                "Connected" => {
                    connected = true;
                    received = 0;
                    world.slot = packet.get("slot").and_then(Value::as_i64).unwrap_or(0);
                    world.players = players_of(&packet);
                    world.games = games_of(&packet);
                    let server_checked = ints(packet.get("checked_locations"));
                    let _ = events.send(Event::Connected {
                        slot: world.slot,
                        team: packet.get("team").and_then(Value::as_i64).unwrap_or(0),
                        players: { let mut p: Vec<_> = world.players.iter().map(|(k, v)| (*k, v.clone())).collect(); p.sort(); p },
                        checked: server_checked.clone(),
                        slot_data: packet.get("slot_data").cloned().unwrap_or(Value::Null),
                    });
                    // What the game found while there was no connection.
                    let missing: Vec<i64> = checked.iter().copied().filter(|id| !server_checked.contains(id)).collect();
                    if !missing.is_empty() && send(socket, json!({"cmd": "LocationChecks", "locations": missing})).is_err() {
                        return End::Lost("could not send".into());
                    }
                    if *goal && send(socket, json!({"cmd": "StatusUpdate", "status": CLIENT_GOAL})).is_err() {
                        return End::Lost("could not send".into());
                    }
                    for text in pending_say.drain(..) {
                        let _ = send(socket, json!({"cmd": "Say", "text": text}));
                    }
                    // The names the item feed needs.
                    let mut games: Vec<String> = world.games.values().cloned().collect();
                    games.sort();
                    games.dedup();
                    games.retain(|g| g != "Archipelago");
                    if !games.is_empty() {
                        let _ = send(socket, json!({"cmd": "GetDataPackage", "games": games}));
                    }
                }
                "DataPackage" => {
                    if let Some(games) = packet.pointer("/data/games").and_then(Value::as_object) {
                        for (game, data) in games {
                            world.names.insert(game.clone(), GameNames { items: id_names(data.get("item_name_to_id")), locations: id_names(data.get("location_name_to_id")) });
                        }
                    }
                    if !scouted.is_empty() {
                        let _ = events.send(Event::Scouted(scouted_words(&scouted, &world)));
                    }
                }
                "LocationInfo" => {
                    scouted = packet
                        .get("locations")
                        .and_then(Value::as_array)
                        .map(|a| {
                            a.iter()
                                .filter_map(|i| {
                                    Some((i.get("location")?.as_i64()?, i.get("item")?.as_i64()?, i.get("player")?.as_i64()?, i.get("flags").and_then(Value::as_i64).unwrap_or(0)))
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    let _ = events.send(Event::Scouted(scouted_words(&scouted, &world)));
                }
                "ReceivedItems" => {
                    let index = packet.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                    let items: Vec<NetItem> = packet
                        .get("items")
                        .and_then(Value::as_array)
                        .map(|a| {
                            a.iter()
                                .map(|i| NetItem {
                                    item: i.get("item").and_then(Value::as_i64).unwrap_or(0),
                                    location: i.get("location").and_then(Value::as_i64).unwrap_or(0),
                                    player: i.get("player").and_then(Value::as_i64).unwrap_or(0),
                                    flags: i.get("flags").and_then(Value::as_i64).unwrap_or(0),
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    if index == 0 || index == received {
                        received = index + items.len();
                        let _ = events.send(Event::Items { start: index, items });
                    } else {
                        // Missed some: ask for everything again.
                        let _ = send(socket, json!({"cmd": "Sync"}));
                    }
                }
                "RoomUpdate" => {
                    let new = ints(packet.get("checked_locations"));
                    if !new.is_empty() {
                        let _ = events.send(Event::Checked(new));
                    }
                    if packet.get("players").is_some() {
                        world.players = players_of(&packet);
                    }
                }
                "PrintJSON" => {
                    if let Some(feed) = feed_of(&packet, &world) {
                        let _ = events.send(feed);
                    }
                    let (text, mine) = render_print(&packet, &world);
                    if !text.is_empty() {
                        let kind = packet.get("type").and_then(Value::as_str).unwrap_or("").to_string();
                        let _ = events.send(Event::Print { kind, text, mine });
                    }
                }
                "InvalidPacket" => {
                    let _ = events.send(Event::Status(format!("The server found a packet invalid: {}", packet.get("text").and_then(Value::as_str).unwrap_or(""))));
                }
                _ => {}
            }
        }
    }
}

/// The answer of a scout with the names of the items and the players.
fn scouted_words(raw: &[(i64, i64, i64, i64)], world: &World) -> Vec<Scouted> {
    raw.iter()
        .map(|&(location, item, player, flags)| {
            let game = world.games.get(&player).cloned().unwrap_or_default();
            let name = world.names.get(&game).and_then(|n| n.items.get(&item)).cloned().unwrap_or_else(|| format!("Item {item}"));
            Scouted {
                location,
                item: name,
                player,
                player_name: world.players.get(&player).cloned().unwrap_or_else(|| format!("Player {player}")),
                game,
                flags,
                mine: player == world.slot,
            }
        })
        .collect()
}

fn send(socket: &mut Socket, packet: Value) -> Result<(), tungstenite::Error> {
    socket.send(Message::text(Value::Array(vec![packet]).to_string()))
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array).map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

fn ints(v: Option<&Value>) -> Vec<i64> {
    v.and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_i64).collect()).unwrap_or_default()
}

fn id_names(v: Option<&Value>) -> HashMap<i64, String> {
    v.and_then(Value::as_object).map(|o| o.iter().filter_map(|(name, id)| id.as_i64().map(|id| (id, name.clone()))).collect()).unwrap_or_default()
}

/// `players` of a `Connected` or `RoomUpdate`: `{team, slot, alias, name}`.
fn players_of(packet: &Value) -> HashMap<i64, String> {
    packet
        .get("players")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|p| {
                    let slot = p.get("slot")?.as_i64()?;
                    let name = p.get("alias").and_then(Value::as_str).or_else(|| p.get("name").and_then(Value::as_str))?;
                    Some((slot, name.to_string()))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `slot_info` of a `Connected`: the game of each slot.
fn games_of(packet: &Value) -> HashMap<i64, String> {
    packet
        .get("slot_info")
        .and_then(Value::as_object)
        .map(|o| o.iter().filter_map(|(slot, info)| Some((slot.parse().ok()?, info.get("game")?.as_str()?.to_string()))).collect())
        .unwrap_or_default()
}

/// An `ItemSend` that sends something from this slot or to it, as [`Event::Feed`]: the item, the other player, where it was.
/// (An item found here for here has no other player; the items the server's console gives are not in it: they have no feed.)
fn feed_of(packet: &Value, world: &World) -> Option<Event> {
    if packet.get("type").and_then(Value::as_str) != Some("ItemSend") {
        return None;
    }
    let me = world.slot;
    let receiver = packet.get("receiving")?.as_i64()?;
    let item = packet.get("item")?;
    let sender = item.get("player")?.as_i64()?;
    if sender != me && receiver != me {
        return None;
    }
    let name_of = |slot: i64, id: Option<i64>, locations: bool| -> String {
        let names = world.games.get(&slot).and_then(|g| world.names.get(g));
        let found = id.zip(names).and_then(|(id, n)| if locations { n.locations.get(&id) } else { n.items.get(&id) });
        found.cloned().unwrap_or_else(|| id.map_or_else(String::new, |id| id.to_string()))
    };
    let player = |slot: i64| world.players.get(&slot).cloned().unwrap_or_else(|| format!("Player {slot}"));
    let sent = sender == me && receiver != me;
    Some(Event::Feed {
        sent,
        item: name_of(receiver, item.get("item").and_then(Value::as_i64), false),
        other: if sent { player(receiver) } else if sender != me { player(sender) } else { String::new() },
        location: name_of(sender, item.get("location").and_then(Value::as_i64), true),
    })
}

/// A `PrintJSON` as one line, and whether it is about this slot.
fn render_print(packet: &Value, world: &World) -> (String, bool) {
    let Some(parts) = packet.get("data").and_then(Value::as_array) else { return (String::new(), false) };
    let mut out = String::new();
    for part in parts {
        let text = part.get("text").and_then(Value::as_str).unwrap_or("");
        let owner = part.get("player").and_then(Value::as_i64);
        match part.get("type").and_then(Value::as_str) {
            Some("player_id") => match text.parse::<i64>().ok().and_then(|id| world.players.get(&id)) {
                Some(name) => out.push_str(name),
                None => out.push_str(text),
            },
            Some("item_id") => {
                let id = text.parse::<i64>().ok();
                let name = owner.zip(id).and_then(|(owner, id)| world.games.get(&owner).and_then(|g| world.names.get(g)).and_then(|n| n.items.get(&id)));
                out.push_str(name.map(String::as_str).unwrap_or(text));
            }
            Some("location_id") => {
                let id = text.parse::<i64>().ok();
                let name = owner.zip(id).and_then(|(owner, id)| world.games.get(&owner).and_then(|g| world.names.get(g)).and_then(|n| n.locations.get(&id)));
                out.push_str(name.map(String::as_str).unwrap_or(text));
            }
            _ => out.push_str(text),
        }
    }
    let me = world.slot;
    let mine = packet.get("receiving").and_then(Value::as_i64) == Some(me)
        || packet.pointer("/item/player").and_then(Value::as_i64) == Some(me)
        || packet.get("slot").and_then(Value::as_i64) == Some(me);
    (out, mine)
}

pub mod config;
pub mod data;
pub mod state;

#[cfg(test)]
mod tests;
