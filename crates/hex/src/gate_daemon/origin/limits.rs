//! The listener's limits and the numbers the socket modules share with it.

use std::time::Duration;

/// The close code of a socket whose outbound queue overflowed.
pub const WS_SLOW_CONSUMER: u16 = 4008;

/// What a connection and its requests may cost. Every field has a default
/// that is the contract; a test shortens one to reach its edge quickly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// How long a connection may take to send its request headers.
    pub header_read_timeout: Duration,
    /// The most bytes of request line and headers read.
    pub max_header_bytes: usize,
    /// The most connections served at once, across both address families.
    pub max_connections: usize,
    /// The most body bytes a gate API reads.
    pub max_body_bytes: usize,
    /// The largest message a browser may send on a socket.
    pub ws_client_message_bytes: usize,
    /// The largest message the daemon sends on a socket.
    pub ws_server_message_bytes: usize,
    /// Frames a socket may queue per direction.
    pub ws_queue_frames: usize,
    /// Bytes a socket may queue per direction.
    pub ws_queue_bytes: usize,
    /// How long a drain waits before it aborts what is still connected.
    pub drain_abort: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            header_read_timeout: Duration::from_secs(10),
            max_header_bytes: 16 * 1024,
            max_connections: 64,
            max_body_bytes: 16 * 1024,
            ws_client_message_bytes: 16 * 1024,
            ws_server_message_bytes: 256 * 1024,
            ws_queue_frames: 1024,
            ws_queue_bytes: 4 * 1024 * 1024,
            drain_abort: Duration::from_secs(5),
        }
    }
}
