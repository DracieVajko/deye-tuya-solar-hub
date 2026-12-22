//! Solar Hub core: canonical model, configuration, storage and the
//! deterministic rule engine shared by the hub, the connectors and the MCP
//! server.

pub mod config;
pub mod error;
pub mod metric;
pub mod model;
pub mod rules;
pub mod store;

pub use config::Config;
pub use error::{CoreError, Result};
pub use metric::{CanonicalMetric, MetricUnit};
pub use model::{
    Capability, Command, CommandOutcome, CommandRequest, Device, DeviceKind, Health, HealthState,
    Measurement, Quality, SourceKind,
};
