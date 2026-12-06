use std::path::Path;

use veil_core::{KernelKind, Profile, ProxyProtocol, StartProfileOptions, StealthMode, WebRtcMode};

pub struct LaunchArgsInput<'a> {
    pub profile: &'a Profile,
    pub user_data_dir: &'a Path,
    pub runtime_ext_dir: &'a Path,
    pub native_patch_config: &'a Path,
    pub kernel_kind: KernelKind,
    pub local_proxy_port: Option<u16>,
    pub cdp_port: Option<u16>,
    pub options: &'a StartProfileOptions,
    /// When CDP stealth injection will navigate after applying document_start scripts, defer start URL to CDP.
    pub defer_start_url_to_cdp: bool,
}

/// Build Chromium launch flags ensuring isolation, leak protection, and stealth hook routing.
pub fn build_launch_args(input: LaunchArgsInput<'_>) -> Vec<String> {
    let fp = &input.profile.fingerprint;
    let mut args = vec![
        format!("--user-data-dir={}", input.user_data_dir.display()),
        "--no-first-run".to_string(),
        "--no-default-browser-check".to_string(),
        "--disable-blink-features=AutomationControlled".to_string(),
        "--disable-background-networking".to_string(),
        "--disable-sync".to_string(),
        "--metrics-recording-only".to_string(),
        "--disable-component-update".to_string(),
        format!("--window-size={},{}", fp.screen_width, fp.screen_height),
        format!("--user-agent={}", fp.user_agent),
    ];

    if let Some(primary_lang) = fp.languages.first() {
        args.push(format!("--lang={primary_lang}"));
    }

    match fp.webrtc_mode {
        WebRtcMode::Disabled => {
            args.push("--force-webrtc-ip-handling-policy=disable_non_proxied_udp".to_string());
            args.push("--enforce-webrtc-ip-permission-check".to_string());
        }
        WebRtcMode::Altered => {
            args.push("--force-webrtc-ip-handling-policy=default_public_interface_only".to_string());
        }
        WebRtcMode::Real => {}
    }

    if input.profile.proxy.protocol != ProxyProtocol::Direct {
        if let Some(port) = input.local_proxy_port {
            args.push(format!("--proxy-server=http://127.0.0.1:{port}"));
            // Prevent local DNS leaks by forcing Chromium to forward DNS resolution through the proxy.
            args.push("--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1".to_string());
        }
    }

    if input.options.headless {
        args.push("--headless=new".to_string());
    }

    if let Some(cdp_port) = input.cdp_port {
        args.push(format!("--remote-debugging-port={cdp_port}"));
        args.push("--remote-allow-origins=*".to_string());
    }

    match input.kernel_kind {
        KernelKind::PatchedChromium => {
            args.push(format!(
                "--veil-fingerprint-config={}",
                input.native_patch_config.display()
            ));
        }
        KernelKind::ChromiumForTesting => {
            let mut ext_paths = Vec::new();
            if fp.stealth_mode == StealthMode::Spoofed {
                ext_paths.push(input.runtime_ext_dir.display().to_string());
            }
            for ext in &input.profile.extensions {
                if !ext.trim().is_empty() {
                    ext_paths.push(ext.trim().to_string());
                }
            }
            if !ext_paths.is_empty() {
                args.push(format!("--load-extension={}", ext_paths.join(",")));
            }
        }
        KernelKind::StandardChrome => {
            // Branded Chrome 137+ disables --load-extension; stealth injection runs through CDP.
        }
    }

    if !input.defer_start_url_to_cdp {
        if let Some(url) = input
            .options
            .start_url
            .as_deref()
            .or(input.profile.start_url.as_deref())
            .filter(|s| !s.trim().is_empty())
        {
            args.push(url.trim().to_string());
        }
    } else {
        args.push("about:blank".to_string());
    }

    args
}
