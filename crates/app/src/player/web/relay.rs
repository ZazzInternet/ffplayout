//! Loopback relay between the capture process and the engine.
//!
//! The capture sends uncompressed video and audio in a NUT stream over TCP
//! from the moment a page is ready, which may be well before its playlist
//! slot. The relay discards that stream until the engine connects, and then
//! sends the stream headers followed by everything since the most recent
//! syncpoint, so the engine can read from its first packet. The stream never
//! leaves the host, so it is not compressed: encoding a screen only to decode
//! it again costs far more than copying its frames.

use std::{io, time::Duration};

use memchr::memmem;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    task::JoinHandle,
    time::timeout,
};

/// Start code of a NUT syncpoint. The muxer writes one in front of every
/// video frame, and a demuxer can start reading at any of them.
const SYNCPOINT: [u8; 8] = [0x4E, 0x4B, 0xE4, 0xAD, 0xEE, 0xCA, 0x45, 0x69];
/// Several uncompressed frames per read keep the number of system calls low.
const READ_BUFFER_BYTES: usize = 1024 * 1024;
/// An uncompressed 4K frame takes 12 MiB; anything beyond this size means the
/// stream carries no syncpoints and is relayed without a cache.
const MAX_CACHE_BYTES: usize = 64 * 1024 * 1024;
/// The engine reads in real time. A consumer that stalls for this long is
/// dropped, so it cannot hold back the capture.
const WRITE_TIMEOUT: Duration = Duration::from_secs(5);

pub(super) struct Relay {
    ingest_port: u16,
    serve_port: u16,
    task: JoinHandle<()>,
}

impl Relay {
    pub(super) async fn start() -> io::Result<Self> {
        let ingest = TcpListener::bind(("127.0.0.1", 0)).await?;
        let serve = TcpListener::bind(("127.0.0.1", 0)).await?;
        let ingest_port = ingest.local_addr()?.port();
        let serve_port = serve.local_addr()?.port();
        let task = tokio::spawn(async move {
            // Both ends closing is the normal end of a session.
            let _ = run(ingest, serve).await;
        });

        Ok(Self {
            ingest_port,
            serve_port,
            task,
        })
    }

    /// Where the capture process sends its stream.
    pub(super) fn ingest_url(&self) -> String {
        format!("tcp://127.0.0.1:{}", self.ingest_port)
    }

    /// The live source the engine plays.
    pub(super) fn serve_url(&self) -> String {
        format!("tcp://127.0.0.1:{}", self.serve_port)
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn run(ingest: TcpListener, serve: TcpListener) -> io::Result<()> {
    let (mut source, _) = ingest.accept().await?;

    // Only the capture process feeds this relay.
    drop(ingest);

    let mut cache = JoinCache::default();
    let mut consumer: Option<TcpStream> = None;
    let mut buffer = vec![0_u8; READ_BUFFER_BYTES];

    loop {
        tokio::select! {
            read = source.read(&mut buffer) => {
                let length = read?;

                if length == 0 {
                    return Ok(());
                }

                cache.push(&buffer[..length]);

                if let Some(stream) = &mut consumer
                    && !send(stream, &buffer[..length]).await
                {
                    consumer = None;
                }
            }
            accepted = serve.accept() => {
                let (mut stream, _) = accepted?;
                let _ = stream.set_nodelay(true);

                // Everything after the cached bytes follows from `source`.
                let joined = send(&mut stream, cache.headers()).await
                    && send(&mut stream, cache.latest()).await;

                consumer = joined.then_some(stream);
            }
        }
    }
}

async fn send(stream: &mut TcpStream, bytes: &[u8]) -> bool {
    matches!(
        timeout(WRITE_TIMEOUT, stream.write_all(bytes)).await,
        Ok(Ok(()))
    )
}

/// What a consumer needs to join a running stream: the stream headers and
/// the data since the latest syncpoint.
#[derive(Default)]
struct JoinCache {
    /// Everything in front of the first syncpoint.
    headers: Vec<u8>,
    /// Until the first syncpoint the beginning of the stream, afterwards the
    /// data since the latest syncpoint.
    data: Vec<u8>,
    synced: bool,
}

impl JoinCache {
    fn push(&mut self, chunk: &[u8]) {
        // A start code may be split between two chunks. The one the data
        // already begins with is not a new one.
        let overlap = self.data.len().saturating_sub(SYNCPOINT.len() - 1);
        let search_from = if self.synced && !self.data.is_empty() {
            overlap.max(1)
        } else {
            overlap
        };

        self.data.extend_from_slice(chunk);

        if let Some(found) = memmem::rfind(&self.data[search_from..], &SYNCPOINT) {
            let start = search_from + found;

            if !self.synced {
                // Several syncpoints may arrive at once; the headers end at
                // the first one.
                let first = memmem::find(&self.data, &SYNCPOINT).unwrap_or(start);

                self.headers.extend_from_slice(&self.data[..first]);
                self.synced = true;
            }

            self.data.drain(..start);
        } else if self.data.len() > MAX_CACHE_BYTES {
            // The demuxer of a joining consumer finds the next syncpoint
            // itself, if there is one.
            self.data.clear();
        }
    }

    fn headers(&self) -> &[u8] {
        &self.headers
    }

    /// The stream since the latest syncpoint. A trailing partial frame is
    /// completed by the chunks that follow.
    fn latest(&self) -> &[u8] {
        &self.data
    }
}

#[cfg(test)]
mod tests {
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpStream,
        time::{Duration, sleep},
    };

    use super::{JoinCache, Relay, SYNCPOINT};

    const HEADERS: &[u8] = b"nut/multimedia container\0headers";

    /// A syncpoint followed by the data of one frame.
    fn frame(tag: u8) -> Vec<u8> {
        [SYNCPOINT.as_slice(), &[tag; 40]].concat()
    }

    fn joined(cache: &JoinCache) -> Vec<u8> {
        [cache.headers(), cache.latest()].concat()
    }

    #[test]
    fn cache_restarts_at_each_syncpoint() {
        let stream = [HEADERS, &frame(1), &frame(2), &frame(3)].concat();

        // Chunks of any size have to give the same result, including those
        // that split a start code.
        for size in [1, 3, 7, 11, 48, stream.len()] {
            let mut cache = JoinCache::default();

            for chunk in stream.chunks(size) {
                cache.push(chunk);
            }

            assert_eq!(joined(&cache), [HEADERS, &frame(3)].concat(), "{size}");
        }
    }

    #[test]
    fn cache_keeps_everything_until_the_first_syncpoint() {
        let mut cache = JoinCache::default();

        cache.push(HEADERS);

        assert_eq!(joined(&cache), HEADERS);
    }

    #[test]
    fn cache_keeps_the_frame_that_is_still_arriving() {
        let mut cache = JoinCache::default();
        let latest = frame(2);

        cache.push(&[HEADERS, &frame(1), &latest[..20]].concat());
        cache.push(&latest[20..30]);

        assert_eq!(joined(&cache), [HEADERS, &latest[..30]].concat());
    }

    #[tokio::test]
    async fn consumer_receives_the_stream_from_the_latest_syncpoint() {
        let relay = Relay::start().await.unwrap();
        let mut capture = TcpStream::connect(("127.0.0.1", relay.ingest_port))
            .await
            .unwrap();

        capture.write_all(HEADERS).await.unwrap();
        capture.write_all(&frame(1)).await.unwrap();
        capture.write_all(&frame(2)).await.unwrap();
        // Let the relay read what was sent before the consumer connects.
        sleep(Duration::from_millis(200)).await;

        let mut consumer = TcpStream::connect(("127.0.0.1", relay.serve_port))
            .await
            .unwrap();

        sleep(Duration::from_millis(200)).await;
        capture.write_all(&frame(3)).await.unwrap();
        drop(capture);

        let mut received = Vec::new();

        consumer.read_to_end(&mut received).await.unwrap();

        assert_eq!(received, [HEADERS, &frame(2), &frame(3)].concat());
    }
}
