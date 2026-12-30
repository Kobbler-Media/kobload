//! Bulk parse test for Prowlarr YAML definitions.
//!
//! Set `CARDIGANN_TEST_DEFS_DIR` to a directory of .yml definitions to test.
//! Skipped if the env var is unset.

#[test]
fn bulk_parse_definitions() {
    let dir = match std::env::var("CARDIGANN_TEST_DEFS_DIR") {
        Ok(d) => d,
        Err(_) => {
            eprintln!("CARDIGANN_TEST_DEFS_DIR not set, skipping bulk parse test");
            return;
        }
    };

    let mut ok = 0usize;
    let mut fail = 0usize;
    let mut errors: Vec<(String, String)> = Vec::new();

    for entry in std::fs::read_dir(&dir).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("yml") {
            continue;
        }
        let yaml = std::fs::read_to_string(&path).unwrap();
        match crate::load_definition(&yaml) {
            Ok(_) => ok += 1,
            Err(e) => {
                errors.push((
                    path.file_name().unwrap().to_string_lossy().to_string(),
                    e.to_string(),
                ));
                fail += 1;
            }
        }
    }

    eprintln!("Parsed {ok} OK, {fail} failed out of {} total", ok + fail);
    for (file, err) in &errors {
        // Truncate error for readability
        let short = if err.len() > 120 { &err[..120] } else { err };
        eprintln!("  FAIL {file}: {short}");
    }

    let total = ok + fail;
    assert!(total > 0, "no .yml files found in {dir}");
    // Allow up to 10% failures
    let max_fail = total / 10;
    assert!(
        fail <= max_fail,
        "{fail} definitions failed to parse (max allowed: {max_fail})"
    );
}

#[test]
fn bulk_selectors_are_usable() {
    let Ok(dir) = std::env::var("CARDIGANN_TEST_DEFS_DIR") else {
        return;
    };
    let mut unusable = Vec::new();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        // Prowlarr can't read PuntoTorrent's either.
        let broken = path.file_stem().is_some_and(|name| name == "puntotorrent");
        if broken || path.extension().is_none_or(|e| e != "yml") {
            continue;
        }
        let def = crate::load_definition(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let json = def.search.paths.iter().any(|p| {
            let kind = p.response.response_type.as_deref();
            kind == Some("json")
        });
        if json {
            continue;
        }
        let blocks = def.search.fields.values();
        let selectors = std::iter::once(&def.search.rows.selector)
            .chain(blocks.clone().filter_map(|b| b.selector.as_ref()))
            .chain(blocks.filter_map(|b| b.remove.as_ref()));
        let mut matchers = crate::html::Matchers::default();
        for selector in selectors {
            let selector = crate::template::render(selector, &crate::template::Vars::default());
            let selector = selector.trim().trim_start_matches(":root").trim();
            if !selector.is_empty() && matchers.get(selector).is_none() {
                unusable.push(format!("{}: {selector}", path.display()));
            }
        }
    }
    assert!(unusable.is_empty(), "{}", unusable.join("\n"));
}

#[test]
fn bulk_patterns_compile() {
    let Ok(dir) = std::env::var("CARDIGANN_TEST_DEFS_DIR") else {
        return;
    };
    let mut unusable = Vec::new();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "yml") {
            continue;
        }
        let def = crate::load_definition(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let filters = def.search.fields.values().flat_map(|block| &block.filters);
        for filter in filters.chain(&def.search.keywordsfilters) {
            let pattern = filter.args.as_list().first().cloned().unwrap_or_default();
            let is_pattern = matches!(filter.name.as_str(), "regexp" | "re_replace");
            if is_pattern && !pattern.contains("{{") && crate::pattern::compiled(pattern).is_none()
            {
                unusable.push(format!("{}: {pattern}", path.display()));
            }
        }
    }
    assert!(unusable.is_empty(), "{}", unusable.join("\n"));
}

#[test]
fn plain_scalars_keep_their_source_spelling() {
    let def = crate::load_definition(
        r#"
id: t
name: T
caps:
  categorymappings:
    - { id: 1_0, cat: Other }
    - { id: 01, cat: Movies }
    - { id: 7, cat: TV }
search:
  path: /browse
  inputs:
    search: "{{ .Keywords }}"
    incldead: on
    nonboolean: yes
  rows:
    selector: tr
login:
  inputs:
    keeplogged: yes
    remember: off
"#,
    )
    .unwrap();
    let ids: Vec<&str> = def
        .caps
        .categorymappings
        .iter()
        .map(|m| m.id.as_str())
        .collect();
    assert_eq!(ids, ["1_0", "01", "7"]);
    assert_eq!(def.search.inputs["incldead"].as_str(), "on");
    assert_eq!(def.search.inputs["nonboolean"].as_str(), "yes");
    let login = def.login.unwrap();
    assert_eq!(login.inputs["keeplogged"].as_str(), "yes");
    assert_eq!(login.inputs["remember"].as_str(), "off");
}
