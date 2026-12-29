//! Asks the running Spotifast, over the channel `spotifast now-playing` uses.

use std::io::{Error, ErrorKind, Read, Result, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::Path;
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(2);

pub fn send(state: &Path, request: &str) -> Result<String> {
    let key = std::fs::read_to_string(state.join("instance").join("instance.key"))?;
    let mut lines = key.lines();
    let (Some(port), Some(token)) = (lines.next().and_then(|p| p.parse().ok()), lines.next())
    else {
        return Err(ErrorKind::InvalidData.into());
    };
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&address, WAIT)?;
    stream.set_read_timeout(Some(WAIT))?;
    stream.set_write_timeout(Some(WAIT))?;
    stream.write_all(format!("{token}\nspotifast:{request}\n").as_bytes())?;
    let mut reply = String::new();
    stream.take(16 * 1024).read_to_string(&mut reply)?;
    reply
        .lines()
        .next()
        .and_then(|line| line.strip_prefix("spotifast:"))
        .map(str::to_owned)
        .ok_or_else(|| Error::from(ErrorKind::InvalidData))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_carries_the_token_and_the_reply_loses_its_prefix() {
        let state = std::env::temp_dir().join(format!("widget-channel-{}", std::process::id()));
        std::fs::create_dir_all(state.join("instance")).unwrap();
        let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        std::fs::write(
            state.join("instance/instance.key"),
            format!("{port}\nsecret\n"),
        )
        .unwrap();
        let app = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 64];
            let read = stream.read(&mut request).unwrap();
            stream.write_all(b"spotifast:now stopped\n").unwrap();
            String::from_utf8_lossy(&request[..read]).into_owned()
        });
        assert_eq!(send(&state, "nowplaying").unwrap(), "now stopped");
        assert_eq!(app.join().unwrap(), "secret\nspotifast:nowplaying\n");
        assert!(
            send(&state, "nowplaying").is_err(),
            "nothing listens any more"
        );
        std::fs::remove_dir_all(state).unwrap();
    }
}
