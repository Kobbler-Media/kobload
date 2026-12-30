use crate::definition::FilterDef;
use crate::filters::apply_filters;
use crate::template::Vars;

fn filtered(value: &str, filters: &str) -> String {
    let filters: Vec<FilterDef> = yaml_serde::from_str(filters).unwrap();
    let mut vars = Vars::default();
    vars.set("Config.lang", "FRENCH");
    apply_filters(value, &filters, &vars)
}

#[test]
fn filters_apply_in_order() {
    for (value, filters, expected) in [
        (
            "  /path  ",
            "[{name: trim}, {name: prepend, args: 'https://x.test'}]",
            "https://x.test/path",
        ),
        ("/tv/", "[{name: trim, args: /}]", "tv"),
        ("aGk/", "[{name: base64decode}]", "hi?"),
        ("aGk=", "[{name: base64decode}]", "hi"),
        ("not base64", "[{name: base64decode}]", "not base64"),
        ("hi", "[{name: base64encode}]", "aGk="),
        (
            "hello world",
            "[{name: replace, args: [' ', '+']}]",
            "hello+world",
        ),
        ("a|b|c", "[{name: split, args: ['|', 1]}]", "b"),
        ("a|b|c", "[{name: split, args: ['|', -1]}]", "c"),
        ("a|b", "[{name: split, args: ['|', -5]}]", ""),
        (
            "Size: 1.5 GB",
            "[{name: regexp, args: 'Size:\\s*(.+)'}]",
            "1.5 GB",
        ),
        ("no match", "[{name: regexp, args: 'Size:\\s*(.+)'}]", ""),
        (
            "Show MULTI",
            r#"[{name: re_replace, args: ['(?i)\b(MULTI(?!.*FRENCH))\b', "{{ .Config.lang }}"]}]"#,
            "Show FRENCH",
        ),
        (
            "https://x.test/dl?id=1&u=magnet%3A%3Fxt%3D2",
            "[{name: querystring, args: u}]",
            "magnet:?xt=2",
        ),
        ("/dl?id=123", "[{name: querystring, args: id}]", "123"),
        ("a%20b%26c+d", "[{name: urldecode}]", "a b&c d"),
        ("a &amp; b &lt; c", "[{name: htmldecode}]", "a & b < c"),
        ("Pokémon", "[{name: diacritics, args: replace}]", "Pokemon"),
        (
            "Action, Nonsense / Drama",
            "[{name: validate, args: 'Action, Drama'}]",
            "action, drama",
        ),
        (
            "2024-03-01 10:20 +00:00",
            "[{name: dateparse, args: 'yyyy-MM-dd HH:mm zzz'}]",
            "2024-03-01T10:20:00+00:00",
        ),
        (
            "not a date",
            "[{name: dateparse, args: 'yyyy-MM-dd'}]",
            "not a date",
        ),
    ] {
        assert_eq!(filtered(value, filters), expected, "{value} {filters}");
    }
}
