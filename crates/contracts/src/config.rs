use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::net::{DEFAULT_CONTROL_PIPE_NAME, DEFAULT_PROXY_OVERRIDE, DEFAULT_PROXY_PORT};

/// Zielspeicher für das öffentliche lokale Root-CA-Zertifikat.
/// Standard ist gemäß Projektentscheidung `LocalMachineRoot` (systemweit, per UAC-Helper).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaStoreScope {
    LocalMachineRoot,
    CurrentUserRoot,
}

impl Default for CaStoreScope {
    fn default() -> Self {
        Self::LocalMachineRoot
    }
}

impl CaStoreScope {
    pub const fn requires_uac(self) -> bool {
        matches!(self, Self::LocalMachineRoot)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub proxy_port: u16,
    pub auto_start_windows: bool,
    pub manage_system_proxy: bool,
    /// Kosmetisches Filtern (CSS-Injection): Standardmäßig EIN.
    pub cosmetic_filtering_enabled: bool,
    pub https_inspection_enabled: bool,
    pub ca_store_scope: CaStoreScope,
    pub list_update_interval_hours: u32,
    pub control_pipe_name: String,
    pub proxy_override: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            proxy_port: DEFAULT_PROXY_PORT,
            auto_start_windows: false,
            manage_system_proxy: true,
            cosmetic_filtering_enabled: true,
            https_inspection_enabled: true,
            ca_store_scope: CaStoreScope::LocalMachineRoot,
            list_update_interval_hours: 24,
            control_pipe_name: DEFAULT_CONTROL_PIPE_NAME.to_string(),
            proxy_override: DEFAULT_PROXY_OVERRIDE.to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UserRuleKind {
    AllowDomain,
    BlockDomain,
    CustomAdblock,
    DisableCosmeticDomain,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserRule {
    pub id: String,
    pub kind: UserRuleKind,
    pub value: String,
    pub enabled: bool,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilterListFormat {
    Adblock,
    Hosts,
    Auto,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilterListEntry {
    pub id: String,
    pub name: String,
    pub url: String,
    pub format: FilterListFormat,
    pub enabled: bool,
    pub builtin: bool,
    pub rule_count: usize,
    pub last_updated: Option<DateTime<Utc>>,
    pub etag: Option<String>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BypassCategory {
    Banking,
    Payment,
    WindowsUpdate,
    Auth,
    GamingAntiCheat,
    UserCustom,
    AutoPinningFallback,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BypassEntry {
    pub pattern: String,
    pub category: BypassCategory,
    pub enabled: bool,
    pub builtin: bool,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub schema_version: u32,
    pub settings: AppSettings,
    pub filter_lists: Vec<FilterListEntry>,
    pub user_rules: Vec<UserRule>,
    pub bypass_entries: Vec<BypassEntry>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            schema_version: 4,
            settings: AppSettings::default(),
            filter_lists: default_filter_lists(),
            user_rules: default_user_rules(),
            bypass_entries: default_bypass_entries(),
        }
    }
}

pub fn default_user_rules() -> Vec<UserRule> {
    let entries: &[(&str, &str, &str)] = &[
        // Spotify
        (
            "builtin-allow-spotify-com",
            "spotify.com",
            "Spotify Whitelist (Login & Wiedergabe)",
        ),
        (
            "builtin-allow-scdn-co",
            "scdn.co",
            "Spotify Whitelist (Login & Wiedergabe)",
        ),
        (
            "builtin-allow-spotifycdn-com",
            "spotifycdn.com",
            "Spotify Whitelist (Login & Wiedergabe)",
        ),
        (
            "builtin-allow-spotify-net",
            "spotify.net",
            "Spotify Whitelist (Login & Wiedergabe)",
        ),
        (
            "builtin-allow-spotify-akamai",
            "audio-ak-spotify-com.akamaized.net",
            "Spotify Whitelist (Login & Wiedergabe)",
        ),
        // Discord
        ("builtin-allow-discord-com", "discord.com", "Discord Whitelist"),
        ("builtin-allow-discord-gg", "discord.gg", "Discord Whitelist"),
        (
            "builtin-allow-discordapp-com",
            "discordapp.com",
            "Discord Whitelist",
        ),
        (
            "builtin-allow-discordapp-net",
            "discordapp.net",
            "Discord Whitelist",
        ),
        (
            "builtin-allow-discord-media",
            "discord.media",
            "Discord Whitelist",
        ),
        // TeamSpeak
        ("builtin-allow-teamspeak-com", "teamspeak.com", "TeamSpeak Whitelist"),
        ("builtin-allow-teamspeak-de", "teamspeak.de", "TeamSpeak Whitelist"),
        (
            "builtin-allow-myteamspeak-com",
            "myteamspeak.com",
            "TeamSpeak Whitelist",
        ),
        (
            "builtin-allow-teamspeak-services-com",
            "teamspeak-services.com",
            "TeamSpeak Whitelist",
        ),
        // Messenger & Video-Calls
        (
            "builtin-allow-whatsapp-net",
            "whatsapp.net",
            "Messenger & Video-Calls",
        ),
        (
            "builtin-allow-whatsapp-com",
            "whatsapp.com",
            "Messenger & Video-Calls",
        ),
        (
            "builtin-allow-telegram-org",
            "telegram.org",
            "Messenger & Video-Calls",
        ),
        (
            "builtin-allow-signal-org",
            "signal.org",
            "Messenger & Video-Calls",
        ),
        (
            "builtin-allow-teams-microsoft-com",
            "teams.microsoft.com",
            "Messenger & Video-Calls",
        ),
        ("builtin-allow-zoom-us", "zoom.us", "Messenger & Video-Calls"),
        // Gaming-Kern
        (
            "builtin-allow-steampowered-com",
            "steampowered.com",
            "Gaming Whitelist (Steam)",
        ),
        (
            "builtin-allow-steamcommunity-com",
            "steamcommunity.com",
            "Gaming Whitelist (Steam)",
        ),
        (
            "builtin-allow-steamstatic-com",
            "steamstatic.com",
            "Gaming Whitelist (Steam)",
        ),
        (
            "builtin-allow-steamcontent-com",
            "steamcontent.com",
            "Gaming Whitelist (Steam)",
        ),
        (
            "builtin-allow-epicgames-com",
            "epicgames.com",
            "Gaming Whitelist (Epic)",
        ),
        (
            "builtin-allow-riotgames-com",
            "riotgames.com",
            "Gaming Whitelist (Riot)",
        ),
        (
            "builtin-allow-battle-net",
            "battle.net",
            "Gaming Whitelist (Battle.net)",
        ),
        (
            "builtin-allow-blizzard-com",
            "blizzard.com",
            "Gaming Whitelist (Blizzard)",
        ),
        ("builtin-allow-ea-com", "ea.com", "Gaming Whitelist (EA)"),
        (
            "builtin-allow-ubisoft-com",
            "ubisoft.com",
            "Gaming Whitelist (Ubisoft)",
        ),
        (
            "builtin-allow-rockstargames-com",
            "rockstargames.com",
            "Gaming Whitelist (Rockstar)",
        ),
        ("builtin-allow-gog-com", "gog.com", "Gaming Whitelist (GOG)"),
        (
            "builtin-allow-xboxlive-com",
            "xboxlive.com",
            "Gaming Whitelist (Xbox)",
        ),
        (
            "builtin-allow-minecraft-net",
            "minecraft.net",
            "Gaming Whitelist (Minecraft)",
        ),
        (
            "builtin-allow-mojang-com",
            "mojang.com",
            "Gaming Whitelist (Minecraft)",
        ),
        (
            "builtin-allow-roblox-com",
            "roblox.com",
            "Gaming Whitelist (Roblox)",
        ),
        (
            "builtin-allow-faceit-com",
            "faceit.com",
            "Gaming Whitelist (FACEIT)",
        ),
        // Twitch Chat & Login (nicht pauschal *.twitch.tv)
        (
            "builtin-allow-twitch-irc-ws",
            "irc-ws.chat.twitch.tv",
            "Twitch Chat & Login",
        ),
        (
            "builtin-allow-twitch-hermes",
            "hermes.twitch.tv",
            "Twitch Chat & Login",
        ),
        (
            "builtin-allow-twitch-pubsub",
            "pubsub-edge.twitch.tv",
            "Twitch Chat & Login",
        ),
        (
            "builtin-allow-twitch-passport",
            "passport.twitch.tv",
            "Twitch Chat & Login",
        ),
        (
            "builtin-allow-twitch-id",
            "id.twitch.tv",
            "Twitch Chat & Login",
        ),
        // Windows Connectivity
        (
            "builtin-allow-msftconnecttest-com",
            "msftconnecttest.com",
            "Windows Netzwerk-Check",
        ),
        (
            "builtin-allow-msftncsi-com",
            "msftncsi.com",
            "Windows Netzwerk-Check",
        ),
        // Passwort-Manager
        (
            "builtin-allow-1password-com",
            "1password.com",
            "Passwort-Manager",
        ),
        (
            "builtin-allow-bitwarden-com",
            "bitwarden.com",
            "Passwort-Manager",
        ),
        // Cloudflare Challenges & Access (Turnstile / Zero Trust)
        (
            "builtin-allow-challenges-cloudflare-com",
            "challenges.cloudflare.com",
            "Cloudflare Turnstile / Challenge",
        ),
        (
            "builtin-allow-cloudflareaccess-com",
            "cloudflareaccess.com",
            "Cloudflare Access / Auth",
        ),
    ];

    entries
        .iter()
        .map(|(id, domain, note)| UserRule {
            id: (*id).to_string(),
            kind: UserRuleKind::AllowDomain,
            value: (*domain).to_string(),
            enabled: true,
            note: Some((*note).to_string()),
        })
        .collect()
}

pub fn default_filter_lists() -> Vec<FilterListEntry> {
    vec![
        FilterListEntry {
            id: "easylist".to_string(),
            name: "EasyList".to_string(),
            url: "https://easylist.to/easylist/easylist.txt".to_string(),
            format: FilterListFormat::Adblock,
            enabled: true,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "easyprivacy".to_string(),
            name: "EasyPrivacy".to_string(),
            url: "https://easylist.to/easylist/easyprivacy.txt".to_string(),
            format: FilterListFormat::Adblock,
            enabled: true,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "easylist-germany".to_string(),
            name: "EasyList Germany".to_string(),
            url: "https://easylist.to/easylistgermany/easylistgermany.txt".to_string(),
            format: FilterListFormat::Adblock,
            enabled: true,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "hagezi-light".to_string(),
            name: "HaGeZi Multi Light".to_string(),
            url: "https://raw.githubusercontent.com/hagezi/dns-blocklists/main/hosts/light.txt"
                .to_string(),
            format: FilterListFormat::Hosts,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "oisd-big".to_string(),
            name: "OISD Big".to_string(),
            url: "https://big.oisd.nl/".to_string(),
            format: FilterListFormat::Auto,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "ublock-filters".to_string(),
            name: "uBlock Origin – Filters".to_string(),
            url: "https://ublockorigin.github.io/uAssetsCDN/filters/filters.min.txt".to_string(),
            format: FilterListFormat::Adblock,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "ublock-privacy".to_string(),
            name: "uBlock Origin – Privacy".to_string(),
            url: "https://ublockorigin.github.io/uAssetsCDN/filters/privacy.min.txt".to_string(),
            format: FilterListFormat::Adblock,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "ublock-badware".to_string(),
            name: "uBlock Origin – Badware Risks".to_string(),
            url: "https://ublockorigin.github.io/uAssetsCDN/filters/badware.min.txt".to_string(),
            format: FilterListFormat::Adblock,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "ublock-annoyances".to_string(),
            name: "uBlock Origin – Annoyances (Cookies & Popups)".to_string(),
            url: "https://ublockorigin.github.io/uAssetsCDN/filters/annoyances.min.txt"
                .to_string(),
            format: FilterListFormat::Adblock,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "adguard-base".to_string(),
            name: "AdGuard Base Filter".to_string(),
            url: "https://filters.adtidy.org/extension/ublock/filters/2.txt".to_string(),
            format: FilterListFormat::Adblock,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "adguard-tracking".to_string(),
            name: "AdGuard Tracking Protection".to_string(),
            url: "https://filters.adtidy.org/extension/ublock/filters/3.txt".to_string(),
            format: FilterListFormat::Adblock,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "adguard-annoyances".to_string(),
            name: "AdGuard Annoyances (Cookies & Overlays)".to_string(),
            url: "https://filters.adtidy.org/extension/ublock/filters/14.txt".to_string(),
            format: FilterListFormat::Adblock,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "adguard-german".to_string(),
            name: "AdGuard German Filter".to_string(),
            url: "https://filters.adtidy.org/extension/ublock/filters/6.txt".to_string(),
            format: FilterListFormat::Adblock,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "easylist-cookie".to_string(),
            name: "EasyList Cookie Notices (Fanboy)".to_string(),
            url: "https://secure.fanboy.co.nz/fanboy-cookiemonster.txt".to_string(),
            format: FilterListFormat::Adblock,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "fanboy-annoyance".to_string(),
            name: "Fanboy's Annoyance List".to_string(),
            url: "https://easylist.to/easylist/fanboy-annoyance.txt".to_string(),
            format: FilterListFormat::Adblock,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "peter-lowe".to_string(),
            name: "Peter Lowe's Ad & Tracking List".to_string(),
            url: "https://pgl.yoyo.org/adservers/serverlist.php?hostformat=adblockplus&showintro=1&mimetype=plaintext"
                .to_string(),
            format: FilterListFormat::Adblock,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "hagezi-pro".to_string(),
            name: "HaGeZi Multi PRO (Adblock)".to_string(),
            url: "https://raw.githubusercontent.com/hagezi/dns-blocklists/main/adblock/pro.txt"
                .to_string(),
            format: FilterListFormat::Adblock,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "hagezi-ultimate".to_string(),
            name: "HaGeZi Multi ULTIMATE (Aggressiv)".to_string(),
            url:
                "https://raw.githubusercontent.com/hagezi/dns-blocklists/main/adblock/ultimate.txt"
                    .to_string(),
            format: FilterListFormat::Adblock,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "hagezi-tif".to_string(),
            name: "HaGeZi Threat Intelligence (Malware/Phishing)".to_string(),
            url: "https://raw.githubusercontent.com/hagezi/dns-blocklists/main/adblock/tif.txt"
                .to_string(),
            format: FilterListFormat::Adblock,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
        FilterListEntry {
            id: "stevenblack-hosts".to_string(),
            name: "StevenBlack Unified Hosts (Adware + Malware)".to_string(),
            url: "https://raw.githubusercontent.com/StevenBlack/hosts/master/hosts".to_string(),
            format: FilterListFormat::Hosts,
            enabled: false,
            builtin: true,
            rule_count: 0,
            last_updated: None,
            etag: None,
            last_error: None,
        },
    ]
}

pub fn default_bypass_entries() -> Vec<BypassEntry> {
    let entries: &[(&str, BypassCategory, &str)] = &[
        // Banking (DE / International)
        ("*.sparkasse.de", BypassCategory::Banking, "Online-Banking"),
        ("*.deutsche-bank.de", BypassCategory::Banking, "Online-Banking"),
        ("*.commerzbank.de", BypassCategory::Banking, "Online-Banking"),
        ("*.ing.de", BypassCategory::Banking, "Online-Banking"),
        ("*.dkb.de", BypassCategory::Banking, "Online-Banking"),
        ("*.n26.com", BypassCategory::Banking, "Online-Banking"),
        ("*.volksbank.de", BypassCategory::Banking, "Online-Banking"),
        ("*.postbank.de", BypassCategory::Banking, "Online-Banking"),
        // Zahlungsanbieter
        ("*.paypal.com", BypassCategory::Payment, "Zahlungsanbieter"),
        ("*.paypalobjects.com", BypassCategory::Payment, "Zahlungsanbieter"),
        ("*.stripe.com", BypassCategory::Payment, "Zahlungsanbieter"),
        ("*.klarna.com", BypassCategory::Payment, "Zahlungsanbieter"),
        // Windows Update & Core OS
        ("*.windowsupdate.com", BypassCategory::WindowsUpdate, "Windows Update"),
        ("*.update.microsoft.com", BypassCategory::WindowsUpdate, "Windows Update"),
        ("*.delivery.mp.microsoft.com", BypassCategory::WindowsUpdate, "Windows Update"),
        // Microsoft & Google Auth
        ("login.microsoftonline.com", BypassCategory::Auth, "Microsoft Auth"),
        ("login.live.com", BypassCategory::Auth, "Microsoft Auth"),
        ("account.microsoft.com", BypassCategory::Auth, "Microsoft Auth"),
        ("accounts.google.com", BypassCategory::Auth, "Google Auth"),
        ("oauth2.googleapis.com", BypassCategory::Auth, "Google Auth"),
        // Gaming & Anti-Cheat
        ("*.steampowered.com", BypassCategory::GamingAntiCheat, "Steam"),
        ("*.steamcommunity.com", BypassCategory::GamingAntiCheat, "Steam"),
        ("*.steamcontent.com", BypassCategory::GamingAntiCheat, "Steam"),
        ("*.epicgames.com", BypassCategory::GamingAntiCheat, "Epic Games"),
        ("*.battlenet.com", BypassCategory::GamingAntiCheat, "Battle.net"),
        ("*.easyanticheat.net", BypassCategory::GamingAntiCheat, "Anti-Cheat"),
        ("*.battleye.com", BypassCategory::GamingAntiCheat, "Anti-Cheat"),
        // Spotify (Login, App & Pinning)
        (
            "*.spotify.com",
            BypassCategory::Auth,
            "Spotify (Login, App & Pinning)",
        ),
        (
            "*.scdn.co",
            BypassCategory::Auth,
            "Spotify (Login, App & Pinning)",
        ),
        (
            "*.spotifycdn.com",
            BypassCategory::Auth,
            "Spotify (Login, App & Pinning)",
        ),
        (
            "*.spotify.net",
            BypassCategory::Auth,
            "Spotify (Login, App & Pinning)",
        ),
        (
            "*.audio-ak-spotify-com.akamaized.net",
            BypassCategory::Auth,
            "Spotify (Login, App & Pinning)",
        ),
        // Kommunikation & Voice: Discord
        (
            "*.discord.com",
            BypassCategory::Auth,
            "Discord (App, Voice & Pinning)",
        ),
        (
            "*.discord.gg",
            BypassCategory::Auth,
            "Discord (App, Voice & Pinning)",
        ),
        (
            "*.discordapp.com",
            BypassCategory::Auth,
            "Discord (App, Voice & Pinning)",
        ),
        (
            "*.discordapp.net",
            BypassCategory::Auth,
            "Discord (App, Voice & Pinning)",
        ),
        (
            "*.discord.media",
            BypassCategory::Auth,
            "Discord (App, Voice & Pinning)",
        ),
        (
            "*.discordstatus.com",
            BypassCategory::Auth,
            "Discord (App, Voice & Pinning)",
        ),
        // Kommunikation & Voice: TeamSpeak
        ("*.teamspeak.com", BypassCategory::Auth, "TeamSpeak"),
        ("*.teamspeak.de", BypassCategory::Auth, "TeamSpeak"),
        ("*.myteamspeak.com", BypassCategory::Auth, "TeamSpeak"),
        (
            "*.teamspeak-services.com",
            BypassCategory::Auth,
            "TeamSpeak",
        ),
        // Messenger & Video-Calls
        (
            "*.whatsapp.net",
            BypassCategory::Auth,
            "Messenger & Video-Calls",
        ),
        (
            "*.whatsapp.com",
            BypassCategory::Auth,
            "Messenger & Video-Calls",
        ),
        (
            "*.telegram.org",
            BypassCategory::Auth,
            "Messenger & Video-Calls",
        ),
        (
            "*.signal.org",
            BypassCategory::Auth,
            "Messenger & Video-Calls",
        ),
        (
            "*.slack.com",
            BypassCategory::Auth,
            "Messenger & Video-Calls",
        ),
        (
            "*.slack-edge.com",
            BypassCategory::Auth,
            "Messenger & Video-Calls",
        ),
        (
            "*.teams.microsoft.com",
            BypassCategory::Auth,
            "Messenger & Video-Calls",
        ),
        (
            "*.teams.live.com",
            BypassCategory::Auth,
            "Messenger & Video-Calls",
        ),
        ("*.zoom.us", BypassCategory::Auth, "Messenger & Video-Calls"),
        // Gaming, Launcher & Anti-Cheat (Erweiterungen)
        ("*.steamstatic.com", BypassCategory::GamingAntiCheat, "Steam"),
        ("*.steam-api.com", BypassCategory::GamingAntiCheat, "Steam"),
        ("*.steamserver.net", BypassCategory::GamingAntiCheat, "Steam"),
        (
            "*.valvesoftware.com",
            BypassCategory::GamingAntiCheat,
            "Steam",
        ),
        (
            "*.epicgames.dev",
            BypassCategory::GamingAntiCheat,
            "Epic Games",
        ),
        (
            "*.unrealengine.com",
            BypassCategory::GamingAntiCheat,
            "Epic Games",
        ),
        (
            "*.ol.epicgames.com",
            BypassCategory::GamingAntiCheat,
            "Epic Games",
        ),
        (
            "*.battle.net",
            BypassCategory::GamingAntiCheat,
            "Battle.net / Blizzard",
        ),
        (
            "*.blizzard.com",
            BypassCategory::GamingAntiCheat,
            "Battle.net / Blizzard",
        ),
        (
            "*.blz-contentstack-assets.akamaized.net",
            BypassCategory::GamingAntiCheat,
            "Battle.net / Blizzard",
        ),
        (
            "*.riotgames.com",
            BypassCategory::GamingAntiCheat,
            "Riot Games / Valorant / LoL",
        ),
        (
            "*.riotcdn.net",
            BypassCategory::GamingAntiCheat,
            "Riot Games / Valorant / LoL",
        ),
        (
            "*.leagueoflegends.com",
            BypassCategory::GamingAntiCheat,
            "Riot Games / Valorant / LoL",
        ),
        (
            "*.playvalorant.com",
            BypassCategory::GamingAntiCheat,
            "Riot Games / Valorant / LoL",
        ),
        (
            "*.rgpub.io",
            BypassCategory::GamingAntiCheat,
            "Riot Games / Valorant / LoL",
        ),
        ("*.ea.com", BypassCategory::GamingAntiCheat, "EA / Origin"),
        (
            "*.origin.com",
            BypassCategory::GamingAntiCheat,
            "EA / Origin",
        ),
        (
            "*.tnt-ea.com",
            BypassCategory::GamingAntiCheat,
            "EA / Origin",
        ),
        (
            "*.ubisoft.com",
            BypassCategory::GamingAntiCheat,
            "Ubisoft Connect",
        ),
        (
            "*.ubi.com",
            BypassCategory::GamingAntiCheat,
            "Ubisoft Connect",
        ),
        (
            "*.uplay.com",
            BypassCategory::GamingAntiCheat,
            "Ubisoft Connect",
        ),
        (
            "*.rockstargames.com",
            BypassCategory::GamingAntiCheat,
            "Rockstar Games",
        ),
        (
            "*.rsg.sc",
            BypassCategory::GamingAntiCheat,
            "Rockstar Games",
        ),
        ("*.gog.com", BypassCategory::GamingAntiCheat, "GOG Galaxy"),
        (
            "*.gog-statics.com",
            BypassCategory::GamingAntiCheat,
            "GOG Galaxy",
        ),
        (
            "*.xboxlive.com",
            BypassCategory::GamingAntiCheat,
            "Xbox / Minecraft",
        ),
        (
            "*.xbox.com",
            BypassCategory::GamingAntiCheat,
            "Xbox / Minecraft",
        ),
        (
            "*.minecraft.net",
            BypassCategory::GamingAntiCheat,
            "Xbox / Minecraft",
        ),
        (
            "*.mojang.com",
            BypassCategory::GamingAntiCheat,
            "Xbox / Minecraft",
        ),
        (
            "*.minecraftservices.com",
            BypassCategory::GamingAntiCheat,
            "Xbox / Minecraft",
        ),
        (
            "*.roblox.com",
            BypassCategory::GamingAntiCheat,
            "Gaming / Mods / NVIDIA",
        ),
        (
            "*.rbxcdn.com",
            BypassCategory::GamingAntiCheat,
            "Gaming / Mods / NVIDIA",
        ),
        (
            "*.faceit.com",
            BypassCategory::GamingAntiCheat,
            "Gaming / Mods / NVIDIA",
        ),
        (
            "*.curseforge.com",
            BypassCategory::GamingAntiCheat,
            "Gaming / Mods / NVIDIA",
        ),
        (
            "*.modrinth.com",
            BypassCategory::GamingAntiCheat,
            "Gaming / Mods / NVIDIA",
        ),
        (
            "*.nvidia.com",
            BypassCategory::GamingAntiCheat,
            "Gaming / Mods / NVIDIA",
        ),
        (
            "*.geforce.com",
            BypassCategory::GamingAntiCheat,
            "Gaming / Mods / NVIDIA",
        ),
        (
            "*.gfe.nvidia.com",
            BypassCategory::GamingAntiCheat,
            "Gaming / Mods / NVIDIA",
        ),
        // Twitch Chat & Login (nicht pauschal *.twitch.tv)
        (
            "irc-ws.chat.twitch.tv",
            BypassCategory::Auth,
            "Twitch Chat & Login",
        ),
        (
            "hermes.twitch.tv",
            BypassCategory::Auth,
            "Twitch Chat & Login",
        ),
        (
            "pubsub-edge.twitch.tv",
            BypassCategory::Auth,
            "Twitch Chat & Login",
        ),
        (
            "passport.twitch.tv",
            BypassCategory::Auth,
            "Twitch Chat & Login",
        ),
        ("id.twitch.tv", BypassCategory::Auth, "Twitch Chat & Login"),
        // Windows Connectivity & Auth
        (
            "*.msftconnecttest.com",
            BypassCategory::WindowsUpdate,
            "Windows Netzwerk-Check / Auth",
        ),
        (
            "*.msftncsi.com",
            BypassCategory::WindowsUpdate,
            "Windows Netzwerk-Check / Auth",
        ),
        (
            "*.msauth.net",
            BypassCategory::Auth,
            "Windows Netzwerk-Check / Auth",
        ),
        (
            "*.msftauth.net",
            BypassCategory::Auth,
            "Windows Netzwerk-Check / Auth",
        ),
        // Alltags-Cloud, Dev & Passwort-Manager
        (
            "*.github.com",
            BypassCategory::Auth,
            "Cloud, Dev & Passwort-Manager",
        ),
        (
            "*.githubusercontent.com",
            BypassCategory::Auth,
            "Cloud, Dev & Passwort-Manager",
        ),
        (
            "*.onedrive.live.com",
            BypassCategory::Auth,
            "Cloud, Dev & Passwort-Manager",
        ),
        (
            "*.dropbox.com",
            BypassCategory::Auth,
            "Cloud, Dev & Passwort-Manager",
        ),
        (
            "*.icloud.com",
            BypassCategory::Auth,
            "Cloud, Dev & Passwort-Manager",
        ),
        (
            "*.apple.com",
            BypassCategory::Auth,
            "Cloud, Dev & Passwort-Manager",
        ),
        (
            "*.1password.com",
            BypassCategory::Auth,
            "Cloud, Dev & Passwort-Manager",
        ),
        (
            "*.bitwarden.com",
            BypassCategory::Auth,
            "Cloud, Dev & Passwort-Manager",
        ),
        (
            "*.proton.me",
            BypassCategory::Auth,
            "Cloud, Dev & Passwort-Manager",
        ),
        (
            "*.protonmail.com",
            BypassCategory::Auth,
            "Cloud, Dev & Passwort-Manager",
        ),
        // Cloudflare Challenges, Access & Dashboard (verhindert Turnstile/WAF-Loops)
        (
            "challenges.cloudflare.com",
            BypassCategory::Auth,
            "Cloudflare Turnstile / Challenge",
        ),
        (
            "*.cloudflareaccess.com",
            BypassCategory::Auth,
            "Cloudflare Access / Auth",
        ),
        (
            "dash.cloudflare.com",
            BypassCategory::Auth,
            "Cloudflare Dashboard",
        ),
        (
            "*.cloudflare.com",
            BypassCategory::Auth,
            "Cloudflare Dienste",
        ),
    ];

    entries
        .iter()
        .map(|(pattern, category, note)| BypassEntry {
            pattern: (*pattern).to_string(),
            category: *category,
            enabled: true,
            builtin: true,
            note: Some((*note).to_string()),
        })
        .collect()
}

/// Standard-Datenverzeichnis: `%LOCALAPPDATA%\NetShieldWin`.
pub fn default_app_data_dir() -> PathBuf {
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        PathBuf::from(local_app_data).join("NetShieldWin")
    } else if let Ok(home) = std::env::var("USERPROFILE") {
        PathBuf::from(home).join("AppData").join("Local").join("NetShieldWin")
    } else {
        std::env::temp_dir().join("NetShieldWin")
    }
}
