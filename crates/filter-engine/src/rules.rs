use std::collections::HashSet;
use std::net::IpAddr;

use contracts::FilterListFormat;

/// Built-in offline starter ruleset so blocking works immediately even before
/// the first online filter list download completes.
pub const BUILTIN_STARTER_RULES: &str = r#"
! NetShieldWin Built-in Offline Starter Ruleset
||doubleclick.net^
||googlesyndication.com^
||googleadservices.com^
||adservice.google.com^
||ads.example.test^
0.0.0.0 tracker.example.test
0.0.0.0 telemetry.example.test
@@||allowed-ads.example.test^
"#;

const IGNORED_HOSTS_DOMAINS: &[&str] = &[
    "localhost",
    "localhost.localdomain",
    "local",
    "broadcasthost",
    "ip6-localhost",
    "ip6-loopback",
    "ip6-localnet",
    "ip6-mcastprefix",
    "ip6-allnodes",
    "ip6-allrouters",
    "ip6-allhosts",
    "0.0.0.0",
    "127.0.0.1",
    "255.255.255.255",
];

/// Normalizes a hostname or authority string to lowercase without port or trailing dot.
pub fn normalize_host(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    // Strip scheme if a caller accidentally passed a URL instead of a bare host.
    let without_scheme = if let Some((_, rest)) = trimmed.split_once("://") {
        rest.split('/').next().unwrap_or(rest)
    } else {
        trimmed.split('/').next().unwrap_or(trimmed)
    };

    // Handle bracketed IPv6 like `[::1]:8080`.
    let host_only = if let Some(rest) = without_scheme.strip_prefix('[') {
        rest.split(']').next().unwrap_or(rest)
    } else if without_scheme.matches(':').count() == 1 {
        without_scheme.split(':').next().unwrap_or(without_scheme)
    } else {
        without_scheme
    };

    host_only
        .trim()
        .trim_end_matches('.')
        .to_ascii_lowercase()
}

/// Extracts and normalizes the hostname from a URL string.
pub fn extract_host_from_url(raw_url: &str) -> Option<String> {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Ok(parsed) = url::Url::parse(trimmed) {
        if let Some(host) = parsed.host_str() {
            let norm = normalize_host(host);
            if !norm.is_empty() {
                return Some(norm);
            }
        }
    }

    // Fallback when URL lacks a scheme (e.g. `example.com/path`).
    if !trimmed.contains("://") {
        let with_scheme = format!("http://{trimmed}");
        if let Ok(parsed) = url::Url::parse(&with_scheme) {
            if let Some(host) = parsed.host_str() {
                let norm = normalize_host(host);
                if !norm.is_empty() {
                    return Some(norm);
                }
            }
        }
    }

    None
}

/// Checks whether `host` or any of its parent domains exists in `set`.
/// For IP addresses, only exact matches are checked.
pub fn domain_or_parent_in(set: &HashSet<String>, host: &str) -> Option<String> {
    if host.is_empty() || set.is_empty() {
        return None;
    }

    if host.parse::<IpAddr>().is_ok() {
        return set.contains(host).then(|| host.to_string());
    }

    let mut candidate = host;
    loop {
        if set.contains(candidate) {
            return Some(candidate.to_string());
        }
        match candidate.find('.') {
            Some(pos) if pos + 1 < candidate.len() => candidate = &candidate[pos + 1..],
            _ => return None,
        }
    }
}

/// Normalizes a filter list (Adblock/uBlock, Hosts, or Auto/mixed) into standard
/// Adblock filter text suitable for `adblock::FilterSet` with `FilterFormat::Standard`.
///
/// Returns `(normalized_text, rule_count)`.
pub fn normalize_list_content(raw: &str, format: FilterListFormat) -> (String, usize) {
    let mut out = String::with_capacity(raw.len());
    let mut rule_count = 0usize;

    for raw_line in raw.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('!') || line.starts_with("[Adblock") {
            continue;
        }

        match format {
            FilterListFormat::Hosts => {
                emit_hosts_line(line, true, &mut out, &mut rule_count);
            }
            FilterListFormat::Adblock => {
                if is_hash_comment(line) {
                    continue;
                }
                out.push_str(line);
                out.push('\n');
                rule_count += 1;
            }
            FilterListFormat::Auto => {
                if is_hash_comment(line) {
                    continue;
                }
                if starts_with_hosts_ip(line) {
                    emit_hosts_line(line, false, &mut out, &mut rule_count);
                } else {
                    out.push_str(line);
                    out.push('\n');
                    rule_count += 1;
                }
            }
        }
    }

    (out, rule_count)
}

/// Returns `true` for hosts-style `#` comments while preserving cosmetic filters
/// such as `##.ad`, `#@#.ad`, `#?#.ad`, `#$#.ad`, `###id`, `#%#...`.
fn is_hash_comment(line: &str) -> bool {
    let Some(rest) = line.strip_prefix('#') else {
        return false;
    };
    let Some(next) = rest.chars().next() else {
        return true;
    };
    !matches!(next, '#' | '@' | '?' | '$' | '%')
}

fn starts_with_hosts_ip(line: &str) -> bool {
    let mut parts = line.split_whitespace();
    let Some(first) = parts.next() else {
        return false;
    };
    let Some(_second) = parts.next() else {
        return false;
    };
    matches!(first, "0.0.0.0" | "127.0.0.1" | "::1" | "::")
}

fn emit_hosts_line(line: &str, allow_bare_domain: bool, out: &mut String, rule_count: &mut usize) {
    let without_comment = line.split('#').next().unwrap_or(line).trim();
    if without_comment.is_empty() {
        return;
    }

    let mut tokens = without_comment.split_whitespace();
    let Some(first) = tokens.next() else {
        return;
    };

    let first_is_ip =
        matches!(first, "0.0.0.0" | "127.0.0.1" | "::1" | "::") || first.parse::<IpAddr>().is_ok();

    if first_is_ip {
        for token in tokens {
            if let Some(domain) = validate_hosts_domain(token) {
                out.push_str("||");
                out.push_str(&domain);
                out.push_str("^\n");
                *rule_count += 1;
            }
        }
    } else if allow_bare_domain && tokens.next().is_none() {
        if let Some(domain) = validate_hosts_domain(first) {
            out.push_str("||");
            out.push_str(&domain);
            out.push_str("^\n");
            *rule_count += 1;
        }
    }
}

fn validate_hosts_domain(token: &str) -> Option<String> {
    let domain = normalize_host(token);
    if domain.is_empty() || !domain.contains('.') {
        return None;
    }
    if IGNORED_HOSTS_DOMAINS.contains(&domain.as_str()) {
        return None;
    }
    if domain.parse::<IpAddr>().is_ok() {
        return None;
    }
    if !domain
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_'))
    {
        return None;
    }
    Some(domain)
}
