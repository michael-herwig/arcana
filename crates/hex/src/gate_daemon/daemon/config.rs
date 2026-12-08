//! `<config dir>/hex/gate.toml`: the port, the host mode and the extra hosts.

use crate::paths::Dirs;
use serde::Deserialize;

use super::{Error, read_state};
use crate::gate_daemon::state::{HostMode, StaticConfig};

/// The most bytes of `gate.toml` read.
const LIMIT: usize = 64 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    port: Option<u16>,
    host: Option<Host>,
    #[serde(default)]
    allowed_host: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Host {
    Auto,
    Localhost,
}

/// The configuration: defaults where the file is absent.
pub(super) fn load(dirs: &Dirs) -> Result<StaticConfig, Error> {
    let path = dirs.config().join("gate.toml");
    let Some(bytes) = read_state(&path, LIMIT)? else {
        return Ok(StaticConfig::default());
    };
    let invalid = |message: String| Error::ConfigInvalid {
        path: path.clone(),
        message,
    };
    let text = String::from_utf8(bytes).map_err(|_| invalid("not UTF-8".to_owned()))?;
    let file: File = toml::from_str(&text).map_err(|error| invalid(error.to_string()))?;
    let defaults = StaticConfig::default();
    if file.port == Some(0) {
        return Err(invalid("`port` must be 1 to 65535".to_owned()));
    }
    Ok(StaticConfig {
        port: file.port.unwrap_or(defaults.port),
        host_mode: match file.host {
            Some(Host::Localhost) => HostMode::Localhost,
            Some(Host::Auto) | None => defaults.host_mode,
        },
        allowed_hosts: file.allowed_host,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_key_is_refused() {
        assert!(toml::from_str::<File>("port = 1\nbogus = 2\n").is_err());
        assert!(toml::from_str::<File>("host = \"auto\"\nallowed_host = [\"a:1\"]\n").is_ok());
    }
}
