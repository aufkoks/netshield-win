use std::cell::Cell;
use std::collections::{BTreeSet, HashSet};
use std::io::Read;

use adblock::cosmetic_filter_cache::ProceduralOrActionFilter;
use adblock::Engine;
use contracts::HtmlTransformResult;
use flate2::read::{DeflateDecoder, GzDecoder, ZlibDecoder};
use lol_html::html_content::ContentType;
use lol_html::{element, HtmlRewriter, Settings};
use tracing::debug;

/// Hard upper limit on decompressed HTML payload size (32 MiB) to protect against zip bombs.
const MAX_DECOMPRESSED_BYTES: usize = 32 * 1024 * 1024;
/// Number of CSS selectors grouped per `{display:none!important;}` rule block.
const SELECTOR_CHUNK_SIZE: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ContentEncodingKind {
    Identity,
    Gzip,
    Deflate,
    Brotli,
    Unknown,
}

impl ContentEncodingKind {
    fn parse(raw: Option<&str>) -> Self {
        let Some(value) = raw else {
            return Self::Identity;
        };
        let trimmed = value.trim().to_ascii_lowercase();
        if trimmed.is_empty() || trimmed == "identity" {
            Self::Identity
        } else if trimmed == "gzip" || trimmed == "x-gzip" {
            Self::Gzip
        } else if trimmed == "deflate" {
            Self::Deflate
        } else if trimmed == "br" {
            Self::Brotli
        } else {
            Self::Unknown
        }
    }

    fn is_compressed(self) -> bool {
        matches!(self, Self::Gzip | Self::Deflate | Self::Brotli)
    }
}

pub fn is_html_content_type(content_type: &str) -> bool {
    content_type.to_ascii_lowercase().contains("text/html")
}

fn is_ascii_compatible_charset(content_type: &str) -> bool {
    let lower = content_type.to_ascii_lowercase();
    let Some((_, after_charset)) = lower.split_once("charset=") else {
        return true;
    };
    let charset = after_charset
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .trim_matches('"')
        .trim_matches('\'');

    !matches!(
        charset,
        "utf-16" | "utf-16le" | "utf-16be" | "utf-32" | "utf-32le" | "utf-32be" | "iso-2022-jp"
    )
}

fn read_bounded<R: Read>(reader: R) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut limited = reader.take((MAX_DECOMPRESSED_BYTES as u64) + 1);
    if limited.read_to_end(&mut out).is_err() {
        return None;
    }
    if out.len() > MAX_DECOMPRESSED_BYTES {
        debug!("Decompressed HTML exceeded safety limit; skipping cosmetic transform");
        return None;
    }
    Some(out)
}

fn decompress_body(encoding: ContentEncodingKind, body: &[u8]) -> Option<Vec<u8>> {
    match encoding {
        ContentEncodingKind::Identity => Some(body.to_vec()),
        ContentEncodingKind::Gzip => read_bounded(GzDecoder::new(body)),
        ContentEncodingKind::Deflate => {
            read_bounded(ZlibDecoder::new(body)).or_else(|| read_bounded(DeflateDecoder::new(body)))
        }
        ContentEncodingKind::Brotli => read_bounded(brotli::Decompressor::new(body, 4096)),
        ContentEncodingKind::Unknown => None,
    }
}

fn collect_page_classes_and_ids(html: &[u8]) -> (HashSet<String>, HashSet<String>) {
    let mut classes = HashSet::new();
    let mut ids = HashSet::new();

    {
        let settings = Settings::new().append_element_content_handler(element!(
            "[class], [id]",
            |el| {
                if let Some(class_attr) = el.get_attribute("class") {
                    for cls in class_attr.split_ascii_whitespace() {
                        if !cls.is_empty() {
                            classes.insert(cls.to_string());
                        }
                    }
                }
                if let Some(id_attr) = el.get_attribute("id") {
                    let trimmed = id_attr.trim();
                    if !trimmed.is_empty() {
                        ids.insert(trimmed.to_string());
                    }
                }
                Ok(())
            }
        ));

        let mut rewriter = HtmlRewriter::new(settings, |_: &[u8]| {});
        if rewriter.write(html).is_ok() {
            let _ = rewriter.end();
        }
    }

    (classes, ids)
}

fn is_safe_css_fragment(fragment: &str) -> bool {
    let trimmed = fragment.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return false;
    }
    !trimmed.to_ascii_lowercase().contains("</style")
}

fn build_style_tag(
    hide_selectors: &BTreeSet<String>,
    custom_styles: &[(String, String)],
) -> String {
    let mut css = String::from(r#"<style data-netshield-cosmetic="1">"#);

    if !hide_selectors.is_empty() {
        let selectors: Vec<&str> = hide_selectors.iter().map(|s| s.as_str()).collect();
        for chunk in selectors.chunks(SELECTOR_CHUNK_SIZE) {
            css.push_str(&chunk.join(","));
            css.push_str("{display:none!important;}");
        }
    }

    for (selector, style) in custom_styles {
        css.push_str(selector);
        css.push('{');
        css.push_str(style);
        css.push('}');
    }

    css.push_str("</style>");
    css
}

/// Applies Brave `adblock` cosmetic CSS rules to an HTML response body using
/// Cloudflare's `lol_html` streaming HTML rewriter.
pub fn transform_html_with_engines(
    list_engine: &Engine,
    custom_engine: Option<&Engine>,
    url: &str,
    content_type: &str,
    content_encoding: Option<&str>,
    body: Vec<u8>,
) -> HtmlTransformResult {
    if body.is_empty()
        || !is_html_content_type(content_type)
        || !is_ascii_compatible_charset(content_type)
    {
        return HtmlTransformResult::unchanged(body);
    }

    let encoding = ContentEncodingKind::parse(content_encoding);
    if encoding == ContentEncodingKind::Unknown {
        debug!(
            encoding = ?content_encoding,
            "Skipping cosmetic injection for unsupported Content-Encoding"
        );
        return HtmlTransformResult::unchanged(body);
    }

    let list_res = list_engine.url_cosmetic_resources(url);
    let custom_res = custom_engine.map(|eng| eng.url_cosmetic_resources(url));

    let generichide =
        list_res.generichide || custom_res.as_ref().is_some_and(|r| r.generichide);

    let mut exceptions = list_res.exceptions;
    if let Some(ref cr) = custom_res {
        exceptions.extend(cr.exceptions.iter().cloned());
    }

    let mut hide_selectors: BTreeSet<String> = BTreeSet::new();
    for sel in list_res.hide_selectors {
        if !exceptions.contains(&sel) && is_safe_css_fragment(&sel) {
            hide_selectors.insert(sel);
        }
    }
    if let Some(ref cr) = custom_res {
        for sel in &cr.hide_selectors {
            if !exceptions.contains(sel) && is_safe_css_fragment(sel) {
                hide_selectors.insert(sel.clone());
            }
        }
    }

    let mut custom_styles: Vec<(String, String)> = Vec::new();
    let procedural_iter = list_res
        .procedural_actions
        .iter()
        .chain(custom_res.iter().flat_map(|r| r.procedural_actions.iter()));
    for raw_action in procedural_iter {
        if let Ok(parsed) = serde_json::from_str::<ProceduralOrActionFilter>(raw_action) {
            if let Some((selector, style)) = parsed.as_css() {
                if is_safe_css_fragment(&selector) && is_safe_css_fragment(&style) {
                    if style.eq_ignore_ascii_case("display: none !important") {
                        if !exceptions.contains(&selector) {
                            hide_selectors.insert(selector);
                        }
                    } else {
                        custom_styles.push((selector, style));
                    }
                }
            }
        }
    }

    let decoded = if encoding.is_compressed() {
        match decompress_body(encoding, &body) {
            Some(bytes) => bytes,
            None => {
                debug!(
                    encoding = ?content_encoding,
                    "Failed to decompress HTML body; returning original bytes unchanged"
                );
                return HtmlTransformResult::unchanged(body);
            }
        }
    } else {
        body.clone()
    };

    if !generichide {
        let (classes, ids) = collect_page_classes_and_ids(&decoded);
        if !classes.is_empty() || !ids.is_empty() {
            for sel in list_engine.hidden_class_id_selectors(&classes, &ids, &exceptions) {
                if is_safe_css_fragment(&sel) {
                    hide_selectors.insert(sel);
                }
            }
            if let Some(eng) = custom_engine {
                for sel in eng.hidden_class_id_selectors(&classes, &ids, &exceptions) {
                    if is_safe_css_fragment(&sel) {
                        hide_selectors.insert(sel);
                    }
                }
            }
        }
    }

    let total_selectors = hide_selectors.len() + custom_styles.len();
    if total_selectors == 0 {
        return HtmlTransformResult::unchanged(body);
    }

    let style_tag = build_style_tag(&hide_selectors, &custom_styles);
    let injected = Cell::new(false);
    let mut rewritten = Vec::with_capacity(decoded.len() + style_tag.len());

    let rewrite_ok = {
        let style_for_head = style_tag.clone();
        let style_for_body = style_tag;
        let injected_head = &injected;
        let injected_body = &injected;

        let settings = Settings::new()
            .append_element_content_handler(element!("head", move |el| {
                if !injected_head.get() {
                    el.append(&style_for_head, ContentType::Html);
                    injected_head.set(true);
                }
                Ok(())
            }))
            .append_element_content_handler(element!("body", move |el| {
                if !injected_body.get() {
                    el.append(&style_for_body, ContentType::Html);
                    injected_body.set(true);
                }
                Ok(())
            }));

        let mut rewriter = HtmlRewriter::new(settings, |chunk: &[u8]| {
            rewritten.extend_from_slice(chunk);
        });

        rewriter.write(&decoded).is_ok() && rewriter.end().is_ok()
    };

    if !rewrite_ok || !injected.get() {
        return HtmlTransformResult::unchanged(body);
    }

    HtmlTransformResult {
        body: rewritten,
        modified: true,
        injected_selectors: total_selectors,
        content_encoding_stripped: encoding.is_compressed(),
    }
}
