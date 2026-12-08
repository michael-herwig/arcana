//! The origin listener's sockets: `127.0.0.1` and `[::1]` on one port.

use std::fmt;
use std::io;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};

use tokio::net::TcpListener;

/// Why the origin listener could not bind.
#[derive(Debug)]
pub enum BindError {
    /// Another process holds the port on one of the two families.
    PortInUse {
        /// The port asked for.
        port: u16,
    },
    /// The system keeps the port back (a Windows excluded range).
    PortExcluded {
        /// The port asked for.
        port: u16,
    },
    /// Any other failure of the system call.
    Io(io::Error),
}

impl BindError {
    /// The stable name the command surface reports.
    #[must_use]
    pub fn slug(&self) -> &'static str {
        match self {
            Self::PortInUse { .. } => "port_in_use",
            Self::PortExcluded { .. } => "port_excluded",
            Self::Io(_) => "bind_failed",
        }
    }
}

impl fmt::Display for BindError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PortInUse { port } => write!(f, "port {port} is in use on the loopback"),
            Self::PortExcluded { port } => {
                write!(f, "port {port} is excluded by the system")
            }
            Self::Io(error) => write!(f, "cannot bind the origin listener: {error}"),
        }
    }
}

impl std::error::Error for BindError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

/// The bound sockets of the origin listener: IPv4 loopback, and IPv6
/// loopback where the host has one.
#[derive(Debug)]
pub struct Listeners {
    v4: TcpListener,
    v6: Option<TcpListener>,
}

impl Listeners {
    /// The bound addresses, IPv4 first.
    #[must_use]
    pub fn addrs(&self) -> Vec<SocketAddr> {
        std::iter::once(&self.v4)
            .chain(self.v6.as_ref())
            .filter_map(|listener| listener.local_addr().ok())
            .collect()
    }

    pub(super) fn into_vec(self) -> Vec<TcpListener> {
        std::iter::once(self.v4).chain(self.v6).collect()
    }
}

fn classify(error: io::Error, port: u16) -> BindError {
    match error.kind() {
        io::ErrorKind::AddrInUse => BindError::PortInUse { port },
        #[cfg(windows)]
        io::ErrorKind::PermissionDenied => BindError::PortExcluded { port },
        _ => BindError::Io(error),
    }
}

/// Binds `127.0.0.1:<port>` and `[::1]:<port>`. A port held on either family
/// is [`BindError::PortInUse`] and leaves nothing bound. A host with no IPv6
/// loopback keeps IPv4 alone, because nothing can bind `::1` there.
///
/// # Errors
/// [`BindError`] when the port is held or excluded, or the system refuses.
pub async fn bind(port: u16) -> Result<Listeners, BindError> {
    let v4 = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
        .await
        .map_err(|error| classify(error, port))?;
    let bound = v4.local_addr().map_err(BindError::Io)?.port();
    let v6 = match TcpListener::bind((Ipv6Addr::LOCALHOST, bound)).await {
        Ok(listener) => Some(listener),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::AddrNotAvailable | io::ErrorKind::Unsupported
            ) =>
        {
            None
        }
        Err(error) => return Err(classify(error, bound)),
    };
    Ok(Listeners { v4, v6 })
}
