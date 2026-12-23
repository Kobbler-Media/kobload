//! What a Torznab feed says its tracker is.

use quick_xml::Reader;
use quick_xml::events::Event;

use super::types::Access;

/// Prowlarr writes `<prowlarrindexer type="private">` on every item, Jackett
/// `<type>private</type>`. One private item makes the whole feed private: a feed can merge
/// several trackers, and nothing tells later which one a torrent came from.
pub fn feed_access(xml: &str) -> Option<Access> {
    let mut reader = Reader::from_str(xml);
    let mut in_type = false;
    let mut found = None;
    loop {
        let said = match reader.read_event() {
            Ok(Event::Start(e) | Event::Empty(e)) if e.name().as_ref() == "prowlarrindexer" => e
                .try_get_attribute("type")
                .ok()
                .flatten()
                .and_then(|a| Access::parse(&a.value)),
            Ok(Event::Start(e)) if e.name().as_ref() == "type" => {
                in_type = true;
                continue;
            }
            Ok(Event::Text(text)) if in_type => Access::parse(&text),
            Ok(Event::End(_)) => {
                in_type = false;
                continue;
            }
            Ok(Event::Eof) | Err(_) => return found,
            Ok(_) => continue,
        };
        match said {
            Some(Access::Private) => return said,
            Some(Access::Public) => found = said,
            None => {}
        }
    }
}
