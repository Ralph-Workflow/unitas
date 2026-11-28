use std::net::SocketAddr;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use unitas_net::{Message, Transport, TransportEvent};

const ROLE_ARG: &str = "client";
const PORT_ENV: &str = "UNITAS_NET_CLIENT_PORT";
const EXCHANGE_TIMEOUT: Duration = Duration::from_secs(10);
const CHILD_TIMEOUT: Duration = Duration::from_secs(20);

#[test]
fn client_and_server_exchange_over_localhost() -> Result<(), String> {
    let role = std::env::args().any(|argument| argument == ROLE_ARG);
    let port = std::env::var(PORT_ENV).ok();
    match (role, port) {
        (true, Some(port)) => run_client(&port),
        _ => run_server(),
    }
}

fn run_server() -> Result<(), String> {
    let mut transport = Transport::bind(SocketAddr::from(([127, 0, 0, 1], 0))).map_err(describe)?;
    let port = transport.local_addr().map_err(describe)?.port();
    let executable = std::env::current_exe().map_err(describe)?;
    let mut child = Command::new(executable)
        .arg(ROLE_ARG)
        .env(PORT_ENV, port.to_string())
        .spawn()
        .map_err(describe)?;
    let peer = transport
        .accept(EXCHANGE_TIMEOUT)
        .map_err(|error| format!("accept failed: {error}"))?;
    assert!(peer.ip().is_loopback());
    transport.send_message(b"server-first").map_err(describe)?;
    transport.send_message(b"server-second").map_err(describe)?;
    let from_client = expect_message(&mut transport, "client-first")?;
    assert_eq!(from_client.payload.as_slice(), b"client-first");
    expect_heartbeat(&mut transport)?;
    transport.heartbeat().map_err(describe)?;
    expect_disconnect(&mut transport)?;
    transport.disconnect().map_err(describe)?;
    wait_for_child(&mut child)
}

fn run_client(port: &str) -> Result<(), String> {
    let port: u16 = port
        .parse()
        .map_err(|error| format!("invalid port {port}: {error}"))?;
    let address = SocketAddr::from(([127, 0, 0, 1], port));
    let mut transport = Transport::connect(address, EXCHANGE_TIMEOUT)
        .map_err(|error| format!("connect failed: {error}"))?;
    transport.send_message(b"client-first").map_err(describe)?;
    let first = expect_message(&mut transport, "server-first")?;
    let second = expect_message(&mut transport, "server-second")?;
    assert_eq!(first.sequence, 1);
    assert_eq!(second.sequence, 2);
    assert_eq!(first.payload.as_slice(), b"server-first");
    assert_eq!(second.payload.as_slice(), b"server-second");
    transport.heartbeat().map_err(describe)?;
    expect_heartbeat(&mut transport)?;
    transport.disconnect().map_err(describe)?;
    expect_disconnect(&mut transport)
}

fn expect_message(transport: &mut Transport, label: &str) -> Result<Message, String> {
    let deadline = Instant::now() + EXCHANGE_TIMEOUT;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(format!("timed out waiting for {label}"));
        }
        match transport.poll(remaining).map_err(describe)? {
            Some(TransportEvent::Message(message)) => return Ok(message),
            Some(TransportEvent::Disconnected) => {
                return Err(format!("the peer disconnected while waiting for {label}"));
            }
            Some(TransportEvent::Heartbeat) | None => {}
        }
    }
}

fn expect_heartbeat(transport: &mut Transport) -> Result<(), String> {
    let deadline = Instant::now() + EXCHANGE_TIMEOUT;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err("timed out waiting for a heartbeat".to_string());
        }
        match transport.poll(remaining).map_err(describe)? {
            Some(TransportEvent::Heartbeat) => return Ok(()),
            Some(TransportEvent::Disconnected) => {
                return Err("the peer disconnected before the heartbeat".to_string());
            }
            Some(TransportEvent::Message(_)) | None => {}
        }
    }
}

fn expect_disconnect(transport: &mut Transport) -> Result<(), String> {
    let deadline = Instant::now() + EXCHANGE_TIMEOUT;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err("timed out waiting for the disconnect".to_string());
        }
        match transport.poll(remaining).map_err(describe)? {
            Some(TransportEvent::Disconnected) => return Ok(()),
            Some(TransportEvent::Message(_)) | Some(TransportEvent::Heartbeat) | None => {}
        }
    }
}

fn wait_for_child(child: &mut Child) -> Result<(), String> {
    let deadline = Instant::now() + CHILD_TIMEOUT;
    loop {
        match child.try_wait().map_err(describe)? {
            Some(status) => {
                return if status.success() {
                    Ok(())
                } else {
                    Err(format!("the client process exited with {status}"))
                };
            }
            None => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    return Err("the client process timed out".to_string());
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
}

fn describe<E: std::fmt::Display>(error: E) -> String {
    error.to_string()
}
