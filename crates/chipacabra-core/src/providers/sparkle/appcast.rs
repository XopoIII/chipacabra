//! Sparkle appcast parsing, ordering and compatibility checks.

use crate::version::AppVersion;

/// One appcast item reduced to what the updater needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct AppcastItem {
    /// Machine-readable build version (`sparkle:version`).
    pub(super) version: String,
    /// Display version (`sparkle:shortVersionString`), when present.
    pub(super) short_version: Option<String>,
    /// Minimum macOS version required.
    pub(super) minimum_os: Option<String>,
    /// Maximum macOS version supported.
    pub(super) maximum_os: Option<String>,
    /// Update channel; default channel is `None`/`None`.
    pub(super) channel: Option<String>,
    /// Target operating system, when specified.
    pub(super) os: Option<String>,
    /// Hardware requirement, when specified (`arm64`).
    pub(super) hardware: Option<String>,
    /// Whether the item is only an informational link.
    pub(super) informational: bool,
    /// Download URL.
    pub(super) url: String,
    /// Expected archive length in bytes.
    pub(super) length: Option<u64>,
    /// `base64` `EdDSA` signature over the archive.
    pub(super) signature: Option<String>,
    /// Release notes text from the item's `<description>`.
    pub(super) notes: Option<String>,
    /// Release page link from the item's `<link>`.
    pub(super) link: Option<String>,
    /// Publication date converted to `YYYY-MM-DD` UTC.
    pub(super) pub_date: Option<String>,
    /// Whether the vendor marks this update as critical.
    pub(super) critical_update: bool,
    /// Critical only for installed versions below this threshold.
    pub(super) critical_below: Option<String>,
    /// Minimum installed version allowed to auto-update.
    pub(super) minimum_autoupdate_version: Option<String>,
    /// Sparkle phased rollout interval in seconds.
    pub(super) phased_rollout_interval_secs: Option<u64>,
}

impl AppcastItem {
    /// Version string shown to the user and compared with the installed app.
    pub(super) fn display_version(&self) -> &str {
        self.short_version.as_deref().unwrap_or(&self.version)
    }
}

/// Orders appcast items by machine build version, then display version.
///
/// Sparkle uses `sparkle:version` (the bundle build) as the authoritative
/// version; `shortVersionString` is for people and occasionally contains a
/// commit hash, so it must not decide which item is newest.
pub(super) fn compare_items(left: &AppcastItem, right: &AppcastItem) -> std::cmp::Ordering {
    AppVersion::parse(&left.version)
        .cmp(&AppVersion::parse(&right.version))
        .then_with(|| {
            AppVersion::parse(left.display_version())
                .cmp(&AppVersion::parse(right.display_version()))
        })
}

/// Whether an appcast item is newer than the installed application.
pub(super) fn is_newer(
    installed_version: Option<&AppVersion>,
    installed_build: Option<&str>,
    item: &AppcastItem,
) -> bool {
    let Some(installed) = installed_version else {
        return true;
    };
    let available = AppVersion::parse(item.display_version());
    match installed.cmp(&available) {
        std::cmp::Ordering::Less => true,
        std::cmp::Ordering::Greater => false,
        std::cmp::Ordering::Equal => installed_build.is_some_and(|build| {
            let build = build.trim();
            !build.is_empty() && AppVersion::parse(build) < AppVersion::parse(&item.version)
        }),
    }
}

/// Picks the newest appcast item applicable to this Mac.
pub(super) fn latest_applicable<'a>(
    items: &'a [AppcastItem],
    current_os: Option<&AppVersion>,
) -> Option<&'a AppcastItem> {
    let mut compatible: Vec<&'a AppcastItem> = items
        .iter()
        .filter(|item| {
            !item.informational
                && item
                    .channel
                    .as_deref()
                    .is_none_or(|channel| channel.trim().is_empty())
                && item
                    .os
                    .as_deref()
                    .is_none_or(|os| os.eq_ignore_ascii_case("macos"))
                && item.hardware.as_deref().is_none_or(hardware_matches)
                && compatible_os(item, current_os)
        })
        .collect();
    compatible.sort_by(|left, right| compare_items(left, right));
    compatible.pop()
}

/// Whether the item's OS bounds accept the running macOS version.
fn compatible_os(item: &AppcastItem, current_os: Option<&AppVersion>) -> bool {
    let Some(current) = current_os else {
        return true;
    };
    if let Some(minimum) = item.minimum_os.as_deref()
        && current < &AppVersion::parse(minimum)
    {
        return false;
    }
    if let Some(maximum) = item.maximum_os.as_deref()
        && current > &AppVersion::parse(maximum)
    {
        return false;
    }
    true
}

/// Whether a Sparkle hardware requirement matches this CPU.
fn hardware_matches(requirement: &str) -> bool {
    let arch = std::env::consts::ARCH;
    let wanted = requirement.trim().to_ascii_lowercase();
    match wanted.as_str() {
        "arm64" | "aarch64" => arch == "aarch64",
        "x86_64" | "x64" | "intel" => arch == "x86_64",
        _ => true,
    }
}

/// Parses an appcast XML document.
pub(super) fn parse_appcast(xml: &str) -> Result<Vec<AppcastItem>, String> {
    let document =
        roxmltree::Document::parse(xml).map_err(|error| format!("invalid appcast XML: {error}"))?;
    let mut items = Vec::new();
    for node in document
        .descendants()
        .filter(|node| node.is_element() && node.tag_name().name() == "item")
    {
        let Some(enclosure) = node
            .children()
            .find(|child| child.is_element() && child.tag_name().name() == "enclosure")
        else {
            continue;
        };
        let Some(url) = enclosure.attribute("url").map(str::trim) else {
            continue;
        };
        if url.is_empty() {
            continue;
        }
        // Both layouts are common: version/shortVersionString as item children
        // or as attributes directly on the enclosure.
        let version = sparkle_child(node, "version")
            .and_then(node_text)
            .or_else(|| sparkle_attr(enclosure, "version"));
        let Some(version) = version else {
            continue;
        };
        let min_os = sparkle_child(node, "minimumSystemVersion").and_then(node_text);
        let max_os = sparkle_child(node, "maximumSystemVersion").and_then(node_text);
        let short_version = sparkle_child(node, "shortVersionString")
            .and_then(node_text)
            .or_else(|| sparkle_attr(enclosure, "shortVersionString"));
        let channel = sparkle_child(node, "channel").and_then(node_text);
        let os = sparkle_attr(enclosure, "os");
        let hardware = sparkle_attr(enclosure, "hardwareRequirements")
            .or_else(|| sparkle_child(node, "hardwareRequirements").and_then(node_text));
        let informational = node.children().any(|child| {
            child.is_element()
                && child.tag_name().name() == "informationalUpdate"
                && is_sparkle_ns(child)
        });
        let signature = sparkle_attr(enclosure, "edSignature");
        let length = sparkle_attr(enclosure, "length")
            .or_else(|| enclosure.attribute("length").map(str::to_owned))
            .and_then(|value| value.trim().parse::<u64>().ok());
        let notes = sparkle_child(node, "description")
            .or_else(|| {
                node.children()
                    .find(|child| child.is_element() && child.tag_name().name() == "description")
            })
            .and_then(|description| description.text().map(str::trim))
            .filter(|text| !text.is_empty())
            .map(str::to_owned);
        let link = node
            .children()
            .find(|child| child.is_element() && child.tag_name().name() == "link")
            .and_then(|link| link.text().map(str::trim))
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
            .or_else(|| sparkle_child(node, "fullReleaseNotesLink").and_then(node_text));
        let pub_date = node
            .children()
            .find(|child| child.is_element() && child.tag_name().name() == "pubDate")
            .and_then(node_text)
            .and_then(|text| crate::policy::parse_rfc2822_date(&text));
        let critical_node = node.descendants().find(|descendant| {
            descendant.is_element()
                && descendant.tag_name().name() == "criticalUpdate"
                && (is_sparkle_ns(*descendant) || descendant.tag_name().namespace().is_none())
        });
        let critical_update = critical_node.is_some();
        let critical_below = critical_node.and_then(|node| sparkle_attr(node, "version"));
        let minimum_autoupdate_version =
            sparkle_child(node, "minimumAutoupdateVersion").and_then(node_text);
        let phased_rollout_interval_secs = sparkle_child(node, "phasedRolloutInterval")
            .and_then(node_text)
            .and_then(|value| value.parse::<u64>().ok());
        items.push(AppcastItem {
            version,
            short_version,
            minimum_os: min_os,
            maximum_os: max_os,
            channel,
            os,
            hardware,
            informational,
            url: url.to_owned(),
            length,
            signature,
            notes,
            link,
            pub_date,
            critical_update,
            critical_below,
            minimum_autoupdate_version,
            phased_rollout_interval_secs,
        });
    }
    Ok(items)
}

/// Whether a node belongs to a Sparkle XML namespace.
fn is_sparkle_ns(node: roxmltree::Node<'_, '_>) -> bool {
    node.tag_name()
        .namespace()
        .is_some_and(|namespace| namespace.contains("sparkle"))
}

/// Finds a direct child element in the Sparkle namespace.
fn sparkle_child<'a, 'input>(
    node: roxmltree::Node<'a, 'input>,
    name: &str,
) -> Option<roxmltree::Node<'a, 'input>> {
    node.children().find(|child| {
        child.is_element()
            && child.tag_name().name() == name
            && (is_sparkle_ns(*child) || child.tag_name().namespace().is_none())
    })
}

/// Trimmed text of a node.
fn node_text(node: roxmltree::Node<'_, '_>) -> Option<String> {
    let text = node.text()?.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// Reads an attribute in the Sparkle namespace (or unqualified).
fn sparkle_attr(node: roxmltree::Node<'_, '_>, name: &str) -> Option<String> {
    node.attributes()
        .find(|attribute| {
            let local = attribute
                .name()
                .rsplit(':')
                .next()
                .unwrap_or(attribute.name());
            local == name
                && attribute
                    .namespace()
                    .is_none_or(|namespace| namespace.contains("sparkle"))
        })
        .map(|attribute| attribute.value().trim().to_owned())
        .filter(|value| !value.is_empty())
}
