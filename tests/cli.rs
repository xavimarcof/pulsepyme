use std::process::Command;
fn cmd() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_mostrador"));
    cmd.env_clear();
    cmd
}
#[test]
fn ayuda_sin_entorno() {
    for flag in ["--help", "--version"] {
        let r = cmd().arg(flag).output().unwrap();
        assert!(r.status.success());
        assert!(!r.stdout.is_empty());
    }
}
#[test]
fn falla_sin_panico() {
    for (args, access, reason) in [
        (vec!["serve"], None, "CRM_ORIGIN"),
        // El modo de prueba, que relaja la entrada, no arranca fuera del propio ordenador.
        (vec!["serve"], Some("local"), "http://localhost"),
        (vec!["serve"], Some("otro"), "CRM_ACCESS"),
        (vec!["otro"], None, "no existe"),
    ] {
        let mut c = cmd();
        if let Some(mode) = access {
            c.env("CRM_ACCESS", mode)
                .env("CRM_ORIGIN", "http://crm.example");
        }
        let r = c.args(args).output().unwrap();
        let e = String::from_utf8_lossy(&r.stderr);
        assert_eq!(r.status.code(), Some(1));
        assert!(e.contains(reason));
        assert!(!e.contains("panicked"));
    }
}
