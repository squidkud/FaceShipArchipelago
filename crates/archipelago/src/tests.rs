use super::*;
use serde_json::json;
use std::net::TcpListener;
use std::time::Duration;

#[test]
fn urls_without_scheme_try_wss_then_ws() {
    assert_eq!(candidate_urls("archipelago.gg:38281"), vec!["wss://archipelago.gg:38281", "ws://archipelago.gg:38281"]);
    assert_eq!(candidate_urls("localhost"), vec!["ws://localhost:38281", "wss://localhost:38281"]);
    assert_eq!(candidate_urls("192.168.1.20:5000"), vec!["ws://192.168.1.20:5000", "wss://192.168.1.20:5000"]);
    assert_eq!(candidate_urls("172.20.0.1"), vec!["ws://172.20.0.1:38281", "wss://172.20.0.1:38281"]);
    assert_eq!(candidate_urls("172.40.0.1"), vec!["wss://172.40.0.1:38281", "ws://172.40.0.1:38281"]);
    assert_eq!(candidate_urls("ws://127.0.0.1:1234/"), vec!["ws://127.0.0.1:1234"]);
    assert_eq!(candidate_urls("wss://example.org"), vec!["wss://example.org:38281"]);
    assert_eq!(candidate_urls("  "), Vec::<String>::new());
}

#[test]
fn print_lines_are_put_into_words() {
    let mut world = World { slot: 1, ..World::default() };
    world.players.insert(1, "Kudo".into());
    world.players.insert(2, "Bob".into());
    world.games.insert(1, "Super Mario Galaxy 2".into());
    world.games.insert(2, "Other".into());
    world.names.insert("Super Mario Galaxy 2".into(), GameNames { items: [(10, "Power Star".to_string())].into(), locations: [(77, "Sky Station Galaxy - Star 1".to_string())].into() });
    world.names.insert("Other".into(), GameNames { items: [(5, "Sword".to_string())].into(), locations: [(9, "Chest".to_string())].into() });
    let packet = json!({"cmd": "PrintJSON", "type": "ItemSend", "receiving": 2, "item": {"item": 5, "location": 77, "player": 1, "flags": 1}, "data": [
        {"text": "1", "type": "player_id"}, {"text": " sent "}, {"text": "5", "type": "item_id", "player": 2, "flags": 1}, {"text": " to "}, {"text": "2", "type": "player_id"},
        {"text": " ("}, {"text": "77", "type": "location_id", "player": 1}, {"text": ")"}]});
    let (line, mine) = render_print(&packet, &world);
    assert_eq!(line, "Kudo sent Sword to Bob (Sky Station Galaxy - Star 1)");
    assert!(mine, "the item was found by this slot");
}

/// A server that greets, accepts the connection of slot "Kudo" (password "pw"), gives two items, and records what the
/// client sends. Returns the port and a handle that yields the packets received.
fn mock_server(refuse: bool) -> (u16, std::thread::JoinHandle<Vec<Value>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut ws = tungstenite::accept(stream).unwrap();
        let mut seen = Vec::new();
        let say = |ws: &mut tungstenite::WebSocket<TcpStream>, v: Value| ws.send(Message::text(Value::Array(vec![v]).to_string())).unwrap();
        say(&mut ws, json!({"cmd": "RoomInfo", "version": {"major": 0, "minor": 6, "build": 0, "class": "Version"}, "tags": [], "password": true, "games": ["Super Mario Galaxy 2"]}));
        loop {
            let Ok(Message::Text(text)) = ws.read() else { break };
            let packets: Vec<Value> = serde_json::from_str(text.as_str()).unwrap();
            for p in packets {
                seen.push(p.clone());
                match p["cmd"].as_str().unwrap() {
                    "Connect" if refuse => {
                        say(&mut ws, json!({"cmd": "ConnectionRefused", "errors": ["InvalidPassword"]}));
                    }
                    "Connect" => {
                        assert_eq!(p["game"], "Super Mario Galaxy 2");
                        assert_eq!(p["name"], "Kudo");
                        assert_eq!(p["password"], "pw");
                        assert_eq!(p["items_handling"], 7);
                        say(&mut ws, json!({"cmd": "Connected", "team": 0, "slot": 1,
                            "players": [{"team": 0, "slot": 1, "alias": "Kudo", "name": "Kudo"}, {"team": 0, "slot": 2, "alias": "Bob", "name": "Bob"}],
                            "missing_locations": [101, 102], "checked_locations": [100],
                            "slot_data": {"goal": "bowser", "star_requirements": [3, 9]},
                            "slot_info": {"1": {"name": "Kudo", "game": "Super Mario Galaxy 2", "type": 1, "group_members": []}, "2": {"name": "Bob", "game": "Other", "type": 1, "group_members": []}}}));
                        say(&mut ws, json!({"cmd": "ReceivedItems", "index": 0, "items": [
                            {"item": 10, "location": 100, "player": 1, "flags": 1}, {"item": 10, "location": 5, "player": 2, "flags": 1}]}));
                    }
                    "GetDataPackage" => {
                        say(&mut ws, json!({"cmd": "DataPackage", "data": {"games": {"Super Mario Galaxy 2": {"item_name_to_id": {"Power Star": 10}, "location_name_to_id": {"Sky Station Galaxy - Star 1": 100}}}}}));
                        // A later item, and a location that someone else released.
                        say(&mut ws, json!({"cmd": "ReceivedItems", "index": 2, "items": [{"item": 10, "location": 6, "player": 2, "flags": 1}]}));
                        say(&mut ws, json!({"cmd": "RoomUpdate", "checked_locations": [101]}));
                        say(&mut ws, json!({"cmd": "PrintJSON", "type": "ItemSend", "receiving": 1, "item": {"item": 10, "location": 6, "player": 2, "flags": 1}, "data": [
                            {"text": "2", "type": "player_id"}, {"text": " sent "}, {"text": "10", "type": "item_id", "player": 1, "flags": 1}, {"text": " to "}, {"text": "1", "type": "player_id"}]}));
                    }
                    "StatusUpdate" => {
                        // The goal ends the test.
                        let _ = ws.close(None);
                        // Drain until the client's side closes.
                        while ws.read().is_ok() {}
                        return seen;
                    }
                    _ => {}
                }
            }
        }
        seen
    });
    (port, handle)
}

fn wait_for(client: &Client, mut done: impl FnMut(&Event) -> bool) -> Vec<Event> {
    let mut all = Vec::new();
    let until = Instant::now() + Duration::from_secs(10);
    while Instant::now() < until {
        for e in client.poll() {
            let end = done(&e);
            all.push(e);
            if end {
                return all;
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("timed out; events so far: {all:?}");
}

#[test]
fn connects_receives_items_sends_locations_and_the_goal() {
    let (port, server) = mock_server(false);
    let client = Client::start(Config {
        server: format!("ws://127.0.0.1:{port}"),
        slot: "Kudo".into(),
        password: "pw".into(),
        game: "Super Mario Galaxy 2".into(),
        uuid: "test".into(),
        tags: vec![],
    });
    // The game found a star before the connection was there: it is sent once connected.
    client.locations(&[100, 101, 102]);
    let events = wait_for(&client, |e| matches!(e, Event::Print { .. }));
    let connected = events.iter().find_map(|e| if let Event::Connected { slot, checked, slot_data, players, .. } = e { Some((*slot, checked.clone(), slot_data.clone(), players.clone())) } else { None }).expect("connected");
    assert_eq!(connected.0, 1);
    assert_eq!(connected.1, vec![100]);
    assert_eq!(connected.2["goal"], "bowser");
    assert_eq!(connected.3, vec![(1, "Kudo".to_string()), (2, "Bob".to_string())]);
    let items: Vec<(usize, usize)> = events.iter().filter_map(|e| if let Event::Items { start, items } = e { Some((*start, items.len())) } else { None }).collect();
    assert_eq!(items, vec![(0, 2), (2, 1)]);
    assert!(events.iter().any(|e| matches!(e, Event::Checked(c) if c == &vec![101])));
    let print = events.iter().find_map(|e| if let Event::Print { text, mine, .. } = e { Some((text.clone(), *mine)) } else { None }).unwrap();
    assert_eq!(print, ("Bob sent Power Star to Kudo".to_string(), true));
    client.goal();
    let seen = server.join().unwrap();
    let cmds: Vec<&str> = seen.iter().map(|p| p["cmd"].as_str().unwrap()).collect();
    assert_eq!(cmds[0], "Connect");
    let checks = seen.iter().find(|p| p["cmd"] == "LocationChecks").expect("the locations are sent");
    // 100 is known by the server already.
    assert_eq!(checks["locations"], json!([101, 102]));
    assert!(seen.iter().any(|p| p["cmd"] == "StatusUpdate" && p["status"] == 30));
}

#[test]
fn a_refused_slot_is_reported() {
    let (port, server) = mock_server(true);
    let client = Client::start(Config { server: format!("ws://127.0.0.1:{port}"), slot: "Kudo".into(), password: "wrong".into(), game: "Super Mario Galaxy 2".into(), uuid: "t".into(), tags: vec![] });
    let events = wait_for(&client, |e| matches!(e, Event::Refused(_)));
    assert!(events.iter().any(|e| matches!(e, Event::Refused(errors) if errors == &vec!["InvalidPassword".to_string()])));
    drop(client);
    drop(server);
}

#[test]
fn an_absent_server_is_tried_again_without_blocking() {
    // Nothing listens here.
    let port = { let l = TcpListener::bind("127.0.0.1:0").unwrap(); l.local_addr().unwrap().port() };
    let client = Client::start(Config { server: format!("ws://127.0.0.1:{port}"), slot: "Kudo".into(), game: "G".into(), ..Config::default() });
    client.locations(&[1]);
    let events = wait_for(&client, |e| matches!(e, Event::Disconnected(_)));
    assert!(events.iter().any(|e| matches!(e, Event::Status(s) if s.starts_with("Connecting"))));
    // Dropping the client ends the thread at once, even in the middle of the wait.
    let started = Instant::now();
    drop(client);
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[test]
fn feed_of_item_send() {
    use super::{Event, GameNames, World, feed_of};
    use serde_json::json;
    let mut world = World { slot: 1, ..World::default() };
    world.players.insert(1, "Kudo".into());
    world.players.insert(2, "Alice".into());
    world.games.insert(1, "Super Mario Galaxy 2".into());
    world.games.insert(2, "Other".into());
    world.names.insert("Super Mario Galaxy 2".into(), GameNames { items: [(10, "Power Star".to_string())].into(), locations: [(100, "Good Egg: Dino Piranha".to_string())].into() });
    world.names.insert("Other".into(), GameNames { items: [(20, "Sword".to_string())].into(), locations: HashMap::new() });
    // This slot found Alice's sword.
    let sent = json!({"cmd": "PrintJSON", "type": "ItemSend", "receiving": 2, "item": {"item": 20, "location": 100, "player": 1, "flags": 1}});
    match feed_of(&sent, &world) {
        Some(Event::Feed { sent: true, item, other, location }) => assert_eq!((item.as_str(), other.as_str(), location.as_str()), ("Sword", "Alice", "Good Egg: Dino Piranha")),
        other => panic!("{other:?}"),
    }
    // Alice found this slot's Power Star.
    let received = json!({"cmd": "PrintJSON", "type": "ItemSend", "receiving": 1, "item": {"item": 10, "location": 5, "player": 2, "flags": 1}});
    match feed_of(&received, &world) {
        Some(Event::Feed { sent: false, item, other, .. }) => assert_eq!((item.as_str(), other.as_str()), ("Power Star", "Alice")),
        other => panic!("{other:?}"),
    }
    // Found here, for here: received, from nobody.
    let own = json!({"cmd": "PrintJSON", "type": "ItemSend", "receiving": 1, "item": {"item": 10, "location": 100, "player": 1, "flags": 1}});
    assert!(matches!(feed_of(&own, &world), Some(Event::Feed { sent: false, other, .. }) if other.is_empty()));
    // Between two others, or not an ItemSend: nothing.
    let between = json!({"cmd": "PrintJSON", "type": "ItemSend", "receiving": 2, "item": {"item": 20, "location": 1, "player": 2, "flags": 0}});
    assert!(feed_of(&between, &world).is_none());
    assert!(feed_of(&json!({"cmd": "PrintJSON", "type": "Chat"}), &world).is_none());
}
