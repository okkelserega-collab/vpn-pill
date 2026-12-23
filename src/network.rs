use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use eframe::egui;
use serde::Deserialize;
use tokio::sync::mpsc;

const REFRESH_INTERVAL: Duration = Duration::from_secs(5);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(3);
const DEFAULT_HOME_COUNTRY: &str = "RU";
const IPINFO_URL: &str = "https://ipinfo.io/json";
const IP_API_URL: &str = "http://ip-api.com/json/";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VpnStatus {
    Checking,
    Connected,
    Disconnected,
}

#[derive(Debug, Clone)]
pub struct NetworkState {
    pub vpn_status: VpnStatus,
    pub ip: String,
    pub country: String,
    pub is_refreshing: bool,
}

impl Default for NetworkState {
    fn default() -> Self {
        Self {
            vpn_status: VpnStatus::Checking,
            ip: "Checking...".to_string(),
            country: String::new(),
            is_refreshing: true,
        }
    }
}

#[derive(Debug, Clone)]
struct GeoInfo {
    ip: String,
    country: String,
}

#[derive(Debug, Deserialize)]
struct IpInfoResponse {
    ip: Option<String>,
    country: Option<String>,
}

#[derive(Debug, Deserialize)]
struct IpApiResponse {
    status: Option<String>,
    query: Option<String>,
    #[serde(rename = "countryCode")]
    country_code: Option<String>,
}

/// Spawns the background Tokio task that checks local tunnel interfaces and external IP/geo
/// every 5 seconds or immediately whenever a manual refresh signal is received.
pub fn spawn_monitor(
    handle: &tokio::runtime::Handle,
    state: Arc<Mutex<NetworkState>>,
    mut refresh_rx: mpsc::UnboundedReceiver<()>,
    egui_ctx: egui::Context,
) {
    let home_country = std::env::var("VPN_HOME_COUNTRY")
        .ok()
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| s.len() == 2)
        .unwrap_or_else(|| DEFAULT_HOME_COUNTRY.to_string());

    handle.spawn(async move {
        let mut baseline_country: Option<String> = None;

        // Run initial check immediately on startup.
        run_check(&state, &egui_ctx, &home_country, &mut baseline_country, true).await;

        loop {
            tokio::select! {
                _ = tokio::time::sleep(REFRESH_INTERVAL) => {
                    run_check(&state, &egui_ctx, &home_country, &mut baseline_country, false).await;
                }
                msg = refresh_rx.recv() => {
                    if msg.is_none() {
                        break;
                    }
                    // Coalesce burst clicks into a single immediate refresh.
                    while refresh_rx.try_recv().is_ok() {}
                    run_check(&state, &egui_ctx, &home_country, &mut baseline_country, true).await;
                }
            }
        }
    });
}

async fn run_check(
    state: &Arc<Mutex<NetworkState>>,
    egui_ctx: &egui::Context,
    home_country: &str,
    baseline_country: &mut Option<String>,
    show_checking_indicator: bool,
) {
    if show_checking_indicator {
        if let Ok(mut guard) = state.lock() {
            guard.is_refreshing = true;
        }
        egui_ctx.request_repaint();
    }

    // Run local network interface scan and external IP lookup concurrently.
    let (iface_result, geo_result) = tokio::join!(
        tokio::task::spawn_blocking(detect_vpn_interface),
        fetch_ip_and_geo()
    );

    let active_tunnel = iface_result.ok().flatten();

    let (ip, country) = match geo_result {
        Ok(info) => (info.ip, info.country),
        Err(_) => (String::new(), String::new()),
    };

    // Record baseline country if started without a tunnel and within the configured home region.
    if baseline_country.is_none() && active_tunnel.is_none() && !country.is_empty() {
        if country.eq_ignore_ascii_case(home_country) {
            *baseline_country = Some(country.clone());
        }
    }

    let reference_country = baseline_country.as_deref().unwrap_or(home_country);
    let geo_indicates_vpn =
        !country.is_empty() && !country.eq_ignore_ascii_case(reference_country);

    let vpn_status = if active_tunnel.is_some() || geo_indicates_vpn {
        VpnStatus::Connected
    } else {
        VpnStatus::Disconnected
    };

    if let Ok(mut guard) = state.lock() {
        guard.vpn_status = vpn_status;
        if !ip.is_empty() {
            guard.ip = ip;
            guard.country = country;
        } else if guard.ip == "Checking..." {
            guard.ip = "Offline".to_string();
            guard.country.clear();
        }
        guard.is_refreshing = false;
    }

    egui_ctx.request_repaint();
}

/// Fetches external IPv4 address and 2-letter country code from ipinfo.io with fallback to ip-api.com.
/// Creates a fresh client per check so changes in OS system HTTP/SOCKS5 proxy settings and
/// tunnel routing take effect immediately without stale pooled sockets.
async fn fetch_ip_and_geo() -> Result<GeoInfo, String> {
    let client = reqwest::Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .connect_timeout(REQUEST_TIMEOUT)
        .user_agent("vpn-pill/1.0")
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    match fetch_from_ipinfo(&client).await {
        Ok(info) => {
            if info.ip.parse::<Ipv4Addr>().is_ok() {
                return Ok(info);
            }
            // If dual-stack returned an IPv6 address, prefer IPv4 from ip-api.com when available.
            if let Ok(v4_info) = fetch_from_ip_api(&client).await {
                return Ok(v4_info);
            }
            Ok(info)
        }
        Err(primary_err) => fetch_from_ip_api(&client)
            .await
            .map_err(|fallback_err| format!("ipinfo: {primary_err}; ip-api: {fallback_err}")),
    }
}

async fn fetch_from_ipinfo(client: &reqwest::Client) -> Result<GeoInfo, String> {
    let resp = client
        .get(IPINFO_URL)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?;

    let payload: IpInfoResponse = resp.json().await.map_err(|e| e.to_string())?;
    let ip = payload
        .ip
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "missing ip field".to_string())?;
    let country = payload
        .country
        .map(|s| s.trim().to_ascii_uppercase())
        .unwrap_or_default();

    Ok(GeoInfo { ip, country })
}

async fn fetch_from_ip_api(client: &reqwest::Client) -> Result<GeoInfo, String> {
    let resp = client
        .get(IP_API_URL)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?;

    let payload: IpApiResponse = resp.json().await.map_err(|e| e.to_string())?;
    if payload.status.as_deref() == Some("fail") {
        return Err("ip-api returned status=fail".to_string());
    }

    let ip = payload
        .query
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "missing query field".to_string())?;
    let country = payload
        .country_code
        .map(|s| s.trim().to_ascii_uppercase())
        .unwrap_or_default();

    Ok(GeoInfo { ip, country })
}

fn is_valid_tunnel_ipv4(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => !v4.is_loopback() && !v4.is_link_local() && !v4.is_unspecified(),
        IpAddr::V6(_) => false,
    }
}

/// Checks whether an active local VPN tunnel interface is present on the current OS.
#[cfg(target_os = "windows")]
fn detect_vpn_interface() -> Option<String> {
    let adapters = ipconfig::get_adapters().ok()?;

    for adapter in adapters {
        if adapter.oper_status() != ipconfig::OperStatus::IfOperStatusUp {
            continue;
        }

        let has_ipv4 = adapter
            .ip_addresses()
            .iter()
            .copied()
            .any(is_valid_tunnel_ipv4);
        if !has_ipv4 {
            continue;
        }

        let friendly = adapter.friendly_name();
        let description = adapter.description();

        if matches_windows_vpn_name(friendly) || matches_windows_vpn_name(description) {
            return Some(friendly.to_string());
        }
    }

    None
}

#[cfg(target_os = "windows")]
fn matches_windows_vpn_name(raw: &str) -> bool {
    let lower = raw.to_ascii_lowercase();

    // Ignore built-in Windows pseudo-tunneling adapters.
    if lower.contains("teredo") || lower.contains("isatap") || lower.contains("6to4") {
        return false;
    }

    const KEYWORDS: &[&str] = &[
        "wintun",
        "tap-windows",
        "wireguard",
        "amnezia",
        "sing-box",
        "singbox",
        "clash",
        "openvpn",
        "nordlynx",
        "mullvad",
        "protonvpn",
        "tailscale",
        "outline",
        "hiddify",
        "nekoray",
        "nekobox",
        "v2ray",
        "xray",
        "adguard vpn",
        "cloudflare warp",
        "fortinet",
        "cisco anyconnect",
        "globalprotect",
    ];

    if KEYWORDS.iter().any(|kw| lower.contains(kw)) {
        return true;
    }

    // Match standalone tunnel interface tokens (e.g. "tun", "tun0", "wg", "wg0", "tap0").
    lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|tok| !tok.is_empty())
        .any(|tok| {
            matches!(tok, "tun" | "tap" | "wg")
                || has_prefix_plus_digits(tok, "tun")
                || has_prefix_plus_digits(tok, "tap")
                || has_prefix_plus_digits(tok, "wg")
        })
}

#[cfg(target_os = "windows")]
fn has_prefix_plus_digits(token: &str, prefix: &str) -> bool {
    token
        .strip_prefix(prefix)
        .map(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
        .unwrap_or(false)
}

#[cfg(target_os = "macos")]
fn detect_vpn_interface() -> Option<String> {
    use std::collections::HashSet;

    let interfaces = if_addrs::get_if_addrs().ok()?;
    let mut utun_with_ipv4: HashSet<String> = HashSet::new();

    for iface in interfaces {
        if iface.is_loopback() || !is_valid_tunnel_ipv4(iface.ip()) {
            continue;
        }

        let name = iface.name.as_str();
        if name.starts_with("tun") || name.starts_with("tap") || name.starts_with("wg") {
            return Some(iface.name);
        }

        if name.starts_with("utun") {
            utun_with_ipv4.insert(iface.name);
        }
    }

    if utun_with_ipv4.is_empty() {
        return None;
    }

    // Filter out macOS system utun interfaces (iCloud Private Relay, Continuity, etc.)
    // by requiring an active default / full-tunnel IPv4 route (0.0.0.0/0 or 0/1 + 128.0/1).
    let routed_ifaces = macos_default_route_interfaces();
    for iface in routed_ifaces {
        if utun_with_ipv4.contains(&iface) {
            return Some(iface);
        }
    }

    None
}

#[cfg(target_os = "macos")]
fn macos_default_route_interfaces() -> Vec<String> {
    use std::process::Command;

    let output = match Command::new("/usr/sbin/netstat")
        .args(["-rn", "-f", "inet"])
        .output()
    {
        Ok(out) if out.status.success() => out,
        _ => return Vec::new(),
    };

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut result = Vec::new();

    for line in stdout.lines() {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 4 {
            continue;
        }

        let destination = cols[0];
        let flags = cols[2];

        let is_default_or_full_tunnel = matches!(
            destination,
            "default" | "0.0.0.0/0" | "0.0.0.0" | "0/1" | "0.0.0.0/1" | "128.0/1" | "128.0.0.0/1"
        );

        // Require the route to be Up ('U') and not a blackhole/reject route.
        let is_active_route = flags.contains('U') && !flags.contains('B') && !flags.contains('R');

        if is_default_or_full_tunnel && is_active_route {
            // In macOS `netstat -rn -f inet`, Netif is column 3 (or 5 in older formats).
            for &col in &cols[3..] {
                if col.starts_with("utun")
                    || col.starts_with("tun")
                    || col.starts_with("tap")
                    || col.starts_with("wg")
                {
                    if !result.iter().any(|existing| existing == col) {
                        result.push(col.to_string());
                    }
                    break;
                }
            }
        }
    }

    result
}

#[cfg(all(unix, not(target_os = "macos")))]
fn detect_vpn_interface() -> Option<String> {
    let interfaces = if_addrs::get_if_addrs().ok()?;

    for iface in interfaces {
        if iface.is_loopback() || !is_valid_tunnel_ipv4(iface.ip()) {
            continue;
        }

        let name = iface.name.as_str();
        if name.starts_with("tun") || name.starts_with("tap") || name.starts_with("wg") {
            return Some(iface.name);
        }
    }

    None
}
