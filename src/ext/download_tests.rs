//! O download de extensões não aceita ser desviado para uma conexão sem proteção.
#[test]
fn downloads_never_leave_https() {
    let e = super::install::agent().get("http://127.0.0.1:9/x.zip").call().unwrap_err();
    assert!(matches!(e, ureq::Error::RequireHttpsOnly(_)), "{e:?}");
}
