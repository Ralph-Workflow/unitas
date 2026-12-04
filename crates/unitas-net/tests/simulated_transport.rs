#![cfg(debug_assertions)]

use std::error::Error;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::thread;
use std::time::{Duration, Instant};

use unitas_net::{
    Channel, DisconnectReason, NetSimProfile, SimAlteration, TransportEvent, TransportHost,
};

fn loopback_addr() -> SocketAddr {
    SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0)
}

fn pump_until<F>(
    host_a: &mut TransportHost,
    host_b: &mut TransportHost,
    timeout: Duration,
    mut predicate: F,
) -> Result<(Vec<TransportEvent>, Vec<TransportEvent>), Box<dyn Error>>
where
    F: FnMut(&[TransportEvent], &[TransportEvent]) -> bool,
{
    let deadline = Instant::now() + timeout;
    let mut all_a = Vec::new();
    let mut all_b = Vec::new();
    while Instant::now() < deadline {
        all_a.extend(host_a.poll_events()?);
        all_b.extend(host_b.poll_events()?);
        if predicate(&all_a, &all_b) {
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }
    Ok((all_a, all_b))
}

fn connected_id(events: &[TransportEvent]) -> Option<unitas_net::ConnectionId> {
    events.iter().find_map(|event| match event {
        TransportEvent::Connected(id) => Some(*id),
        _ => None,
    })
}

#[test]
fn a_lossy_profile_drops_the_datagram_and_names_the_drop() -> Result<(), Box<dyn Error>> {
    let server = TransportHost::bind(loopback_addr())?;
    let server_addr = server.local_addr()?;
    let mut client = TransportHost::bind(loopback_addr())?;
    client.set_timeouts(Duration::from_millis(150), Duration::from_secs(1));
    client.set_sim_profile(Some(NetSimProfile {
        loss_rate: 1.0,
        ..NetSimProfile::default()
    }));
    client.connect(server_addr, Vec::new())?;

    let deadline = Instant::now() + Duration::from_secs(2);
    let mut timed_out = false;
    while Instant::now() < deadline && !timed_out {
        for event in client.poll_events()? {
            if matches!(
                event,
                TransportEvent::Disconnected(_, DisconnectReason::Timeout)
            ) {
                timed_out = true;
            }
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert!(timed_out, "the dropped datagram never timed out");
    assert!(client.sim_alterations().contains(&SimAlteration::Dropped));
    assert_eq!(server.connection_count(), 0);
    Ok(())
}

#[test]
fn a_duplicating_profile_sends_the_datagram_twice() -> Result<(), Box<dyn Error>> {
    let mut server = TransportHost::bind(loopback_addr())?;
    let server_addr = server.local_addr()?;
    let mut client = TransportHost::bind(loopback_addr())?;
    client.set_sim_profile(Some(NetSimProfile {
        duplication_rate: 1.0,
        ..NetSimProfile::default()
    }));
    let client_conn = client.connect(server_addr, Vec::new())?;

    let (server_events, client_events) = pump_until(
        &mut server,
        &mut client,
        Duration::from_secs(2),
        |se, ce| {
            se.iter()
                .any(|event| matches!(event, TransportEvent::Connected(_)))
                && ce
                    .iter()
                    .any(|event| matches!(event, TransportEvent::Connected(_)))
        },
    )?;
    assert!(connected_id(&server_events).is_some());
    assert!(connected_id(&client_events).is_some());

    client.send(client_conn, Channel::Unreliable, b"twice")?;
    let (server_events, _) =
        pump_until(&mut server, &mut client, Duration::from_secs(2), |se, _| {
            se.iter()
                .filter(|event| {
                    matches!(
                        event,
                        TransportEvent::Message { payload, .. } if payload == b"twice"
                    )
                })
                .count()
                >= 2
        })?;
    let arrivals = server_events
        .iter()
        .filter(|event| {
            matches!(
                event,
                TransportEvent::Message { payload, .. } if payload == b"twice"
            )
        })
        .count();
    assert!(
        arrivals >= 2,
        "the duplicated datagram arrived {arrivals} times"
    );
    assert!(client
        .sim_alterations()
        .contains(&SimAlteration::Duplicated));
    Ok(())
}

#[test]
fn a_delayed_profile_holds_the_datagram_until_its_deliver_time() -> Result<(), Box<dyn Error>> {
    let mut server = TransportHost::bind(loopback_addr())?;
    let server_addr = server.local_addr()?;
    let mut client = TransportHost::bind(loopback_addr())?;
    client.set_sim_profile(Some(NetSimProfile {
        delay_ms: 250,
        ..NetSimProfile::default()
    }));
    client.connect(server_addr, Vec::new())?;

    let quiet_deadline = Instant::now() + Duration::from_millis(120);
    while Instant::now() < quiet_deadline {
        for event in server.poll_events()? {
            assert!(
                !matches!(event, TransportEvent::Connected(_)),
                "the server connected before the delayed datagram was due"
            );
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert!(client
        .sim_alterations()
        .contains(&SimAlteration::Delayed(250)));

    let (server_events, _) =
        pump_until(&mut server, &mut client, Duration::from_secs(2), |se, _| {
            se.iter()
                .any(|event| matches!(event, TransportEvent::Connected(_)))
        })?;
    assert!(connected_id(&server_events).is_some());
    Ok(())
}

#[test]
fn a_jittered_profile_names_the_jitter() -> Result<(), Box<dyn Error>> {
    let server = TransportHost::bind(loopback_addr())?;
    let server_addr = server.local_addr()?;
    let mut client = TransportHost::bind(loopback_addr())?;
    client.set_sim_profile(Some(NetSimProfile {
        jitter_ms: 40,
        ..NetSimProfile::default()
    }));
    client.connect(server_addr, Vec::new())?;

    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline
        && !client
            .sim_alterations()
            .iter()
            .any(|alteration| matches!(alteration, SimAlteration::Jittered(_)))
    {
        client.poll_events()?;
        thread::sleep(Duration::from_millis(2));
    }
    assert!(
        client
            .sim_alterations()
            .iter()
            .any(|alteration| matches!(alteration, SimAlteration::Jittered(_))),
        "the jitter was never named"
    );
    Ok(())
}
