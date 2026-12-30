//! The archive Prowlarr publishes its site definitions in.

use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

/// Oldest first: a site in a later version replaces its earlier definition.
const VERSIONS: [&str; 2] = ["v11", "v12"];

/// Writes the newest definition of each site into `dest`, and returns how many there were.
pub fn unpack(archive: &[u8], dest: &Path) -> Result<usize, String> {
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(archive));
    let mut newest: HashMap<String, (usize, Vec<u8>)> = HashMap::new();
    for entry in archive.entries().map_err(|e| format!("tar error: {e}"))? {
        let mut entry = entry.map_err(|e| format!("entry error: {e}"))?;
        let path = entry.path().map_err(|e| format!("path error: {e}"))?;
        let Some((version, name)) = definition(&path) else {
            continue;
        };
        if newest.get(&name).is_some_and(|(held, _)| *held > version) {
            continue;
        }
        let mut yaml = Vec::new();
        entry
            .read_to_end(&mut yaml)
            .map_err(|e| format!("read failed: {e}"))?;
        newest.insert(name, (version, yaml));
    }
    if newest.is_empty() {
        return Err("the archive holds no definitions".to_string());
    }
    std::fs::create_dir_all(dest).map_err(|e| format!("mkdir failed: {e}"))?;
    for (name, (_, yaml)) in &newest {
        std::fs::write(dest.join(name), yaml).map_err(|e| format!("write failed: {e}"))?;
    }
    Ok(newest.len())
}

/// The version and file name of `<root>/definitions/<version>/<site>.yml`.
fn definition(path: &Path) -> Option<(usize, String)> {
    let parts: Vec<&str> = path
        .iter()
        .map(|part| part.to_str())
        .collect::<Option<_>>()?;
    let [_, "definitions", version, name] = parts[..] else {
        return None;
    };
    let version = VERSIONS.iter().position(|known| *known == version)?;
    name.ends_with(".yml").then(|| (version, name.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn archive(files: &[(&str, &str)]) -> Vec<u8> {
        let gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        let mut tar = tar::Builder::new(gz);
        for (path, text) in files {
            let mut header = tar::Header::new_gnu();
            header.set_size(text.len() as u64);
            header.set_mode(0o644);
            tar.append_data(&mut header, path, text.as_bytes()).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap()
    }

    #[test]
    fn the_newest_definition_of_each_site_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let archive = archive(&[
            ("Indexers-master/definitions/v12/both.yml", "new"),
            ("Indexers-master/definitions/v12/only12.yml", "12"),
            ("Indexers-master/definitions/v11/both.yml", "old"),
            ("Indexers-master/definitions/v11/only11.yml", "11"),
            ("Indexers-master/definitions/v11/schema.json", "{}"),
            ("Indexers-master/definitions/v9/gone.yml", "9"),
        ]);
        assert_eq!(unpack(&archive, dir.path()), Ok(3));
        for (name, text) in [("both", "new"), ("only12", "12"), ("only11", "11")] {
            let written = std::fs::read_to_string(dir.path().join(format!("{name}.yml")));
            assert_eq!(written.unwrap(), text);
        }
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 3);
    }

    #[test]
    fn an_archive_without_definitions_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        assert!(unpack(&archive(&[("Indexers-master/README.md", "")]), dir.path()).is_err());
        assert!(unpack(b"Not Found", dir.path()).is_err());
    }
}
