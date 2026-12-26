//! A config folder as an older version of the app left it
//! (`tests/fixtures/config/<version>`), with `@WORK@` standing for
//! [`Harness::work`].

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::harness::Harness;

/// Where a fixture names the folder a scenario keeps its files in.
const WORK_MARK: &str = "@WORK@";
/// Read by the harness, which adds to it, and written with the other files.
const SETTINGS_FILE: &str = "settings.json";

impl Harness {
    /// Before the start: the app's data folder as `version` left it. Its
    /// settings can still be changed by [`Harness::setting`] afterwards.
    pub fn config_fixture(&mut self, version: &str) {
        let from = fixture_folder(version);
        for file in files_under(&from) {
            let name = file.strip_prefix(&from).expect("it is in the folder");
            let name = name.to_string_lossy().replace('\\', "/");
            if name == SETTINGS_FILE {
                let Value::Object(settings) = self.fixture_json(version, &name) else {
                    panic!("{name} is not a table");
                };
                self.set_up.settings.extend(settings);
                continue;
            }
            let bytes = if name.ends_with(".json") {
                self.fixture_json(version, &name).to_string().into_bytes()
            } else {
                std::fs::read(&file).expect("the fixture can be read")
            };
            self.data_bytes(&name, &bytes);
        }
    }

    /// The output kept in the scrollback file `name`, in the app's data folder.
    pub fn scrollback_text(&self, name: &str) -> String {
        unpacked(&self.places.data(), name)
    }

    /// The same for the fixture of `version`.
    pub fn fixture_scrollback(&self, version: &str, name: &str) -> String {
        unpacked(&fixture_folder(version), name)
    }

    /// A JSON file of the fixture of `version`, with `@WORK@` filled in.
    pub fn fixture_json(&self, version: &str, name: &str) -> Value {
        let path = fixture_folder(version).join(name);
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
        let mut value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path:?}: {e}"));
        fill_in(&mut value, &self.work());
        value
    }
}

/// The output kept in the scrollback file `name` of a data folder.
fn unpacked(data: &Path, name: &str) -> String {
    let path = data.join("active_scrollback").join(name);
    let packed = std::fs::read(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    let bytes = zstd::decode_all(packed.as_slice()).expect("packed output");
    String::from_utf8_lossy(&bytes).into_owned()
}

fn fixture_folder(version: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/config")
        .join(version)
}

fn files_under(folder: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(folder).unwrap_or_else(|e| panic!("{folder:?}: {e}"));
    let mut files = Vec::new();
    for entry in entries {
        let path = entry.expect("the fixture can be listed").path();
        if path.is_dir() {
            files.extend(files_under(&path));
        } else {
            files.push(path);
        }
    }
    files.sort_unstable();
    files
}

/// Every string that begins with the mark becomes a path under `work`, in
/// this system's form.
fn fill_in(value: &mut Value, work: &Path) {
    match value {
        Value::String(text) => {
            if let Some(rest) = text.strip_prefix(WORK_MARK) {
                let parts = rest.split('/').filter(|part| !part.is_empty());
                let path = parts.fold(work.to_path_buf(), |path, part| path.join(part));
                *text = path.to_string_lossy().into_owned();
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|item| fill_in(item, work)),
        Value::Object(fields) => fields.values_mut().for_each(|field| fill_in(field, work)),
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_mark_becomes_a_path_of_this_system() {
        let work = Path::new("here").join("work");
        let mut value = json!({
            "a": ["@WORK@", "@WORK@/alpha/plan.txt", "not @WORK@"],
            "b": { "c": 1, "d": null },
        });
        fill_in(&mut value, &work);
        let text = |path: PathBuf| path.to_string_lossy().into_owned();
        assert_eq!(value["a"][0], text(work.clone()));
        assert_eq!(value["a"][1], text(work.join("alpha").join("plan.txt")));
        assert_eq!(value["a"][2], "not @WORK@");
        assert_eq!(value["b"]["c"], 1);
    }

    /// No recorded folder names a person or a folder of their machine.
    #[test]
    fn the_checked_in_folders_name_no_place_of_their_own() {
        let all = fixture_folder("");
        let files = files_under(&all);
        assert!(!files.is_empty());
        for file in files {
            let bytes = std::fs::read(&file).expect("readable");
            let text = String::from_utf8_lossy(&bytes);
            for place in ["/Users/", "/home/", "/private/", "/tmp/", "C:\\"] {
                assert!(!text.contains(place), "{file:?} names {place}");
            }
        }
    }
}
