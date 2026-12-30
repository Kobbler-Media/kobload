use dom_query::Document;

use crate::definition::SelectorBlock;
use crate::html::{read, Matchers};
use crate::template::Vars;

#[test]
fn what_one_field_leaves_out_the_next_can_still_read() {
    let page = Document::from("<p>Night Train <a>2024 <b>HD</b></a> end</p>");
    let read = |selector: &str, remove: Option<&str>| {
        let block = SelectorBlock {
            selector: Some(selector.to_string()),
            remove: remove.map(str::to_string),
            ..Default::default()
        };
        let mut matchers = Matchers::default();
        read(page.root(), &block, &Vars::default(), &mut matchers)
    };
    assert_eq!(read("p", Some("a")).as_deref(), Some("Night Train  end"));
    assert_eq!(
        read("p", Some("b")).as_deref(),
        Some("Night Train 2024  end")
    );
    assert_eq!(read("a", None).as_deref(), Some("2024 HD"));
}

#[test]
fn selectors_jquery_allows_are_understood() {
    let page = Document::from(
        r#"<table border="1"><tr class="a"><td><a href="/t/1">One</a></td></tr>
           <tr class="b"><td>None</td></tr></table>"#,
    );
    for (selector, found) in [
        ("table[border=1]", 1),
        ("tr[class!=\"b\"]", 1),
        ("tr[class!=b]", 1),
        ("table:has(tr:has(a))", 1),
        ("table:has(tr.b:has(a))", 0),
        ("table:has(tr:has(td:has(a[href^=\"/t/\"])))", 1),
        ("tr:has(td:contains(None))", 1),
        ("tr:has(td:contains(One)):has(a)", 1),
    ] {
        let mut matchers = Matchers::default();
        let matcher = matchers.get(selector).expect(selector);
        assert_eq!(page.select_matcher(matcher).length(), found, "{selector}");
    }
}
