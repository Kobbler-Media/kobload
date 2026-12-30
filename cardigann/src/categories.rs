//! Between a site's own categories and the Newznab ones everything else speaks.

use crate::definition::{CategoryMapping, Definition};

const NEWZNAB: [(&str, i32); 73] = [
    ("Console", 1000),
    ("Console/NDS", 1010),
    ("Console/PSP", 1020),
    ("Console/Wii", 1030),
    ("Console/XBox", 1040),
    ("Console/XBox 360", 1050),
    ("Console/Wiiware", 1060),
    ("Console/XBox 360 DLC", 1070),
    ("Console/PS3", 1080),
    ("Console/Other", 1090),
    ("Console/3DS", 1110),
    ("Console/PS Vita", 1120),
    ("Console/WiiU", 1130),
    ("Console/XBox One", 1140),
    ("Console/PS4", 1180),
    ("Movies", 2000),
    ("Movies/Foreign", 2010),
    ("Movies/Other", 2020),
    ("Movies/SD", 2030),
    ("Movies/HD", 2040),
    ("Movies/UHD", 2045),
    ("Movies/BluRay", 2050),
    ("Movies/3D", 2060),
    ("Movies/DVD", 2070),
    ("Movies/WEB-DL", 2080),
    ("Movies/x265", 2090),
    ("Audio", 3000),
    ("Audio/MP3", 3010),
    ("Audio/Video", 3020),
    ("Audio/Audiobook", 3030),
    ("Audio/Lossless", 3040),
    ("Audio/Other", 3050),
    ("Audio/Foreign", 3060),
    ("PC", 4000),
    ("PC/0day", 4010),
    ("PC/ISO", 4020),
    ("PC/Mac", 4030),
    ("PC/Mobile-Other", 4040),
    ("PC/Games", 4050),
    ("PC/Mobile-iOS", 4060),
    ("PC/Mobile-Android", 4070),
    ("TV", 5000),
    ("TV/WEB-DL", 5010),
    ("TV/Foreign", 5020),
    ("TV/SD", 5030),
    ("TV/HD", 5040),
    ("TV/UHD", 5045),
    ("TV/Other", 5050),
    ("TV/Sport", 5060),
    ("TV/Anime", 5070),
    ("TV/Documentary", 5080),
    ("TV/x265", 5090),
    ("XXX", 6000),
    ("XXX/DVD", 6010),
    ("XXX/WMV", 6020),
    ("XXX/XviD", 6030),
    ("XXX/x264", 6040),
    ("XXX/UHD", 6045),
    ("XXX/Pack", 6050),
    ("XXX/ImageSet", 6060),
    ("XXX/Other", 6070),
    ("XXX/SD", 6080),
    ("XXX/WEB-DL", 6090),
    ("Books", 7000),
    ("Books/Mags", 7010),
    ("Books/EBook", 7020),
    ("Books/Comics", 7030),
    ("Books/Technical", 7040),
    ("Books/Other", 7050),
    ("Books/Foreign", 7060),
    ("Other", 8000),
    ("Other/Misc", 8010),
    ("Other/Hashed", 8020),
];

fn newznab(name: &str) -> Option<i32> {
    NEWZNAB
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(name))
        .map(|(_, id)| *id)
        // One Prowlarr has since added counts as the group it is in.
        .or_else(|| newznab(name.split_once('/')?.0))
}

fn mappings(def: &Definition) -> impl Iterator<Item = CategoryMapping> + '_ {
    let short = def.caps.categories.iter().map(|(id, cat)| CategoryMapping {
        id: crate::definition::YamlString(id.clone()),
        cat: Some(cat.clone()),
        desc: None,
        default: false,
    });
    def.caps.categorymappings.iter().cloned().chain(short)
}

/// The site's categories to search for these Newznab ones, or its defaults. A site that files
/// everything under the wider group is asked for that.
pub fn to_site(def: &Definition, wanted: &[i32]) -> Vec<String> {
    let covers = |id: i32| {
        wanted
            .iter()
            .any(|&w| w == id || (w % 1000 == 0 && w / 1000 == id / 1000) || w / 1000 * 1000 == id)
    };
    let mut ids: Vec<String> = Vec::new();
    for mapping in mappings(def) {
        let picked = if wanted.is_empty() {
            mapping.default
        } else {
            mapping.cat.as_deref().and_then(newznab).is_some_and(covers)
        };
        if picked && !ids.contains(&mapping.id.0) {
            ids.push(mapping.id.0);
        }
    }
    ids
}

/// `value` is the site's id for a category or its description, or several with commas between.
pub fn from_site(def: &Definition, value: &str) -> Vec<i32> {
    let whole = one_from_site(def, value);
    if !whole.is_empty() {
        return whole;
    }
    let mut ids: Vec<i32> = Vec::new();
    for id in value.split(',').flat_map(|part| one_from_site(def, part)) {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}

fn one_from_site(def: &Definition, value: &str) -> Vec<i32> {
    let value = value.trim();
    let mut ids: Vec<i32> = Vec::new();
    if value.is_empty() {
        return ids;
    }
    for mapping in mappings(def) {
        let same = mapping.id.eq_ignore_ascii_case(value)
            || mapping
                .desc
                .as_deref()
                .is_some_and(|d| d.eq_ignore_ascii_case(value));
        if let Some(id) = mapping.cat.as_deref().and_then(newznab).filter(|_| same) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    ids
}
