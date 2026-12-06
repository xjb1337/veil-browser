pub mod args;
pub mod cdp;
pub mod kernel;
pub mod manager;

pub use kernel::{discover_system_kernels, infer_kernel_kind, probe_binary_version};
pub use manager::ProfileManager;
