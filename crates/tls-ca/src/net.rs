//! Ausgehende TCP-Verbindungen und Hilfen, um vor der Entschlüsselung in einen Tunnel zu schauen.

use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use bytes::{Buf, Bytes};
use contracts::BoxedStream;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio::task::JoinSet;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Versatz, nach dem die nächste Adresse parallel probiert wird (Happy Eyeballs, RFC 8305).
const ATTEMPT_DELAY: Duration = Duration::from_millis(250);
/// So lange darf ein Client schweigen, bevor der Tunnel als „kein TLS“ gilt.
const CLIENT_HELLO_TIMEOUT: Duration = Duration::from_secs(3);

/// Verbindet zu `host:port` und probiert IPv6 und IPv4 versetzt parallel, damit ein defektes
/// IPv6 nicht jede Verbindung minutenlang aufhält.
pub async fn connect_tcp(host: &str, port: u16) -> io::Result<TcpStream> {
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    let connect = async {
        let addrs = interleave(tokio::net::lookup_host((bare, port)).await?.collect());
        let stream = race(addrs).await?;
        let _ = stream.set_nodelay(true);
        Ok(stream)
    };
    tokio::time::timeout(CONNECT_TIMEOUT, connect)
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "Zeitüberschreitung"))?
}

fn interleave(addrs: Vec<SocketAddr>) -> Vec<SocketAddr> {
    let first_is_v6 = addrs.first().is_some_and(SocketAddr::is_ipv6);
    let (a, b): (Vec<_>, Vec<_>) = addrs.into_iter().partition(|x| x.is_ipv6() == first_is_v6);
    let (mut a, mut b) = (a.into_iter(), b.into_iter());
    let mut out = Vec::new();
    loop {
        match (a.next(), b.next()) {
            (None, None) => return out,
            (x, y) => out.extend(x.into_iter().chain(y)),
        }
    }
}

async fn race(addrs: Vec<SocketAddr>) -> io::Result<TcpStream> {
    let mut last_err = io::Error::new(io::ErrorKind::NotFound, "Host hat keine Adresse");
    let mut pending = addrs.into_iter();
    let mut attempts = JoinSet::new();
    if let Some(addr) = pending.next() {
        attempts.spawn(TcpStream::connect(addr));
    }
    while !attempts.is_empty() {
        let more = pending.len() > 0;
        tokio::select! {
            Some(res) = attempts.join_next() => match res {
                Ok(Ok(stream)) => return Ok(stream),
                Ok(Err(err)) => {
                    last_err = err;
                    if let Some(addr) = pending.next() {
                        attempts.spawn(TcpStream::connect(addr));
                    }
                }
                Err(err) => last_err = io::Error::other(err),
            },
            _ = tokio::time::sleep(ATTEMPT_DELAY), if more => {
                if let Some(addr) = pending.next() {
                    attempts.spawn(TcpStream::connect(addr));
                }
            }
        }
    }
    Err(last_err)
}

/// Liest die ersten Bytes des Clients und legt sie wieder vor den Stream. `true` heißt: Es
/// beginnt ein TLS-Handshake. Protokolle, bei denen der Server zuerst spricht (IRC, SMTP …),
/// laufen in die Frist und werden danach unverändert durchgeleitet.
pub async fn peek_tls(mut stream: BoxedStream) -> io::Result<(bool, BoxedStream)> {
    let mut head = Vec::with_capacity(3);
    let deadline = tokio::time::Instant::now() + CLIENT_HELLO_TIMEOUT;
    while head.len() < 3 {
        // `read_buf` ist abbruchsicher: Bei Ablauf der Frist geht kein Byte verloren.
        match tokio::time::timeout_at(deadline, stream.read_buf(&mut head)).await {
            Ok(Ok(0)) | Err(_) => break,
            Ok(Ok(_)) => {
                if head[0] != 0x16 {
                    break;
                }
            }
            Ok(Err(err)) => return Err(err),
        }
    }
    let is_tls = head.len() >= 2 && head[0] == 0x16 && head[1] == 0x03;
    let stream = Prefixed {
        prefix: Bytes::from(head),
        inner: stream,
    };
    Ok((is_tls, Box::pin(stream)))
}

struct Prefixed {
    prefix: Bytes,
    inner: BoxedStream,
}

impl AsyncRead for Prefixed {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        if self.prefix.has_remaining() {
            let n = self.prefix.remaining().min(buf.remaining());
            buf.put_slice(&self.prefix.split_to(n));
            return Poll::Ready(Ok(()));
        }
        self.inner.as_mut().poll_read(cx, buf)
    }
}

impl AsyncWrite for Prefixed {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        self.inner.as_mut().poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.inner.as_mut().poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.inner.as_mut().poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncWriteExt;

    async fn peek(input: &[u8]) -> (bool, Vec<u8>) {
        let (mut client, server) = tokio::io::duplex(64);
        client.write_all(input).await.unwrap();
        drop(client);
        let (is_tls, mut stream) = peek_tls(Box::pin(server)).await.unwrap();
        let mut all = Vec::new();
        stream.read_to_end(&mut all).await.unwrap();
        (is_tls, all)
    }

    #[tokio::test]
    async fn peek_detects_tls_and_keeps_every_byte() {
        assert_eq!(
            peek(b"\x16\x03\x01hello").await,
            (true, b"\x16\x03\x01hello".to_vec())
        );
        assert_eq!(
            peek(b"NICK foo\r\n").await,
            (false, b"NICK foo\r\n".to_vec())
        );
        assert_eq!(peek(b"").await, (false, Vec::new()));
    }

    #[tokio::test]
    async fn silent_client_counts_as_not_tls() {
        let (_client, server) = tokio::io::duplex(64);
        let (is_tls, _) = peek_tls(Box::pin(server)).await.unwrap();
        assert!(!is_tls);
    }

    #[test]
    fn address_families_alternate() {
        let p = |s: &str| s.parse::<SocketAddr>().unwrap();
        let (a, b, c) = (p("[::1]:1"), p("[::2]:1"), p("1.1.1.1:1"));
        assert_eq!(interleave(vec![a, b, c]), vec![a, c, b]);
    }
}
