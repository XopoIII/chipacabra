use super::{
    GemEnvironment, GemUpdateMode, clean_gem_output, gem_output_failed_text, parse_gem_env,
    parse_installed, parse_outdated, update_args,
};
use std::path::PathBuf;

#[test]
fn parses_gem_list_and_outdated() {
    assert_eq!(
        parse_installed("default: 1.0\nrake (13.0.6, 12.3.3)\nbad name (1.0)\n"),
        vec![("rake".to_owned(), "13.0.6".to_owned())]
    );
    assert_eq!(
        parse_installed("bundler (default: 4.1.4, 4.1.3)\ndate (3.7.1, default: 3.5.1)\n"),
        vec![
            ("bundler".to_owned(), "4.1.4".to_owned()),
            ("date".to_owned(), "3.7.1".to_owned()),
        ]
    );
    let text = "\
Fetching gem metadata from https://rubygems.org/...
rake (13.0.6 < 13.1.0)
same (1.0 < 1.0)
";
    let items = parse_outdated(text);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].name, "rake");
    assert_eq!(items[0].available, "13.1.0");
}

#[test]
fn parses_gem_environment_directories() {
    let env = parse_gem_env(
        "RubyGems Environment:\n  - INSTALLATION DIRECTORY: /Library/Ruby/Gems/2.6.0\n  - USER INSTALLATION DIRECTORY: /Users/me/.gem/ruby/2.6.0\n  - GEM PATHS:\n     - /Library/Ruby/Gems/2.6.0\n",
    );
    assert_eq!(
        env,
        GemEnvironment {
            install_dir: Some(PathBuf::from("/Library/Ruby/Gems/2.6.0")),
            user_install_dir: Some(PathBuf::from("/Users/me/.gem/ruby/2.6.0")),
            executable_dir: None,
        }
    );
    let with_bin = parse_gem_env(
        "  - INSTALLATION DIRECTORY: /gems\n  - USER INSTALLATION DIRECTORY: /home/me/.gem\n  - EXECUTABLE DIRECTORY: /usr/local/bin\n",
    );
    assert_eq!(
        with_bin.executable_dir,
        Some(PathBuf::from("/usr/local/bin"))
    );
}

#[test]
fn chooses_user_install_arguments_for_protected_directory() {
    assert_eq!(
        update_args("rake", GemUpdateMode::Standard, None),
        vec!["update", "--no-document", "rake"]
    );
    assert_eq!(
        update_args("rake", GemUpdateMode::UserInstall, None),
        vec!["update", "--user-install", "--no-document", "rake"]
    );
    assert_eq!(
        update_args(
            "rake",
            GemUpdateMode::UserInstall,
            Some(std::path::Path::new("/usr/local/bin"))
        ),
        vec![
            "update",
            "--user-install",
            "--bindir",
            "/usr/local/bin",
            "--no-document",
            "rake"
        ]
    );
    assert_eq!(
        update_args(
            "rake",
            GemUpdateMode::Standard,
            Some(std::path::Path::new("/usr/local/bin"))
        ),
        vec!["update", "--no-document", "rake"]
    );
}

#[test]
fn strips_broken_extension_warnings_from_gem_output() {
    assert_eq!(
        clean_gem_output(
            "Ignoring ffi-1.15.5 because its extensions are not built. Try: gem pristine ffi --version 1.15.5\nERROR: failed\n"
        ),
        "ERROR: failed"
    );
    assert!(gem_output_failed_text(
        "Updating installed gems\nERROR:  Error installing atomos:\n\tatomos requires Ruby version >= 3.1."
    ));
    assert!(!gem_output_failed_text(
        "Updating installed gems\nInstalling foo-1.0\nGems updated: foo"
    ));
}
