//! The kit's models behind the `GateState` traits, shared by the contract
//! test, the pipelines' tests and the debug page server.

use std::sync::{Arc, Mutex, PoisonError};

use hex::gate_daemon::origin;
use hex::gate_daemon::state::{
    AuditLog, Config, GateState, HandleError, Pairings, Receipt, Registry, SessionRef, Signer,
    StaticConfig,
};
use hex_testkit::gate::{
    AuditChain, Forger, MemoryPairings, ScriptedRegistry, TYPE_CONSENT, TYPE_HELLO, TYPE_INPUT,
    TYPE_TRUST,
};
use serde_json::Value;

pub(crate) struct Sessions(pub(crate) Arc<ScriptedRegistry>);

impl Registry for Sessions {
    fn session(&self, server_id: &str) -> Option<SessionRef> {
        self.0.port_of(server_id).map(|port| SessionRef {
            server_id: server_id.to_owned(),
            port,
        })
    }
}

pub(crate) struct Browsers(pub(crate) Arc<MemoryPairings>);

impl Pairings for Browsers {
    fn paired(&self) -> bool {
        self.0.paired()
    }
}

/// Signs the four envelope types and nothing else, as the daemon's signer does.
pub(crate) struct KeySigner(pub(crate) Forger);

impl Signer for KeySigner {
    fn kid(&self) -> Option<String> {
        Some(self.0.kid().to_owned())
    }

    fn sign(&self, payload_type: &str, body: &[u8]) -> Result<Vec<u8>, HandleError> {
        if [TYPE_INPUT, TYPE_CONSENT, TYPE_HELLO, TYPE_TRUST].contains(&payload_type) {
            Ok(self.0.sign(payload_type, body))
        } else {
            Err(HandleError(format!(
                "not a gate payload type: {payload_type}"
            )))
        }
    }
}

pub(crate) struct Chained(pub(crate) Arc<Mutex<AuditChain>>);

impl AuditLog for Chained {
    fn append(&self, event: &str, fields: Value) -> Result<Receipt, HandleError> {
        let (seq, head) = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .append(event, &fields);
        Ok(Receipt { seq, head })
    }
}

/// The kit's models, kept so a test can read what the state wrote.
pub(crate) struct Fakes {
    pub(crate) registry: Arc<ScriptedRegistry>,
    pub(crate) pairings: Arc<MemoryPairings>,
    pub(crate) audit: Arc<Mutex<AuditChain>>,
    pub(crate) forger: Forger,
}

pub(crate) fn fakes(config: StaticConfig) -> (Arc<GateState>, Fakes) {
    let fakes = Fakes {
        registry: Arc::new(ScriptedRegistry::new()),
        pairings: Arc::new(MemoryPairings::new()),
        audit: Arc::new(Mutex::new(AuditChain::new())),
        forger: Forger::new("contract"),
    };
    let config: Arc<dyn Config> = Arc::new(config);
    let state = GateState {
        registry: Arc::new(Sessions(Arc::clone(&fakes.registry))),
        pairings: Arc::new(Browsers(Arc::clone(&fakes.pairings))),
        signer: Arc::new(KeySigner(fakes.forger.clone())),
        audit: Arc::new(Chained(Arc::clone(&fakes.audit))),
        hosts: Arc::new(origin::ConfiguredHosts::new(Arc::clone(&config))),
        config,
    };
    (Arc::new(state), fakes)
}
