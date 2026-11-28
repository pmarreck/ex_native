use super::*;
use std::collections::BTreeMap;

fn variables(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> + use<> {
    let map: BTreeMap<String, OsString> = pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), OsString::from(value)))
        .collect();
    move |name| map.get(name).cloned()
}

// A temporary directory, under EXN_TEST_TMPDIR where set, since a WASI test
// run has no system temporary directory (as in diagnostic.rs).
fn sandbox() -> tempfile::TempDir {
    let root = std::env::var_os("EXN_TEST_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    tempfile::tempdir_in(root).unwrap()
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

// Fails to compile when a setting is added without being listed in ALL.
fn listed(key: Key) -> usize {
    match key {
        Key::Target => 0,
    }
}

#[test]
fn every_key_is_listed_once() {
    let indexes: std::collections::BTreeSet<_> = Key::ALL.into_iter().map(listed).collect();
    assert_eq!(indexes.len(), Key::ALL.len());
}

#[test]
fn layers_override_in_order() {
    let work = sandbox();
    let project = work.path().join("project");
    let global = work.path().join("global");
    write(&project.join(PROJECT_FILE), r#"{"target": "native"}"#);
    write(&global.join(GLOBAL_FILE), r#"{"target": "actor"}"#);
    let global_dir = global.to_str().unwrap();
    let load = |pairs: &[(&str, &str)]| Config::load(&project, &variables(pairs)).unwrap();

    let all = load(&[("EXN_CONFIG_DIR", global_dir), ("EXN_TARGET", "actor")]);
    let argument = all.resolve(Key::Target, Some("native")).unwrap();
    assert_eq!(
        (argument.value, argument.layer),
        ("native", Layer::Argument)
    );
    let environment = all.resolve(Key::Target, None).unwrap();
    assert_eq!(
        (environment.value, environment.layer),
        ("actor", Layer::Environment)
    );

    let files = load(&[("EXN_CONFIG_DIR", global_dir)]);
    let from_project = files.resolve(Key::Target, None).unwrap();
    assert_eq!(
        (from_project.value, from_project.layer),
        ("native", Layer::Project)
    );

    std::fs::remove_file(project.join(PROJECT_FILE)).unwrap();
    let global_only = load(&[("EXN_CONFIG_DIR", global_dir)]);
    let from_global = global_only.resolve(Key::Target, None).unwrap();
    assert_eq!(
        (from_global.value, from_global.layer),
        ("actor", Layer::Global)
    );

    let none = load(&[(
        "EXN_CONFIG_DIR",
        work.path().join("absent").to_str().unwrap(),
    )]);
    assert_eq!(none.resolve(Key::Target, None), None);
}

#[test]
fn an_empty_variable_is_unset() {
    let work = sandbox();
    let config = Config::load(
        work.path(),
        &variables(&[("EXN_TARGET", ""), ("EXN_CONFIG_DIR", "")]),
    )
    .unwrap();
    assert_eq!(config.resolve(Key::Target, None), None);
    assert_eq!(config.global_source, None);
}

#[test]
fn invalid_values_name_their_source() {
    let work = sandbox();
    let absent = work.path().join("absent");
    let isolated = [("EXN_CONFIG_DIR", absent.to_str().unwrap())];
    let error = Config::load(
        work.path(),
        &variables(&[isolated[0], ("EXN_TARGET", "beam")]),
    )
    .unwrap_err();
    assert_eq!(
        error,
        "invalid target \"beam\" from the EXN_TARGET environment variable; use native or actor"
    );

    let file = work.path().join(PROJECT_FILE);
    for (text, wanted) in [
        (r#"{"target": "beam"}"#, "invalid target \"beam\" from "),
        (r#"{"target": 1}"#, "target in "),
        ("[1]", "must hold a JSON object"),
        ("{", "is not valid JSON"),
    ] {
        write(&file, text);
        let error = Config::load(work.path(), &variables(&isolated)).unwrap_err();
        assert!(error.contains(wanted), "{text}: {error}");
        assert!(
            error.contains(&file.display().to_string()),
            "{text}: {error}"
        );
    }
}

#[test]
fn global_directory_precedence() {
    let explicit = global_directory(&variables(&[
        ("EXN_CONFIG_DIR", "/explicit"),
        ("XDG_CONFIG_HOME", "/xdg"),
        ("HOME", "/home/someone"),
    ]));
    assert_eq!(
        explicit,
        Some((PathBuf::from("/explicit"), "EXN_CONFIG_DIR"))
    );
    if cfg!(windows) {
        return;
    }
    let xdg = global_directory(&variables(&[("XDG_CONFIG_HOME", "/xdg"), ("HOME", "/h")]));
    assert_eq!(
        xdg,
        Some((PathBuf::from("/xdg/exnative"), "XDG_CONFIG_HOME"))
    );
    let relative = global_directory(&variables(&[("XDG_CONFIG_HOME", "xdg"), ("HOME", "/h")]));
    assert_eq!(
        relative,
        Some((PathBuf::from("/h/.config/exnative"), "HOME"))
    );
    assert_eq!(global_directory(&variables(&[])), None);
}

#[test]
fn project_directory_of_a_file_or_project() {
    let work = sandbox();
    assert_eq!(project_directory(work.path()), work.path());
    let file = work.path().join("hello.ex");
    assert_eq!(project_directory(&file), work.path());
    assert_eq!(project_directory(Path::new("hello.ex")), PathBuf::from("."));
}

#[test]
fn save_keeps_other_keys_and_creates_directories() {
    let work = sandbox();
    let path = work.path().join("new/dir").join(GLOBAL_FILE);
    save(&path, &[(Key::Target, "actor")]).unwrap();
    let read = File::read(path.clone()).unwrap();
    assert_eq!(read.value(Key::Target).unwrap(), Some("actor"));

    write(
        &path,
        r#"{"future_setting": {"nested": [1, 2]}, "target": "actor"}"#,
    );
    save(&path, &[(Key::Target, "native")]).unwrap();
    let read = File::read(path.clone()).unwrap();
    assert_eq!(read.value(Key::Target).unwrap(), Some("native"));
    assert_eq!(read.unknown_keys(), ["future_setting"]);
    assert_eq!(
        read.settings["future_setting"],
        serde_json::json!({"nested": [1, 2]})
    );
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.ends_with("}\n"), "{text:?}");
}

#[test]
fn save_refuses_a_malformed_file_and_leaves_it() {
    let work = sandbox();
    let path = work.path().join(PROJECT_FILE);
    write(&path, "{ not json");
    assert!(save(&path, &[(Key::Target, "actor")]).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ not json");
}

#[cfg(unix)]
#[test]
fn save_replaces_a_link_target_and_keeps_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let work = sandbox();
    let target = work.path().join("shared.json");
    write(&target, r#"{"target": "native"}"#);
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o640)).unwrap();
    let link = work.path().join(PROJECT_FILE);
    std::os::unix::fs::symlink(&target, &link).unwrap();
    save(&link, &[(Key::Target, "actor")]).unwrap();
    assert!(
        std::fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    let read = File::read(target.clone()).unwrap();
    assert_eq!(read.value(Key::Target).unwrap(), Some("actor"));
    let mode = std::fs::metadata(&target).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o640);

    let fresh = work.path().join("fresh").join(PROJECT_FILE);
    save(&fresh, &[(Key::Target, "actor")]).unwrap();
    let mode = std::fs::metadata(&fresh).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o644);
}
