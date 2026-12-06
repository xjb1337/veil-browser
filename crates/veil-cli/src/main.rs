use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;

use clap::{Parser, Subcommand};
use uuid::Uuid;
use veil_api::spawn_api_server;
use veil_core::{CreateProfileRequest, OsType, ProxyConfig, ProxyProtocol, StartProfileOptions};
use veil_launcher::ProfileManager;
use veil_storage::{default_data_dir, Storage};

#[derive(Debug, Parser)]
#[command(name = "veil", version, about = "Veil Browser CLI & Automation Server")]
struct Cli {
    /// Custom data directory path (overrides default local data dir)
    #[arg(long, global = true)]
    data_dir: Option<PathBuf>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Run the persistent local REST API server
    Serve {
        #[arg(long, default_value_t = 47890)]
        port: u16,
    },
    /// Manage browser profiles
    Profiles {
        #[command(subcommand)]
        action: ProfileAction,
    },
    /// Manage Chromium/Chrome kernels
    Kernels {
        #[command(subcommand)]
        action: KernelAction,
    },
    /// Probe exit IP and geo traits through a proxy
    ProxyProbe {
        #[arg(long, default_value = "direct")]
        protocol: String,
        #[arg(long, default_value = "")]
        host: String,
        #[arg(long, default_value_t = 0)]
        port: u16,
        #[arg(long)]
        username: Option<String>,
        #[arg(long)]
        password: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
enum ProfileAction {
    List,
    Create {
        #[arg(long)]
        name: String,
        #[arg(long, default_value = "Default")]
        group: String,
        #[arg(long, default_value = "windows")]
        os: String,
        #[arg(long)]
        seed: Option<u64>,
        #[arg(long)]
        start_url: Option<String>,
    },
    Delete {
        id: Uuid,
    },
    Start {
        id: Uuid,
        #[arg(long)]
        cdp: bool,
        #[arg(long)]
        headless: bool,
        #[arg(long)]
        url: Option<String>,
    },
    Stop {
        id: Uuid,
    },
}

#[derive(Debug, Subcommand)]
enum KernelAction {
    List,
    Scan,
}

fn parse_os(s: &str) -> OsType {
    match s.to_ascii_lowercase().as_str() {
        "macos" | "mac" => OsType::MacOS,
        "linux" => OsType::Linux,
        _ => OsType::Windows,
    }
}

fn parse_protocol(s: &str) -> ProxyProtocol {
    match s.to_ascii_lowercase().as_str() {
        "http" => ProxyProtocol::Http,
        "https" => ProxyProtocol::Https,
        "socks5" => ProxyProtocol::Socks5,
        _ => ProxyProtocol::Direct,
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let cli = Cli::parse();
    let data_dir = cli.data_dir.unwrap_or_else(default_data_dir);
    let storage = Storage::open(&data_dir)?;
    let manager = Arc::new(ProfileManager::new(storage));
    let _ = manager.ensure_kernels_discovered();

    match cli.command {
        Commands::Serve { port } => {
            let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
            let bound = spawn_api_server(manager.clone(), addr).await?;
            println!("Veil API listening on http://{bound}");
            tokio::signal::ctrl_c().await?;
            manager.shutdown_all().await;
        }
        Commands::Profiles { action } => match action {
            ProfileAction::List => {
                let items = manager.list_profiles().await?;
                println!("{}", serde_json::to_string_pretty(&items)?);
            }
            ProfileAction::Create {
                name,
                group,
                os,
                seed,
                start_url,
            } => {
                let profile = manager.create_profile(CreateProfileRequest {
                    name,
                    group_name: group,
                    notes: String::new(),
                    proxy: ProxyConfig::default(),
                    fingerprint: None,
                    os: parse_os(&os),
                    seed,
                    browser_major: None,
                    kernel_id: None,
                    extensions: vec![],
                    start_url,
                })?;
                println!("{}", serde_json::to_string_pretty(&profile)?);
            }
            ProfileAction::Delete { id } => {
                manager.delete_profile(id).await?;
                println!("Deleted profile {id}");
            }
            ProfileAction::Start {
                id,
                cdp,
                headless,
                url,
            } => {
                let status = manager
                    .start_profile(
                        id,
                        StartProfileOptions {
                            enable_cdp: cdp,
                            start_url: url,
                            headless,
                        },
                    )
                    .await?;
                println!("{}", serde_json::to_string_pretty(&status)?);
                println!("Press Ctrl+C to stop profile and clean up proxy...");
                tokio::signal::ctrl_c().await?;
                manager.stop_profile(id).await?;
            }
            ProfileAction::Stop { id } => {
                manager.stop_profile(id).await?;
                println!("Stopped profile {id}");
            }
        },
        Commands::Kernels { action } => match action {
            KernelAction::List => {
                let list = manager.list_kernels()?;
                println!("{}", serde_json::to_string_pretty(&list)?);
            }
            KernelAction::Scan => {
                let list = manager.rescan_kernels()?;
                println!("{}", serde_json::to_string_pretty(&list)?);
            }
        },
        Commands::ProxyProbe {
            protocol,
            host,
            port,
            username,
            password,
        } => {
            let res = manager
                .probe_proxy(&ProxyConfig {
                    protocol: parse_protocol(&protocol),
                    host,
                    port,
                    username,
                    password,
                    sync_geo: true,
                })
                .await?;
            println!("{}", serde_json::to_string_pretty(&res)?);
        }
    }

    Ok(())
}
