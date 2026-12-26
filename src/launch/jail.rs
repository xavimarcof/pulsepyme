//! El encierro de cada proceso. Todos salen del mismo programa y del mismo usuario, así que lo que cada
//! uno puede tocar se lo quita él mismo nada más empezar, antes de leer nada de fuera:
//!
//! · **Archivos** (landlock): solo las carpetas que usa. La puerta no puede leer los datos; el correo,
//!   tampoco.
//! · **Llamadas** (seccomp): nadie puede mirar la memoria de otro ni tocar el sistema, y el proceso que
//!   tiene los datos no puede abrir una conexión de red, ni aunque se lo pida un fallo.
//!
//! Si el núcleo es antiguo y no tiene landlock, se sigue sin él; sin seccomp no se arranca el que guarda
//! los datos.
use crate::{Res, err};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(crate) struct Jail {
    /// Lo que puede leer y ejecutar, además del sistema.
    pub read: Vec<PathBuf>,
    pub write: Vec<PathBuf>,
    /// Los sockets a los que puede llamar.
    pub call: Vec<PathBuf>,
    /// ¿Puede salir a la red?
    pub network: bool,
}
/// El sistema: bibliotecas, certificados, husos horarios y resolución de nombres.
const SYSTEM: [&str; 11] = [
    "/usr",
    "/lib",
    "/lib64",
    "/bin",
    "/etc",
    "/proc",
    "/sys/fs/cgroup",
    "/run/systemd/resolve",
    "/dev/urandom",
    "/dev/random",
    "/nix/store",
];

/// ¿Sabe este núcleo cerrar carpetas (landlock)? Los anteriores a Linux 5.13, y algunos servidores que lo
/// quitan, no.
#[cfg(target_os = "linux")]
pub(super) fn available() -> bool {
    // SAFETY: con estos argumentos solo contesta qué versión tiene; no crea ni cambia nada.
    unsafe {
        libc::syscall(
            libc::SYS_landlock_create_ruleset,
            std::ptr::null::<u8>(),
            0usize,
            1u32,
        ) > 0
    }
}

#[cfg(target_os = "linux")]
impl Jail {
    pub fn close(self) -> Res<()> {
        self.files()?;
        self.calls()
    }
    fn files(&self) -> Res<()> {
        use landlock::{
            ABI, Access, AccessFs, Ruleset, RulesetAttr, RulesetCreatedAttr, path_beneath_rules,
        };
        let abi = ABI::V9;
        let exe = std::env::current_exe().map_err(err)?;
        let see = AccessFs::from_read(abi);
        let system: Vec<&Path> = (SYSTEM.iter().map(Path::new))
            .chain([exe.as_path()])
            .collect();
        // Las rutas que no existen se pasan por alto: no todas las distribuciones las tienen.
        Ruleset::default()
            .handle_access(AccessFs::from_all(abi))
            .and_then(|r| r.create())
            .and_then(|r| r.add_rules(path_beneath_rules(system, see)))
            .and_then(|r| r.add_rules(path_beneath_rules(&self.read, see)))
            .and_then(|r| r.add_rules(path_beneath_rules(&self.write, AccessFs::from_all(abi))))
            .and_then(|r| r.add_rules(path_beneath_rules(&self.call, AccessFs::ResolveUnix)))
            .and_then(|r| r.add_rules(path_beneath_rules(["/dev/null"], AccessFs::from_all(abi))))
            .and_then(|r| r.restrict_self())
            .map(|_| ())
            .map_err(|e| format!("No se ha podido aislar el proceso: {e}"))
    }
    fn calls(&self) -> Res<()> {
        use seccompiler::{
            BpfProgram, SeccompAction, SeccompCmpArgLen, SeccompCmpOp, SeccompCondition,
            SeccompFilter, SeccompRule, apply_filter,
        };
        // Mirar o tocar otros procesos, cargar código en el núcleo, montar discos… y io_uring, que abre
        // conexiones sin pasar por `socket`.
        let mut rules: std::collections::BTreeMap<i64, Vec<SeccompRule>> = [
            libc::SYS_ptrace,
            libc::SYS_process_vm_readv,
            libc::SYS_process_vm_writev,
            libc::SYS_pidfd_getfd,
            libc::SYS_io_uring_setup,
            libc::SYS_bpf,
            libc::SYS_perf_event_open,
            libc::SYS_userfaultfd,
            libc::SYS_mount,
            libc::SYS_umount2,
            libc::SYS_pivot_root,
            libc::SYS_unshare,
            libc::SYS_setns,
            libc::SYS_init_module,
            libc::SYS_finit_module,
            libc::SYS_delete_module,
            libc::SYS_kexec_load,
            libc::SYS_reboot,
            libc::SYS_keyctl,
            libc::SYS_add_key,
            libc::SYS_request_key,
        ]
        .into_iter()
        .map(|call| (call, vec![]))
        .collect();
        if !self.network {
            let other = SeccompCondition::new(
                0,
                SeccompCmpArgLen::Dword,
                SeccompCmpOp::Ne,
                libc::AF_UNIX as u64,
            );
            let rule = other.and_then(|c| SeccompRule::new(vec![c])).map_err(err)?;
            rules.insert(libc::SYS_socket, vec![rule]);
        }
        let filter: BpfProgram = SeccompFilter::new(
            rules,
            SeccompAction::Allow,
            SeccompAction::Errno(libc::EPERM as u32),
            std::env::consts::ARCH.try_into().map_err(err)?,
        )
        .and_then(TryInto::try_into)
        .map_err(err)?;
        apply_filter(&filter).map_err(|e| format!("No se ha podido aislar el proceso: {e}"))
    }
}
#[cfg(not(target_os = "linux"))]
pub(super) fn available() -> bool {
    true
}
#[cfg(not(target_os = "linux"))]
impl Jail {
    pub fn close(self) -> Res<()> {
        Ok(())
    }
}
/// Muere con quien lo ha lanzado: no queda ningún proceso suelto si el arranque se cae.
pub(crate) fn follow_parent() {
    #[cfg(target_os = "linux")]
    {
        let parent = rustix::process::getppid();
        let _ =
            rustix::process::set_parent_process_death_signal(Some(rustix::process::Signal::TERM));
        // Si ya había muerto antes de pedirlo, no llegaría ninguna señal.
        if rustix::process::getppid() != parent {
            std::process::exit(1)
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::{fs, net::TcpStream, os::unix::net::UnixListener, process::Command};
    /// Encerrarse no tiene vuelta atrás: la comprobación va en otro proceso, que es esta misma prueba.
    fn run(name: &str, dir: &Path) -> String {
        let out = Command::new(std::env::current_exe().unwrap())
            .args([
                &format!("launch::jail::tests::{name}"),
                "--exact",
                "--ignored",
                "--nocapture",
            ])
            .env("PRUEBA_DIR", dir)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stdout)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    }
    fn dir() -> PathBuf {
        std::env::var_os("PRUEBA_DIR").unwrap().into()
    }
    /// ¿Tiene este núcleo el encierro de archivos?
    fn landlock() -> bool {
        fs::read_to_string("/sys/kernel/security/lsm").map_or(true, |l| l.contains("landlock"))
    }
    #[test]
    fn keeps_each_one_in_its_place() {
        let dir = std::env::temp_dir().join(format!("mostrador-encierro-{}", std::process::id()));
        for name in ["suya", "ajena"] {
            fs::create_dir_all(dir.join(name)).unwrap();
            fs::write(dir.join(name).join("dato"), name).unwrap();
        }
        assert!(run("data", &dir).contains("1 passed"));
        assert!(run("door", &dir).contains("1 passed"));
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    #[ignore = "la lanza keeps_each_one_in_its_place"]
    fn data() {
        let d = dir();
        let open = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = open.local_addr().unwrap();
        Jail {
            write: vec![d.join("suya")],
            ..Default::default()
        }
        .close()
        .unwrap();
        // Lo suyo, sí, y los sockets de esta máquina.
        assert_eq!(fs::read(d.join("suya/dato")).unwrap(), b"suya");
        fs::write(d.join("suya/otro"), "x").unwrap();
        UnixListener::bind(d.join("suya/uno.sock")).unwrap();
        // A la red, ni a este mismo equipo.
        let e = TcpStream::connect(at).unwrap_err();
        assert_eq!(e.raw_os_error(), Some(libc::EPERM));
        assert!(std::net::UdpSocket::bind("127.0.0.1:0").is_err());
        if landlock() {
            assert!(fs::read(d.join("ajena/dato")).is_err());
            assert!(fs::write(d.join("ajena/otro"), "x").is_err());
            assert!(fs::read_dir("/root").is_err() && fs::read_dir("/home").is_err());
        }
    }
    #[test]
    #[ignore = "la lanza keeps_each_one_in_its_place"]
    fn door() {
        let d = dir();
        Jail {
            read: vec![d.join("suya")],
            network: true,
            ..Default::default()
        }
        .close()
        .unwrap();
        // Sale a la red y lee lo suyo, pero no escribe ni mira a otro proceso.
        assert!(std::net::UdpSocket::bind("127.0.0.1:0").is_ok());
        assert_eq!(fs::read(d.join("suya/dato")).unwrap(), b"suya");
        // SAFETY: solo se mira si el núcleo lo admite.
        let seen = unsafe { libc::ptrace(libc::PTRACE_ATTACH, libc::getppid(), 0, 0) };
        assert_eq!(
            (seen, std::io::Error::last_os_error().raw_os_error()),
            (-1, Some(libc::EPERM))
        );
        if landlock() {
            assert!(fs::write(d.join("suya/dato"), "x").is_err());
            assert!(fs::read(d.join("ajena/dato")).is_err());
        }
    }
}
