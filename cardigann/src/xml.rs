//! XML answers as the same kind of document as a web page, so the same selectors read both. An
//! HTML parser would lose what is inside <link> and nest everything after a self-closed tag.

use dom_query::{Document, NodeRef};
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

pub fn document(xml: &str) -> Result<Document, String> {
    let document = Document::default();
    {
        let mut reader = Reader::from_str(xml.trim_start());
        let mut open = vec![document.root()];
        loop {
            let event = reader.read_event().map_err(|e| e.to_string())?;
            let parent = *open.last().ok_or("more tags closed than opened")?;
            match event {
                Event::Start(tag) => open.push(element(&document, parent, &tag)),
                Event::Empty(tag) => {
                    element(&document, parent, &tag);
                }
                Event::End(_) => {
                    open.pop();
                }
                Event::Text(text) => add_text(&document, parent, &text.xml10_content()),
                Event::CData(text) => add_text(&document, parent, &text.xml10_content()),
                Event::GeneralRef(name) => {
                    let text = quick_xml::escape::unescape(&format!("&{};", &*name))
                        .map(|text| text.into_owned())
                        .unwrap_or_default();
                    add_text(&document, parent, &text);
                }
                Event::Eof => break,
                _ => {}
            }
        }
    }
    Ok(document)
}

/// Lower case throughout, as selectors for web pages are matched, and without the namespace, which
/// selectors leave out.
fn element<'a>(document: &'a Document, parent: NodeRef<'a>, tag: &BytesStart) -> NodeRef<'a> {
    let node = document
        .tree
        .new_element(&tag.local_name().into_inner().to_lowercase());
    for attribute in tag.attributes().flatten() {
        let value = attribute
            .normalized_value(XmlVersion::Implicit1_0)
            .unwrap_or_default();
        node.set_attr(&attribute.key.into_inner().to_lowercase(), &value);
    }
    parent.append_child(&node);
    node
}

fn add_text(document: &Document, parent: NodeRef<'_>, text: &str) {
    parent.append_child(&document.tree.new_text(text));
}
