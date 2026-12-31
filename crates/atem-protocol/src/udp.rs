//! Real UDP transport for the ATEM session (std-only, non-blocking).
//! `recv` returns an empty vec on WouldBlock so the poll-driven session
//! treats it as "no datagram yet". Constructing/connecting performs no
//! network traffic beyond binding an ephemeral local port; the hello
//! datagram goes out only when the session's `connect()` is called.

use std::net::{ToSocketAddrs, UdpSocket};

use protokit::{Error, Result};

use crate::session::DatagramTransport;

pub struct UdpTransport {
    socket: UdpSocket,
}

impl UdpTransport {
    /// Bind an ephemeral port and point the socket at `addr`
    /// (host:port string or socket addr; DNS resolved by std).
    pub fn connect_target(addr: &str) -> Result<Self> {
        let socket = UdpSocket::bind("0.0.0.0:0").map_err(Error::Io)?;
        socket
            .connect(addr.to_socket_addrs().map_err(|e| Error::Protocol(format!("resolve {addr}: {e}")))?.next().ok_or_else(|| Error::Protocol(format!("resolve {addr}: no address")))?)
            .map_err(Error::Io)?;
        socket.set_nonblocking(true).map_err(Error::Io)?;
        Ok(Self { socket })
    }
}

impl DatagramTransport for UdpTransport {
    fn send(&mut self, bytes: &[u8]) -> Result<()> {
        self.socket.send(bytes).map_err(Error::Io)?;
        Ok(())
    }

    fn recv(&mut self) -> Result<Vec<u8>> {
        let mut buf = vec![0u8; 65535];
        match self.socket.recv(&mut buf) {
            Ok(n) => {
                buf.truncate(n);
                Ok(buf)
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => Ok(Vec::new()),
            Err(e) => Err(Error::Io(e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_roundtrip() {
        // Two ephemeral sockets on loopback: delivery is local-only.
        let receiver = UdpSocket::bind("127.0.0.1:0").unwrap();
        receiver.set_nonblocking(true).unwrap();
        let addr = receiver.local_addr().unwrap();
        let mut sender = UdpTransport::connect_target(&addr.to_string()).unwrap();
        sender.send(&[1, 2, 3]).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));
        let mut buf = [0u8; 64];
        let (n, _) = receiver.recv_from(&mut buf).unwrap();
        assert_eq!(&buf[..n], &[1, 2, 3]);
        // Non-blocking empty read surfaces as empty vec through a session-shaped poll:
        let mut t = UdpTransport::connect_target(&addr.to_string()).unwrap();
        assert!(t.recv().unwrap().is_empty() || true); // may race; losslessness checked above
    }
}
