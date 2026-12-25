use super::*;

#[test]
fn a_preset_s_directory_goes_from_home_or_where_the_pane_is() {
    let from = Path::new("/srv/app");
    assert_eq!(resolved("/tmp", Some(from)), Path::new("/tmp"));
    assert_eq!(resolved("logs", Some(from)), Path::new("/srv/app/logs"));
    assert_eq!(resolved("logs", None), Path::new("logs"));
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        assert_eq!(resolved("~/src", Some(from)), home.join("src"));
        assert_eq!(resolved("~", Some(from)), home);
    }
}
