use crate::template::{render, render_url, Vars};

fn vars() -> Vars {
    let mut vars = Vars::default();
    vars.set("Keywords", "night train");
    vars.set("Config.sort", "time");
    vars.set("Config.host", "api.test:8080");
    vars.set("Result.kind", "web");
    vars.set_flag("Config.plain", false);
    vars.set_flag("Config.fancy", true);
    vars.set_list("Categories", vec!["5".to_string(), "41".to_string()]);
    vars
}

#[test]
fn templates_render() {
    for (template, expected) in [
        ("", ""),
        ("plain", "plain"),
        ("{{ .Missing", "{{ .Missing"),
        ("q={{ .Missing }}", "q="),
        ("{{.Keywords}}/{{ .Config.sort }}", "night train/time"),
        ("{{ if .Keywords }}a{{ else }}b{{ end }}c", "ac"),
        ("{{ if .Missing }}a{{ else }}b{{ end }}c", "bc"),
        ("{{ if .Missing }}a{{ end }}c", "c"),
        (
            "{{ if .Missing }}a{{ else if .Keywords }}b{{ else }}c{{ end }}",
            "b",
        ),
        (
            "{{ if .Missing }}{{ if .Keywords }}x{{ else }}y{{ end }}{{ else }}z{{ end }}!",
            "z!",
        ),
        (
            "{{ if .Keywords }}{{ if .Missing }}x{{ else }}y{{ end }}{{ else }}z{{ end }}!",
            "y!",
        ),
        ("{{ if eq .Config.plain .False }}off{{ end }}", "off"),
        ("{{ if eq .Config.fancy .True }}on{{ end }}", "on"),
        (
            "{{ if and (.Keywords) (eq .Config.plain .False) }}s-{{ else }}{{ end }}",
            "s-",
        ),
        (
            "{{ if and .Keywords (ne .Result.kind \"web\") }}a{{ else }}b{{ end }}",
            "b",
        ),
        (
            "{{ if or .Missing (and .Keywords .Config.sort) }}a{{ end }}",
            "a",
        ),
        ("{{ or .Missing .Config.sort .Keywords }}", "time"),
        ("{{ range .Categories }}&c={{.}}{{ end }}.", "&c=5&c=41."),
        ("{{ range .Missing }}x{{ end }}.", "."),
        ("{{ join .Categories \",\" }}", "5,41"),
        ("{{ re_replace .Keywords \"(n)ight t\" \"$1T\" }}", "nTrain"),
    ] {
        assert_eq!(render(template, &vars()), expected, "{template}");
    }
}

#[test]
fn only_what_variables_hold_is_escaped_in_an_address() {
    assert_eq!(
        render_url(
            "https://{{ .Config.host }}/a b/{{ .Keywords }}?x=1&y=2",
            &vars()
        ),
        "https://api.test:8080/a b/night%20train?x=1&y=2"
    );
}
