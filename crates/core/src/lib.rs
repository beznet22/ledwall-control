//! Core domain logic (ARCH §6/§7/§8): catalogue, zone partitioning,
//! settings model. No libobs/Qt dependencies — headless-testable.
//! GUI and operator-API are thin frontends over these types (§14A.3).

pub mod builder;
pub mod catalogue;
pub mod settings;
pub mod sync;
pub mod update;
pub mod zones;

pub use update::{is_newer, parse_version};

pub use sync::{evaluate_sync, SyncReport};

pub use catalogue::{Catalogue, CabinetModel, LayoutPreset};
pub use settings::{LayoutChoice, Settings, SourceKind, SETTINGS_SCHEMA};
pub use zones::{partition_zones, ZoneSpan};
